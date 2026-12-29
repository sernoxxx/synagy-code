//! Voice input: listening to the microphone, and turning speech into text with a local streaming
//! TEN VAD + Parakeet v3 worker, local CLI models for other languages, or an API key.

use crate::config::{cache, data, key, Config};
use crate::host::{Msg, Send};
use crate::lang::Lang;
use crate::os;
use crate::sherpa::{Lib, Recognizer, Vad, LIB_API, LIB_ORT};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const LOCAL: &str = "local";
/// Bytes of one second: 16000 samples of 16 bits, one channel. That is what speech models want.
const SECOND: usize = 32_000;
const RATE: usize = 16_000;
/// OpenAI and Groq take at most 25 MB, so buffered recordings stop at 10 minutes. Local streaming has no limit.
pub const LONGEST: u64 = 600;
/// Unload the persistent local Parakeet worker after 5 minutes of inactivity so idle RAM drops back to 0 MB.
const IDLE_UNLOAD: Duration = Duration::from_secs(300);
/// TEN VAD frame size: 256 samples = 16 ms at 16 kHz.
const TEN_WINDOW: usize = 256;
/// Start looking for a natural low-energy dip to split continuous speech after 15 seconds.
const SOFT_SPLIT_SAMPLES: usize = RATE * 15;
/// Hard ceiling for a single continuous speech chunk without a pause (well under the 60 s VAD ring buffer).
const HARD_SPLIT_SAMPLES: usize = RATE * 25;
/// Overlap re-fed after a forced split so no syllable at the boundary is lost.
const OVERLAP_SAMPLES: usize = RATE * 35 / 100;
/// Cap short-utterance fallback audio (used only if TEN VAD emits zero segments on very soft speech).
const FALLBACK_MAX_SAMPLES: usize = RATE * 12;

pub struct Api {
    pub id: &'static str,
    pub name: &'static str,
    pub logo: &'static str,
    env: &'static str,
    /// The model that is used until another one is picked.
    pub model: &'static str,
    /// Where one gets a key.
    pub page: &'static str,
    url: &'static str,
}

pub const APIS: [Api; 4] = [
    Api { id: "openrouter", name: "OpenRouter", logo: "openrouter", env: "OPENROUTER_API_KEY", model: "openai/gpt-transcribe", page: "https://openrouter.ai/keys", url: "https://openrouter.ai/api/v1/audio/transcriptions" },
    Api { id: "openai", name: "OpenAI", logo: "codex", env: "OPENAI_API_KEY", model: "gpt-transcribe", page: "https://platform.openai.com/api-keys", url: "https://api.openai.com/v1/audio/transcriptions" },
    Api { id: "groq", name: "Groq", logo: "", env: "GROQ_API_KEY", model: "whisper-large-v3-turbo", page: "https://console.groq.com/keys", url: "https://api.groq.com/openai/v1/audio/transcriptions" },
    Api { id: "deepgram", name: "Deepgram", logo: "", env: "DEEPGRAM_API_KEY", model: "nova-3", page: "https://console.deepgram.com", url: "https://api.deepgram.com/v1/listen?smart_format=true&model=" },
];

pub fn api(id: &str) -> Option<&'static Api> {
    APIS.iter().find(|a| a.id == id)
}

/// Whether speech in this language can be written down this way right now.
pub fn ready(id: &str, l: Lang) -> bool {
    if id == LOCAL { on_disk(l).is_some() } else { api(id).is_some_and(|a| key(a.id, a.env).is_some()) }
}

/// Whether this voice configuration streams live in-process via TEN VAD + Parakeet v3.
pub fn streams(id: &str, l: Lang) -> bool {
    id == LOCAL && on_disk(l).is_some_and(|m| m.streaming)
}

/// The model of a provider: the id that was typed in, or the standard one.
pub fn model(cfg: &Config, a: &Api) -> String {
    cfg.voice_models.get(a.id).map(|m| m.trim()).filter(|m| !m.is_empty()).unwrap_or(a.model).into()
}

#[derive(Debug, PartialEq)]
pub enum Fail {
    /// The provider does not accept the key.
    Key,
    Says(String),
}

pub enum Voice {
    Off,
    Listening(Rec),
    Writing(u64),
    /// What was said when a buffered call failed, so that nobody has to say it twice.
    Failed(Arc<Vec<u8>>),
}

/// Result of stopping a recording: either live local streaming already in flight, or buffered PCM.
pub enum Stopped {
    Streaming(u64),
    Buffered(Vec<u8>),
}

// ── Microphone ──

enum Sink {
    Local { id: u64, send: Send },
    Buffered(Arc<Mutex<Vec<u8>>>),
}

pub struct Rec {
    mic: Option<mic::Mic>,
    sink: Sink,
    level: Arc<AtomicU32>,
    pub since: Instant,
    pub preview: String,
}

impl Rec {
    /// Starts a live local streaming session: pre-warms TEN VAD + Parakeet while you speak, with no time limit.
    pub fn start_local(id: u64, send: Send) -> Option<Self> {
        let level = Arc::new(AtomicU32::new(0));
        let l = level.clone();
        let tx = local_worker();
        let _ = tx.send(Cmd::Start { id, send: send.clone() });
        let audio_tx = tx.clone();
        let mic = match mic::open(move |b: &[u8]| {
            l.store(loudness(b).to_bits(), Relaxed);
            let _ = audio_tx.send(Cmd::Audio { id, pcm: b.to_vec() });
        }) {
            Some(m) => m,
            None => {
                let _ = tx.send(Cmd::Cancel { id });
                return None;
            }
        };
        Some(Self { mic: Some(mic), sink: Sink::Local { id, send }, level, since: Instant::now(), preview: String::new() })
    }

    /// Starts a buffered recording for API providers or non-streaming local models (capped at `LONGEST` seconds).
    pub fn start_buffered() -> Option<Self> {
        let (sound, level) = (Arc::new(Mutex::new(vec![])), Arc::new(AtomicU32::new(0)));
        let (s, l) = (sound.clone(), level.clone());
        let mic = mic::open(move |b: &[u8]| {
            s.lock().unwrap().extend_from_slice(b);
            l.store(loudness(b).to_bits(), Relaxed);
        })?;
        Some(Self { mic: Some(mic), sink: Sink::Buffered(sound), level, since: Instant::now(), preview: String::new() })
    }

    /// Session id for live streaming previews, if this is a streaming local session.
    pub fn stream_id(&self) -> Option<u64> {
        match &self.sink {
            Sink::Local { id, .. } => Some(*id),
            Sink::Buffered(_) => None,
        }
    }

    /// How loud it is right now, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Relaxed))
    }

    /// The recorder died permanently, or (for buffered providers) hit the upload length limit.
    pub fn over(&self) -> bool {
        let mic_dead = self.mic.as_ref().is_none_or(mic::Mic::over);
        match &self.sink {
            Sink::Local { .. } => mic_dead,
            Sink::Buffered(_) => mic_dead || self.since.elapsed().as_secs() >= LONGEST,
        }
    }

    /// Gracefully stops the microphone (draining trailing audio) and finishes or returns the audio.
    pub fn stop(mut self) -> Stopped {
        self.mic.take();
        match self.sink {
            Sink::Local { id, send } => {
                let _ = local_worker().send(Cmd::Finish { id, send });
                Stopped::Streaming(id)
            }
            Sink::Buffered(sound) => Stopped::Buffered(std::mem::take(&mut *sound.lock().unwrap())),
        }
    }

    /// Aborts the recording and discards any in-flight streaming state.
    pub fn cancel(mut self) {
        self.mic.take();
        if let Sink::Local { id, .. } = self.sink {
            let _ = local_worker().send(Cmd::Cancel { id });
        }
    }
}

/// Cancels a local transcription that is currently finalizing.
pub fn cancel_local(id: u64) {
    let _ = local_worker().send(Cmd::Cancel { id });
}

/// The microphone: what it hears goes to `take`, until it is dropped.
#[cfg(target_os = "linux")]
mod mic {
    use std::io::{ErrorKind, Read};
    use std::process::Stdio;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    pub struct Mic {
        stop: Arc<AtomicBool>,
        pid: Arc<AtomicI32>,
        reader: Option<JoinHandle<()>>,
    }

    /// Starts the first recorder there is. PulseAudio's works with PipeWire too.
    /// Retries on EINTR and transient audio server hiccups, and drains cleanly on SIGTERM.
    pub fn open(take: impl Fn(&[u8]) + Send + 'static) -> Option<Mic> {
        let ways: [(&str, &[&str]); 3] = [
            ("parec", &["--raw", "--format=s16le", "--rate=16000", "--channels=1", "--latency-msec=50"]),
            ("pw-record", &["--raw", "--format", "s16", "--rate", "16000", "--channels", "1", "--latency", "50ms", "-"]),
            ("arecord", &["-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1"]),
        ];
        let (program, args) = ways.iter().find_map(|w| Some((crate::config::find(w.0)?, w.1)))?;
        let mut first = crate::os::command(&program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let first_out = first.stdout.take()?;

        let stop = Arc::new(AtomicBool::new(false));
        let pid = Arc::new(AtomicI32::new(first.id() as i32));
        let (s, p) = (stop.clone(), pid.clone());

        let reader = std::thread::spawn(move || {
            let mut child_opt = Some((first, first_out));
            let mut failures = 0u32;
            let mut b = [0u8; 1600];
            loop {
                let Some((mut child, mut out)) = child_opt.take() else {
                    if s.load(Relaxed) || failures >= 5 {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                    if s.load(Relaxed) {
                        break;
                    }
                    match crate::os::command(&program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
                        Ok(mut c) => {
                            if let Some(o) = c.stdout.take() {
                                p.store(c.id() as i32, Relaxed);
                                child_opt = Some((c, o));
                                continue;
                            }
                            let _ = c.kill();
                            let _ = c.wait();
                            failures += 1;
                            continue;
                        }
                        Err(_) => {
                            failures += 1;
                            continue;
                        }
                    }
                };

                let started = Instant::now();
                let mut got_audio = false;
                loop {
                    match out.read(&mut b) {
                        Ok(n @ 1..) => {
                            take(&b[..n]);
                            got_audio = true;
                            if started.elapsed() >= Duration::from_secs(2) {
                                failures = 0;
                            }
                        }
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        _ => break,
                    }
                }
                p.store(0, Relaxed);
                let _ = child.wait();
                if s.load(Relaxed) {
                    break;
                }
                if !got_audio || started.elapsed() < Duration::from_secs(2) {
                    failures += 1;
                }
            }
            p.store(0, Relaxed);
        });
        Some(Mic { stop, pid, reader: Some(reader) })
    }

    impl Mic {
        pub fn over(&self) -> bool {
            self.reader.as_ref().is_none_or(JoinHandle::is_finished)
        }
    }
    impl Drop for Mic {
        fn drop(&mut self) {
            self.stop.store(true, Relaxed);
            // Ask the recorder to flush and exit cleanly so trailing words are not clipped.
            let id = self.pid.load(Relaxed);
            if id > 0 {
                unsafe { libc::kill(id, libc::SIGTERM) };
            }
            let wait_until = Instant::now() + Duration::from_millis(150);
            while let Some(r) = &self.reader {
                if r.is_finished() || Instant::now() >= wait_until {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let id = self.pid.load(Relaxed);
            if id > 0 {
                unsafe { libc::kill(id, libc::SIGKILL) };
            }
            let _ = self.reader.take().map(JoinHandle::join);
        }
    }
}

#[cfg(windows)]
mod mic {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::{mpsc::channel, Arc};
    use std::thread::JoinHandle;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Media::Audio::{waveInAddBuffer, waveInClose, waveInOpen, waveInPrepareHeader, waveInReset, waveInStart, waveInUnprepareHeader, CALLBACK_EVENT, HWAVEIN, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM, WAVE_MAPPER, WHDR_DONE};
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    pub struct Mic {
        stop: Arc<AtomicBool>,
        reader: Option<JoinHandle<()>>,
    }

    /// The microphone that is set as the standard one. Windows brings its sound into our format.
    /// Uses a 1.2s ring buffer (24 x 50 ms) and retries on transient device switches.
    pub fn open(take: impl Fn(&[u8]) + Send + 'static) -> Option<Mic> {
        const SIZE: u32 = std::mem::size_of::<WAVEHDR>() as u32;
        const RING: usize = 24;
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let ends = stop.clone();
        let reader = std::thread::spawn(move || unsafe {
            let event = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: 16_000, nAvgBytesPerSec: 32_000, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
            let mut announced = false;
            let mut retries = 0u32;
            loop {
                let mut h: HWAVEIN = std::mem::zeroed();
                let open = waveInOpen(&mut h, WAVE_MAPPER, &format, event as usize, 0, CALLBACK_EVENT) == 0;
                if !announced {
                    let _ = tx.send(open);
                    announced = true;
                }
                if !open {
                    if ends.load(Relaxed) || retries >= 3 {
                        break;
                    }
                    retries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    continue;
                }
                let mut data = vec![vec![0u8; 1600]; RING];
                let mut heads: Vec<WAVEHDR> = data.iter_mut().map(|d| WAVEHDR { lpData: d.as_mut_ptr(), dwBufferLength: d.len() as u32, ..std::mem::zeroed() }).collect();
                for q in &mut heads {
                    waveInPrepareHeader(h, q, SIZE);
                    waveInAddBuffer(h, q, SIZE);
                }
                waveInStart(h);
                let mut i = 0;
                let mut broken = false;
                loop {
                    let over = ends.load(Relaxed);
                    if over {
                        // Gives back what is half full as well.
                        waveInReset(h);
                    } else {
                        WaitForSingleObject(event, 100);
                    }
                    for _ in 0..heads.len() {
                        if std::ptr::read_unaligned(std::ptr::addr_of!(heads[i].dwFlags)) & WHDR_DONE == 0 {
                            break;
                        }
                        let recorded = heads[i].dwBytesRecorded as usize;
                        if recorded > 0 {
                            take(&data[i][..recorded]);
                            retries = 0;
                        }
                        heads[i].dwFlags &= !WHDR_DONE;
                        if !over && waveInAddBuffer(h, &mut heads[i], SIZE) != 0 {
                            broken = true;
                            break;
                        }
                        i = (i + 1) % heads.len();
                    }
                    if over || broken {
                        break;
                    }
                }
                if broken {
                    waveInReset(h);
                }
                for q in &mut heads {
                    waveInUnprepareHeader(h, q, SIZE);
                }
                waveInClose(h);
                if ends.load(Relaxed) || !broken || retries >= 3 {
                    break;
                }
                retries += 1;
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            CloseHandle(event);
        });
        rx.recv().ok()?.then_some(Mic { stop, reader: Some(reader) })
    }

    impl Mic {
        pub fn over(&self) -> bool {
            self.reader.as_ref().is_none_or(JoinHandle::is_finished)
        }
    }
    impl Drop for Mic {
        fn drop(&mut self) {
            self.stop.store(true, Relaxed);
            let _ = self.reader.take().map(JoinHandle::join);
        }
    }
}

/// The sound system of the Mac, spoken to directly. It brings the microphone into our format by itself.
#[cfg(target_os = "macos")]
mod mic {
    use std::ffi::c_void;

    #[repr(C)]
    struct Format {
        rate: f64,
        id: u32,
        flags: u32,
        packet: u32,
        frames: u32,
        frame: u32,
        channels: u32,
        bits: u32,
        none: u32,
    }
    #[repr(C)]
    struct Buffer {
        room: u32,
        data: *const u8,
        size: u32,
        user: *mut c_void,
        room_packets: u32,
        packets: *mut c_void,
        count: u32,
    }
    type Queue = *mut c_void;
    type Heard = unsafe extern "C" fn(*mut c_void, Queue, *mut Buffer, *const c_void, u32, *const c_void);
    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" {
        fn AudioQueueNewInput(format: *const Format, heard: Heard, user: *mut c_void, run: *const c_void, mode: *const c_void, flags: u32, out: *mut Queue) -> i32;
        fn AudioQueueAllocateBuffer(q: Queue, size: u32, out: *mut *mut Buffer) -> i32;
        fn AudioQueueEnqueueBuffer(q: Queue, b: *mut Buffer, count: u32, packets: *const c_void) -> i32;
        fn AudioQueueStart(q: Queue, at: *const c_void) -> i32;
        fn AudioQueueStop(q: Queue, now: u8) -> i32;
        fn AudioQueueDispose(q: Queue, now: u8) -> i32;
    }

    type Take = Box<dyn Fn(&[u8]) + Send>;
    pub struct Mic {
        queue: Queue,
        take: *mut Take,
    }

    unsafe extern "C" fn heard(user: *mut c_void, q: Queue, b: *mut Buffer, _: *const c_void, _: u32, _: *const c_void) {
        // Both live until the queue is gone.
        let (take, buffer) = (&*(user as *const Take), &*b);
        if buffer.size > 0 {
            take(std::slice::from_raw_parts(buffer.data, buffer.size as usize));
        }
        AudioQueueEnqueueBuffer(q, b, 0, std::ptr::null());
    }

    pub fn open(take: impl Fn(&[u8]) + Send + 'static) -> Option<Mic> {
        const PCM: u32 = u32::from_be_bytes(*b"lpcm");
        const WHOLE_NUMBERS: u32 = 4 | 8;
        let format = Format { rate: 16_000.0, id: PCM, flags: WHOLE_NUMBERS, packet: 2, frames: 1, frame: 2, channels: 1, bits: 16, none: 0 };
        let take = Box::into_raw(Box::new(Box::new(take) as Take));
        let mut m = Mic { queue: std::ptr::null_mut(), take };
        unsafe {
            if AudioQueueNewInput(&format, heard, take.cast(), std::ptr::null(), std::ptr::null(), 0, &mut m.queue) != 0 {
                return None;
            }
            for _ in 0..16 {
                let mut b = std::ptr::null_mut();
                if AudioQueueAllocateBuffer(m.queue, 1600, &mut b) != 0 || AudioQueueEnqueueBuffer(m.queue, b, 0, std::ptr::null()) != 0 {
                    return None;
                }
            }
            (AudioQueueStart(m.queue, std::ptr::null()) == 0).then_some(m)
        }
    }

    impl Mic {
        pub fn over(&self) -> bool {
            false
        }
    }
    impl Drop for Mic {
        fn drop(&mut self) {
            unsafe {
                if !self.queue.is_null() {
                    // Hands over what is half full, and waits until nothing uses it any more.
                    AudioQueueStop(self.queue, 1);
                    AudioQueueDispose(self.queue, 1);
                }
                drop(Box::from_raw(self.take));
            }
        }
    }
}

fn samples(b: &[u8]) -> impl Iterator<Item = f32> + '_ {
    b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
}

fn loudness(b: &[u8]) -> f32 {
    let mean = samples(b).map(|s| s * s).sum::<f32>() / (b.len() / 2).max(1) as f32;
    // Quiet speech is around -45 dB, loud speech around -15 dB.
    ((10.0 * mean.max(1e-9).log10() + 50.0) / 35.0).clamp(0.0, 1.0)
}

/// Nothing worth sending: a slip of the finger, or a microphone that is switched off.
pub fn silent(sound: &[u8]) -> bool {
    sound.len() < SECOND * 3 / 10 || samples(sound).all(|s| s.abs() < 0.003)
}

fn wav(sound: &[u8]) -> Vec<u8> {
    let n = sound.len() as u32;
    let mut w = Vec::with_capacity(sound.len() + 44);
    w.extend(b"RIFF");
    w.extend((n + 36).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1u16, 1].map(u16::to_le_bytes).concat());
    w.extend([16_000u32, SECOND as u32].map(u32::to_le_bytes).concat());
    w.extend([2u16, 16].map(u16::to_le_bytes).concat());
    w.extend(b"data");
    w.extend(n.to_le_bytes());
    w.extend(sound);
    w
}

// ── Streaming local engine (TEN VAD + Parakeet v3 via libsherpa-onnx-c-api) ──

enum Cmd {
    Start { id: u64, send: Send },
    Audio { id: u64, pcm: Vec<u8> },
    Finish { id: u64, send: Send },
    Cancel { id: u64 },
}

struct Loaded {
    _lib: Arc<Lib>,
    rec: Recognizer,
    vad: Vad,
}

/// Gentle zero-latency streaming AGC: lifts quiet microphones toward -18 dBFS without amplifying silence.
struct Leveler {
    env: f32,
    gain: f32,
}

impl Leveler {
    fn new() -> Self {
        Self { env: 0.06, gain: 1.0 }
    }

    fn process(&mut self, frame: &mut [f32]) -> f32 {
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32).sqrt();
        if rms > 0.004 {
            self.env = self.env * 0.92 + rms * 0.08;
            let want = (0.12 / self.env).clamp(1.0, 4.0);
            self.gain = self.gain * 0.85 + want * 0.15;
        }
        if (self.gain - 1.0).abs() > 0.01 {
            for s in frame.iter_mut() {
                *s = (*s * self.gain).clamp(-0.98, 0.98);
            }
        }
        rms
    }
}

struct StreamSession {
    id: u64,
    send: Send,
    leveler: Leveler,
    pending: Vec<f32>,
    overlap: VecDeque<f32>,
    fallback: Vec<f32>,
    chunks: Vec<String>,
    active_samples: usize,
    total_samples: usize,
    peak_rms: f32,
    forced_split: bool,
    load_err: Option<String>,
}

impl StreamSession {
    fn new(id: u64, send: Send, load_err: Option<String>) -> Self {
        Self {
            id,
            send,
            leveler: Leveler::new(),
            pending: Vec::with_capacity(TEN_WINDOW * 4),
            overlap: VecDeque::with_capacity(OVERLAP_SAMPLES + TEN_WINDOW),
            fallback: Vec::new(),
            chunks: Vec::new(),
            active_samples: 0,
            total_samples: 0,
            peak_rms: 0.0,
            forced_split: false,
            load_err,
        }
    }

    /// Warm up TEN VAD's RNN with 160 ms of leading silence so immediate speech at t=0 is caught cleanly.
    fn prime_vad(eng: &mut Loaded) {
        eng.vad.reset();
        let silence = [0.0f32; TEN_WINDOW];
        for _ in 0..10 {
            eng.vad.accept(&silence);
        }
    }

    fn feed_pcm(&mut self, pcm: &[u8], eng: &mut Loaded) {
        self.pending.extend(samples(pcm));
        while self.pending.len() >= TEN_WINDOW {
            let mut frame: Vec<f32> = self.pending.drain(..TEN_WINDOW).collect();
            self.feed_frame(&mut frame, eng);
        }
    }

    fn feed_frame(&mut self, frame: &mut [f32], eng: &mut Loaded) {
        let rms = self.leveler.process(frame);
        self.peak_rms = self.peak_rms.max(rms);
        self.total_samples += frame.len();

        // Keep a tiny rolling overlap window for seamless splits on long continuous monologues.
        for &s in frame.iter() {
            if self.overlap.len() == OVERLAP_SAMPLES {
                self.overlap.pop_front();
            }
            self.overlap.push_back(s);
        }

        // Keep a bounded fallback only until the first chunk succeeds (0 bytes for long recordings).
        if self.chunks.is_empty() && self.fallback.len() < FALLBACK_MAX_SAMPLES {
            let take = (FALLBACK_MAX_SAMPLES - self.fallback.len()).min(frame.len());
            self.fallback.extend_from_slice(&frame[..take]);
        }

        eng.vad.accept(frame);
        if self.drain_vad(eng) {
            self.active_samples = 0;
        } else if eng.vad.detected() {
            self.active_samples += frame.len();
            // After 15s of continuous speech, split at the first brief low-energy breath dip (or hard cap at 25s).
            // Never call vad.reset() mid-speech: Flush() pops the segment while keeping TEN VAD's RNN state locked.
            let dip_split = self.active_samples >= SOFT_SPLIT_SAMPLES && rms < 0.04;
            if dip_split || self.active_samples >= HARD_SPLIT_SAMPLES {
                eng.vad.flush();
                self.drain_vad(eng);
                self.forced_split = true;
                self.active_samples = 0;
                let tail: Vec<f32> = self.overlap.iter().copied().collect();
                for chunk in tail.chunks(TEN_WINDOW) {
                    if chunk.len() == TEN_WINDOW {
                        eng.vad.accept(chunk);
                    }
                }
            }
        } else {
            self.active_samples = 0;
        }
    }

    fn drain_vad(&mut self, eng: &mut Loaded) -> bool {
        let segs = eng.vad.pop_segments();
        if segs.is_empty() {
            return false;
        }
        let mut added = false;
        for seg in segs {
            if seg.len() < RATE * 8 / 100 {
                continue;
            }
            let text = eng.rec.transcribe(&seg);
            if !text.is_empty() {
                append_chunk(&mut self.chunks, &text, self.forced_split);
                self.forced_split = false;
                if !self.fallback.is_empty() {
                    self.fallback.clear();
                    self.fallback.shrink_to_fit();
                }
                added = true;
            }
        }
        if added {
            (self.send)(Msg::HeardPart(self.id, self.chunks.join(" ")));
        }
        true
    }

    fn finish(mut self, eng: Option<&mut Loaded>) -> Result<String, Fail> {
        if let Some(e) = self.load_err {
            return Err(Fail::Says(e));
        }
        let Some(eng) = eng else {
            return Err(Fail::Says("local engine unavailable".into()));
        };
        // Feed any partial tail frame + 0.5s trailing silence, then ALWAYS flush unconditionally.
        if !self.pending.is_empty() {
            self.pending.resize(TEN_WINDOW, 0.0);
            let mut frame = std::mem::take(&mut self.pending);
            self.feed_frame(&mut frame, eng);
        }
        let silence = [0.0f32; TEN_WINDOW];
        for _ in 0..(RATE / 2 / TEN_WINDOW) {
            eng.vad.accept(&silence);
        }
        eng.vad.flush();
        self.drain_vad(eng);
        eng.vad.reset();

        // Safety net: if a short quiet utterance had audio energy but stayed under VAD threshold, decode directly.
        if self.chunks.is_empty() && self.total_samples >= RATE * 3 / 10 && self.peak_rms >= 0.004 && !self.fallback.is_empty() {
            let text = eng.rec.transcribe(&self.fallback);
            if !text.is_empty() {
                self.chunks.push(text);
            }
        }
        Ok(self.chunks.join(" "))
    }
}

/// Joins decoded chunks cleanly, deduplicating 1-3 overlapping boundary words after a forced continuous-speech split.
fn append_chunk(chunks: &mut Vec<String>, next: &str, dedup_overlap: bool) {
    let next = next.trim();
    if next.is_empty() {
        return;
    }
    if dedup_overlap {
        if let Some(prev) = chunks.last() {
            let norm = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
            let pw: Vec<String> = prev.split_whitespace().map(norm).filter(|w| !w.is_empty()).collect();
            let nw_raw: Vec<&str> = next.split_whitespace().collect();
            let nw: Vec<String> = nw_raw.iter().map(|w| norm(w)).collect();
            let max_k = pw.len().min(nw.len()).min(3);
            let mut skip = 0;
            for k in (1..=max_k).rev() {
                if pw[pw.len() - k..] == nw[..k] {
                    skip = k;
                    break;
                }
            }
            if skip > 0 {
                let rest = nw_raw[skip..].join(" ");
                if !rest.is_empty() {
                    chunks.push(rest);
                }
                return;
            }
        }
    }
    chunks.push(next.into());
}

fn load_local_engine() -> Result<Loaded, String> {
    let dir = PARAKEET.home();
    if let Some(f) = [LIB_API, LIB_ORT, TEN_VAD_FILE].iter().chain(PARAKEET.files).find(|f| !dir.join(f).is_file()) {
        return Err(format!("{} ?", dir.join(f).display()));
    }
    let lib = Lib::load(&dir)?;
    // 2-3 threads run Parakeet v3 at ~13x real-time while keeping user PCs responsive.
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 4).clamp(2, 3)) as i32;
    let rec = Recognizer::parakeet(lib.clone(), &dir, threads)?;
    // max_speech_duration=60 prevents sherpa-onnx from silently raising the threshold to 0.90 mid-sentence;
    // our Rust loop performs dip-aware splits between 15s and 25s without resetting TEN VAD's RNN state.
    let vad = Vad::ten(lib.clone(), &dir.join(TEN_VAD_FILE), 0.25, 0.45, 0.12, 60.0, 60.0)?;
    Ok(Loaded { _lib: lib, rec, vad })
}

fn lower_thread_priority() {
    #[cfg(target_os = "linux")]
    unsafe {
        // On Linux (NPTL), PRIO_PROCESS with tid 0 adjusts only the current worker thread.
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

fn local_worker() -> &'static mpsc::Sender<Cmd> {
    static TX: OnceLock<mpsc::Sender<Cmd>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let _ = std::thread::Builder::new().name("synagy-voice".into()).spawn(move || {
            lower_thread_priority();
            let mut loaded: Option<Loaded> = None;
            let mut session: Option<StreamSession> = None;
            loop {
                let cmd = if session.is_some() {
                    match rx.recv() {
                        Ok(c) => c,
                        Err(_) => break,
                    }
                } else {
                    match rx.recv_timeout(IDLE_UNLOAD) {
                        Ok(c) => c,
                        Err(RecvTimeoutError::Timeout) => {
                            // Release model weights back to the OS while Voice is not in use.
                            loaded = None;
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                };
                match cmd {
                    Cmd::Start { id, send } => {
                        let load_err = if loaded.is_none() {
                            match load_local_engine() {
                                Ok(eng) => {
                                    loaded = Some(eng);
                                    None
                                }
                                Err(e) => Some(e),
                            }
                        } else {
                            None
                        };
                        if let Some(eng) = &mut loaded {
                            StreamSession::prime_vad(eng);
                        }
                        session = Some(StreamSession::new(id, send, load_err));
                    }
                    Cmd::Audio { id, pcm } => {
                        if let (Some(s), Some(eng)) = (&mut session, &mut loaded) {
                            if s.id == id {
                                s.feed_pcm(&pcm, eng);
                            }
                        }
                    }
                    Cmd::Finish { id, send } => {
                        if let Some(s) = session.take() {
                            if s.id == id {
                                let res = s.finish(loaded.as_mut());
                                send(Msg::Heard(id, res));
                            } else {
                                session = Some(s);
                            }
                        }
                    }
                    Cmd::Cancel { id } => {
                        if session.as_ref().is_some_and(|s| s.id == id) {
                            session = None;
                            if let Some(eng) = &mut loaded {
                                eng.vad.reset();
                            }
                        }
                    }
                }
            }
        });
        tx
    })
}

/// Runs an already-buffered PCM clip through the streaming TEN VAD + Parakeet engine (for retries or tests).
fn local_stream_buffer(sound: &[u8]) -> Result<String, Fail> {
    let (tx, rx) = mpsc::channel();
    let id = 0u64;
    let send: Send = Arc::new(move |m| {
        if let Msg::Heard(_, r) = m {
            let _ = tx.send(r);
        }
    });
    let w = local_worker();
    let _ = w.send(Cmd::Start { id, send: send.clone() });
    for chunk in sound.chunks(SECOND / 4) {
        let _ = w.send(Cmd::Audio { id, pcm: chunk.to_vec() });
    }
    let _ = w.send(Cmd::Finish { id, send });
    rx.recv().unwrap_or_else(|_| Err(Fail::Says("local worker stopped".into())))
}

// ── Buffered Speech to text (API providers & non-streaming local models) ──

/// Writes down what was said and reports it under the number `n`. Without a chosen language, `window` only says which
/// local model is the right one, and the model finds out the rest.
pub fn write_down(n: u64, cfg: &Config, window: Lang, sound: Arc<Vec<u8>>, send: Send) {
    let source = cfg.voice.clone();
    let spoken = crate::lang::spoken(&cfg.spoken);
    let model = api(&source).map_or(String::new(), |a| model(cfg, a));
    std::thread::spawn(move || {
        let r = match api(&source) {
            Some(a) => {
                let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(cache);
                let _ = std::fs::create_dir_all(&dir);
                let file = dir.join(format!("synagy-code-{}-{n}.wav", std::process::id()));
                let leveled = level(&sound);
                let res = crate::config::write_private(&file, &wav(&leveled))
                    .map_err(|e| Fail::Says(e.to_string()))
                    .and_then(|_| ask(a, a.url, &model, spoken, &key(a.id, a.env).ok_or(Fail::Key)?, &file));
                let _ = std::fs::remove_file(&file);
                res
            }
            None => match on_disk(spoken.unwrap_or(window)) {
                Some(m) if m.streaming => local_stream_buffer(&sound),
                Some(m) => {
                    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(cache);
                    let _ = std::fs::create_dir_all(&dir);
                    let file = dir.join(format!("synagy-code-{}-{n}.wav", std::process::id()));
                    let leveled = level(&sound);
                    let res = crate::config::write_private(&file, &wav(&leveled))
                        .map_err(|e| Fail::Says(e.to_string()))
                        .and_then(|_| local(m, spoken, &file, &leveled));
                    let _ = std::fs::remove_file(&file);
                    res
                }
                None => Err(Fail::Says("model ?".into())),
            },
        };
        send(Msg::Heard(n, r));
    });
}

fn ask(a: &Api, url: &str, model: &str, spoken: Option<Lang>, key: &str, file: &Path) -> Result<String, Fail> {
    let says = |e: std::io::Error| Fail::Says(e.to_string());
    let mut c = os::command("curl");
    c.args(["-sS", "-m", "180", "-K", "-", "-w", "\n%{http_code}"]);
    let mut url = url.to_string();
    let word = if a.id == "deepgram" {
        // Its model is part of the address, so whatever has a meaning there is written in numbers.
        url += &model.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
        url += &spoken.map_or("&detect_language=true".into(), |l| format!("&language={}", speech(l)));
        c.args(["-H", "Content-Type: audio/wav", "--data-binary"]).arg(format!("@{}", file.display()));
        "Token"
    } else {
        if let Some(l) = spoken {
            c.arg("--form-string").arg(format!("language={}", speech(l)));
        }
        c.arg("--form-string").arg(format!("model={model}")).arg("-F").arg(format!("file=@\"{}\";type=audio/wav", file.display()));
        "Bearer"
    };
    let mut c = c.arg(url).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(says)?;
    // The key goes in through a pipe, so that it never shows up in the list of processes.
    if let Some(mut i) = c.stdin.take() {
        let _ = writeln!(i, "header = \"Authorization: {word} {key}\"");
    }
    let o = c.wait_with_output().map_err(says)?;
    if !o.status.success() {
        return Err(Fail::Says(short(&String::from_utf8_lossy(&o.stderr))));
    }
    answer(&String::from_utf8_lossy(&o.stdout))
}

/// Reads the reply of a provider, with the HTTP status in the last line.
fn answer(t: &str) -> Result<String, Fail> {
    let (body, code) = t.rsplit_once('\n').unwrap_or((t, ""));
    if matches!(code, "401" | "403") {
        return Err(Fail::Key);
    }
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let text = v["text"].as_str().or_else(|| v["results"]["channels"][0]["alternatives"][0]["transcript"].as_str());
    match text {
        Some(t) if code == "200" => Ok(t.trim().into()),
        _ => Err(Fail::Says(short(v["error"]["message"].as_str().or_else(|| v["err_msg"].as_str()).unwrap_or(&format!("HTTP {code}"))))),
    }
}

fn short(t: &str) -> String {
    t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().chars().take(160).collect()
}

/// What services and models call a language when it is spoken.
fn speech(l: Lang) -> &'static str {
    match l.code() {
        "nb" => "no",
        c => c.split('-').next().unwrap_or(c),
    }
}

/// A tenth of a second.
const STEP: usize = SECOND / 10;

/// How loud every step is, and how loud the loud ones are.
fn steps(sound: &[u8]) -> (Vec<f32>, f32) {
    let loud: Vec<f32> = sound.chunks(STEP).map(|b| (samples(b).map(|s| s * s).sum::<f32>() / (b.len() / 2).max(1) as f32).sqrt()).collect();
    let mut order = loud.clone();
    order.sort_by(f32::total_cmp);
    let top = order.get(order.len() * 95 / 100).copied().unwrap_or(0.0);
    (loud, top)
}

/// Cuts out the spans in which somebody speaks, in seconds, and fills each piece up with silence. The engine lets
/// Whisper write six tokens per second of a file, and a sentence in Thai, Japanese or Persian takes up to twice as many:
/// it would end in the middle of a word. A span that is too long for that ends at its quietest place.
fn cut(sound: &[u8], spans: &[(f32, f32)]) -> Vec<Vec<u8>> {
    const LONGEST: usize = 140;
    let (loud, _) = steps(sound);
    let mut out = vec![];
    for &(from, to) in spans {
        let (mut from, to) = (((from * 10.0) as usize).saturating_sub(2), ((to * 10.0).ceil() as usize + 2).min(loud.len()));
        while from < to {
            let near = |k: &usize| loud[k - 1].max(loud[*k]).max(loud[k + 1]);
            let end = if to - from <= LONGEST { to } else { (from + LONGEST / 2..from + LONGEST).min_by(|a, b| near(a).total_cmp(&near(b))).unwrap_or(to) };
            let mut piece = sound[from * STEP..(end * STEP).min(sound.len())].to_vec();
            piece.resize((piece.len() * 11 / 5).clamp(SECOND * 3, SECOND * 147 / 5) & !1, 0);
            out.push(piece);
            from = end;
        }
    }
    out
}

/// Brings what was said more quietly up to the rest. Whoever turns away from the microphone gets quieter, and the
/// detector of speech takes that for silence. Real silence stays as it is.
fn level(sound: &[u8]) -> Vec<u8> {
    let (loud, top) = steps(sound);
    if loud.is_empty() {
        return vec![];
    }
    let around = |i: usize, n: usize| i.saturating_sub(n)..(i + n + 1).min(loud.len());
    // The loudest within a second counts, so that the gain does not follow every syllable.
    let gain: Vec<f32> = (0..loud.len())
        .map(|i| {
            let near = loud[around(i, 10)].iter().copied().fold(0.0, f32::max);
            if near > (top * 0.03).max(0.0008) { (top / near).clamp(1.0, 12.0) } else { 1.0 }
        })
        .collect();
    let soft: Vec<f32> = (0..gain.len()).map(|i| gain[around(i, 3)].iter().sum::<f32>() / around(i, 3).len() as f32).collect();
    let mut out = Vec::with_capacity(sound.len());
    for (i, c) in sound.chunks_exact(2).enumerate() {
        let at = (i as f32 / (STEP / 2) as f32 - 0.5).max(0.0);
        let (k, part) = (at as usize, at.fract());
        let g = soft[k] * (1.0 - part) + soft[(k + 1).min(soft.len() - 1)] * part;
        out.extend(((i16::from_le_bytes([c[0], c[1]]) as f32 * g).clamp(-32000.0, 32000.0) as i16).to_le_bytes());
    }
    out
}

// ── The local models ──

#[derive(Clone, Copy)]
struct Part {
    url: &'static str,
    size: u64,
    sha: &'static str,
    /// What to take out of the archive. Empty: single VAD file copied to `vad_name`.
    take: &'static [&'static str],
    /// True for the model weights archive (reused on upgrade when already on disk).
    weights: bool,
}

const TEN_VAD_FILE: &str = "ten-vad.onnx";
/// Finds the pieces of speech in a file by itself, and writes them down.
const FINDS: &str = if cfg!(windows) { "sherpa-onnx-vad-with-offline-asr.exe" } else { "sherpa-onnx-vad-with-offline-asr" };
/// Writes down every file it is given as one piece.
const TAKES: &str = if cfg!(windows) { "sherpa-onnx-offline.exe" } else { "sherpa-onnx-offline" };
/// Only tells where in a file somebody speaks.
const TELLS: &str = if cfg!(windows) { "sherpa-onnx-vad.exe" } else { "sherpa-onnx-vad" };
/// Reads a file from its beginning to its end, as if it was listening.
const FLOWS: &str = if cfg!(windows) { "sherpa-onnx.exe" } else { "sherpa-onnx" };
const RUNTIME: &str = LIB_ORT;

/// Where the engine looks for its library.
const LIBRARIES: &str = if cfg!(target_os = "macos") { "DYLD_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" };

/// A model that writes down speech on this computer.
pub struct Local {
    dir: &'static str,
    engine: &'static str,
    model: Part,
    files: &'static [&'static str],
    args: &'static [&'static str],
    /// How it is told the language. One without this finds out by itself.
    tell: Option<&'static str>,
    /// True for models backed by our persistent in-process TEN VAD + C-API streaming worker.
    streaming: bool,
}

/// NVIDIA's Parakeet v3 (CC BY 4.0): fast and exact, for these languages.
const EUROPE: [&str; 14] = ["en", "de", "es", "fr", "it", "pt", "nl", "cs", "da", "fi", "ro", "hu", "uk", "ru"];
/// It also knows these, but Whisper gets far fewer words wrong there.
const WEAK: [&str; 3] = ["el", "pl", "sv"];
static PARAKEET: Local = Local {
    dir: "parakeet-v3",
    engine: LIB_API,
    model: Part {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
        size: 488_140_948,
        sha: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
        take: &["*/encoder.int8.onnx", "*/encoder.int8.weights", "*/decoder.int8.onnx", "*/joiner.int8.onnx", "*/tokens.txt"],
        weights: true,
    },
    files: &["encoder.int8.onnx", "encoder.int8.weights", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"],
    args: &["--encoder=encoder.int8.onnx", "--decoder=decoder.int8.onnx", "--joiner=joiner.int8.onnx", "--tokens=tokens.txt", "--model-type=nemo_transducer"],
    tell: None,
    streaming: true,
};
/// NVIDIA's Nemotron 3.5 ASR (OpenMDW 1.1): for two large languages that Whisper hears badly.
const SOUTH: [&str; 2] = ["ar", "hi"];
static NEMOTRON: Local = Local {
    dir: "nemotron-3.5",
    engine: FLOWS,
    model: Part {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-1120ms-int8-2026-06-11.tar.bz2",
        size: 475_276_334,
        sha: "adbdd5e9fef87300c37cebfcfc4f1ebe56845c860c8a760af0a1dd65ce9beed3",
        take: &["*/encoder.int8.onnx", "*/decoder.int8.onnx", "*/joiner.int8.onnx", "*/tokens.txt"],
        weights: true,
    },
    files: &["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"],
    args: &["--encoder=encoder.int8.onnx", "--decoder=decoder.int8.onnx", "--joiner=joiner.int8.onnx", "--tokens=tokens.txt"],
    tell: Some("--language="),
    streaming: false,
};
/// Meta's Omnilingual ASR (Apache 2.0): small and without punctuation, but the only one that can be read in Bengali.
static OMNILINGUAL: Local = Local {
    dir: "omnilingual",
    engine: FINDS,
    model: Part {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-omnilingual-asr-1600-languages-300M-ctc-v2-int8-2026-02-05.tar.bz2",
        size: 292_313_120,
        sha: "951b32409aade32bd525310bb39e9666773ba3fc611a39e817f620936d76c631",
        take: &["*/model.int8.onnx", "*/tokens.txt"],
        weights: true,
    },
    files: &["model.int8.onnx", "tokens.txt"],
    args: &["--omnilingual-asr-model=model.int8.onnx", "--tokens=tokens.txt"],
    tell: None,
    streaming: false,
};
/// OpenAI's Whisper Turbo (MIT): slower, for all the others.
static WHISPER: Local = Local {
    dir: "whisper-turbo",
    engine: TAKES,
    model: Part {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-whisper-turbo.tar.bz2",
        size: 563_790_207,
        sha: "b11acbbcd660b44a8e0df33724feb5aaa709cf65668f2823d59f656312544f22",
        take: &["*/turbo-encoder.int8.onnx", "*/turbo-decoder.int8.onnx", "*/turbo-tokens.txt"],
        weights: true,
    },
    files: &["turbo-encoder.int8.onnx", "turbo-decoder.int8.onnx", "turbo-tokens.txt"],
    args: &["--whisper-encoder=turbo-encoder.int8.onnx", "--whisper-decoder=turbo-decoder.int8.onnx", "--tokens=turbo-tokens.txt", "--model-type=whisper"],
    tell: Some("--whisper-language="),
    streaming: false,
};

impl Local {
    fn home(&self) -> PathBuf {
        data().join("voice").join(self.dir)
    }
    fn vad_file(&self) -> &'static str {
        if self.streaming { TEN_VAD_FILE } else { "vad.onnx" }
    }
    fn is_installed(&self) -> bool {
        let dir = self.home();
        if self.streaming {
            [LIB_API, LIB_ORT, TEN_VAD_FILE].iter().chain(self.files).all(|f| dir.join(f).is_file())
        } else {
            dir.is_dir()
        }
    }
    /// What has to be loaded for it, in megabytes.
    pub fn size(&self) -> u64 {
        let existing = self.home();
        let reuse = self.streaming && self.files.iter().all(|f| existing.join(f).is_file());
        parts(self).map_or(0, |p| p.iter().filter(|x| !(x.weights && reuse)).map(|p| p.size).sum::<u64>() / 1_000_000)
    }
}

/// The right model for a language.
pub fn best(l: Lang) -> &'static Local {
    match l.code() {
        c if EUROPE.contains(&c) => &PARAKEET,
        c if SOUTH.contains(&c) => &NEMOTRON,
        "bn" => &OMNILINGUAL,
        _ => &WHISPER,
    }
}
/// The one that is there for it. Whisper knows every language, the others only their own.
fn on_disk(l: Lang) -> Option<&'static Local> {
    [best(l), &WHISPER].into_iter().chain(WEAK.contains(&l.code()).then_some(&PARAKEET)).find(|m| m.is_installed())
}

/// The engine (sherpa-onnx, Apache 2.0), the model, and a speech detector (TEN VAD for streaming, Silero for CLI models).
fn parts(model: &Local) -> Option<[Part; 3]> {
    let engine = if model.streaming {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts-lib.tar.bz2",
                size: 8_477_986,
                sha: "cb82aa455d4058ab68b64ba0db79f35aabc407c93b679608116555ea1b6a18ae",
                take: &["*/lib/sherpa-onnx-c-api.dll", "*/lib/onnxruntime.dll"],
                weights: false,
            },
            ("linux", "x86_64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-x64-shared-no-tts-lib.tar.bz2",
                size: 10_496_079,
                sha: "dcf27991f0c4becbc631087df6bb7459ebd9a87cbf7d92d5fbd4c77a7ba61293",
                take: &["*/lib/libsherpa-onnx-c-api.so", "*/lib/libonnxruntime.so"],
                weights: false,
            },
            ("linux", "aarch64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-aarch64-shared-cpu-lib.tar.bz2",
                size: 13_572_156,
                sha: "1d2aa0aa974438cca101bb7cbf54995bf305ac0f6992d058f2b3fe29b5c2008c",
                take: &["*/lib/libsherpa-onnx-c-api.so", "*/lib/libonnxruntime.so"],
                weights: false,
            },
            ("macos", "aarch64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-arm64-shared-no-tts-lib.tar.bz2",
                size: 9_360_453,
                sha: "2862e2cbd00c5a94e1a939b48f56b9d15f3a7361535e63deb92937d1928539b5",
                take: &["*/lib/libsherpa-onnx-c-api.dylib", "*/lib/libonnxruntime.dylib"],
                weights: false,
            },
            ("macos", "x86_64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-x64-shared-no-tts-lib.tar.bz2",
                size: 10_712_221,
                sha: "103ce1db60b4e30a4b2c52a9c852f8fb3c3376ebe808eff69f6063cd2bc377a4",
                take: &["*/lib/libsherpa-onnx-c-api.dylib", "*/lib/libonnxruntime.dylib"],
                weights: false,
            },
            _ => return None,
        }
    } else {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts.tar.bz2",
                size: 32_427_158,
                sha: "156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8",
                take: &["*/bin/sherpa-onnx-vad-with-offline-asr.exe", "*/bin/sherpa-onnx-offline.exe", "*/bin/sherpa-onnx.exe", "*/bin/sherpa-onnx-vad.exe", "*/bin/onnxruntime.dll"],
                weights: false,
            },
            ("linux", "x86_64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-x64-shared-no-tts.tar.bz2",
                size: 41_877_951,
                sha: "cfcec5d93bf52bd3d4653fe766a6cf6018ca2986563a4245617b9353c1eb1327",
                take: &["*/bin/sherpa-onnx-vad-with-offline-asr", "*/bin/sherpa-onnx-offline", "*/bin/sherpa-onnx", "*/bin/sherpa-onnx-vad", "*/lib/libonnxruntime.so"],
                weights: false,
            },
            ("linux", "aarch64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-aarch64-shared-cpu.tar.bz2",
                size: 43_867_763,
                sha: "e17a7c8a8871863f7d6ea5521d33b1ac9700dbf5ee131772834fbe17a1eced4e",
                take: &["*/bin/sherpa-onnx-vad-with-offline-asr", "*/bin/sherpa-onnx-offline", "*/bin/sherpa-onnx", "*/bin/sherpa-onnx-vad", "*/lib/libonnxruntime.so"],
                weights: false,
            },
            ("macos", "aarch64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-arm64-shared-no-tts.tar.bz2",
                size: 30_081_908,
                sha: "3cc8adbcccd438e6246c830ad27dff1bae7606fe83353a0af513b4c920dda824",
                take: &["*/bin/sherpa-onnx-vad-with-offline-asr", "*/bin/sherpa-onnx-offline", "*/bin/sherpa-onnx", "*/bin/sherpa-onnx-vad", "*/lib/libonnxruntime*.dylib"],
                weights: false,
            },
            ("macos", "x86_64") => Part {
                url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-x64-shared-no-tts.tar.bz2",
                size: 33_829_674,
                sha: "d91a4de138514c454adc7f5c684358e1a8d32b6478ea0ac53529b3ff0e72598c",
                take: &["*/bin/sherpa-onnx-vad-with-offline-asr", "*/bin/sherpa-onnx-offline", "*/bin/sherpa-onnx", "*/bin/sherpa-onnx-vad", "*/lib/libonnxruntime*.dylib"],
                weights: false,
            },
            _ => return None,
        }
    };
    let vad = if model.streaming {
        Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/ten-vad.onnx",
            size: 332_211,
            sha: "718cb7eef47e3cf5ddbe7e967a7503f46b8b469c0706872f494dfa921b486206",
            take: &[],
            weights: false,
        }
    } else {
        Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.int8.onnx",
            size: 212_860,
            sha: "c36d490aff5ab924ca6c7aeec4d8f6bd3d22db6fa17611b9c5b17eae58ac3a20",
            take: &[],
            weights: false,
        }
    };
    Some([engine, model.model, vad])
}

/// Downloads a local model. Reports percents, and at the end whether it worked. Set `stop` to give up;
/// what is there already is used the next time, and existing weights are reused when upgrading.
pub fn install(model: &'static Local, stop: Arc<AtomicBool>, send: Send) {
    std::thread::spawn(move || {
        let r = fetch(model, &data().join("voice").join("new"), &stop, &|p| send(Msg::Loading(p)));
        send(Msg::Installed(if stop.load(Relaxed) { None } else { Some(r) }));
    });
}

fn fetch(model: &Local, new: &Path, stop: &AtomicBool, tell: &dyn Fn(u8)) -> Result<(), String> {
    let says = |e: std::io::Error| e.to_string();
    let all_parts = parts(model).ok_or("x86_64, aarch64")?;
    let ready = new.join("ready");
    std::fs::create_dir_all(&ready).map_err(says)?;

    let existing = model.home();
    let reuse_model = model.files.iter().all(|f| existing.join(f).is_file());
    let need: Vec<&Part> = all_parts.iter().filter(|p| !(p.weights && reuse_model)).collect();

    let whole: u64 = need.iter().map(|p| p.size).sum::<u64>().max(1);
    let (mut before, mut last) = (0, u8::MAX);
    let mut files = vec![];
    for p in &need {
        let file = new.join(p.url.rsplit('/').next().unwrap_or("part"));
        let mut have = std::fs::metadata(&file).map_or(0, |m| m.len());
        if have < p.size {
            // Through a pipe, so that the download ends together with the window.
            let mut c = os::command("curl").args(["-fsSL", "--connect-timeout", "20", "-C", &have.to_string(), p.url]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(says)?;
            let mut to = std::fs::OpenOptions::new().create(true).append(true).open(&file).map_err(says)?;
            let mut from = c.stdout.take().ok_or("curl")?;
            let mut b = vec![0; 1 << 16];
            let mut wrong = None;
            loop {
                if stop.load(Relaxed) {
                    let _ = c.kill();
                    let _ = c.wait();
                    return Ok(());
                }
                let n = from.read(&mut b).unwrap_or(0);
                if n == 0 {
                    break;
                }
                if let Err(e) = to.write_all(&b[..n]) {
                    let _ = c.kill();
                    wrong = Some(e.to_string());
                    break;
                }
                have += n as u64;
                // The last two percent are for unpacking.
                let now = ((before + have) * 98 / whole).min(98) as u8;
                if now != last {
                    last = now;
                    tell(now);
                }
            }
            drop(from);
            let o = c.wait_with_output().map_err(says)?;
            if let Some(e) = wrong {
                return Err(e);
            }
            if !o.status.success() {
                return Err(short(&String::from_utf8_lossy(&o.stderr)));
            }
        }
        before += p.size;
        files.push(file);
    }
    tell(98);
    let vad_name = model.vad_file();
    // Checking and unpacking take a while, so all of them at once.
    std::thread::scope(|s| {
        let jobs: Vec<_> = need.iter().zip(&files).map(|(p, f)| s.spawn(|| unpack(p, f, &ready, vad_name))).collect();
        jobs.into_iter().try_for_each(|j| j.join().unwrap_or_else(|_| Err("tar".into())))
    })?;
    if stop.load(Relaxed) {
        return Ok(());
    }
    if reuse_model {
        for f in model.files {
            let dst = ready.join(f);
            if !dst.is_file() {
                let src = existing.join(f);
                if std::fs::hard_link(&src, &dst).is_err() {
                    std::fs::copy(&src, &dst).map_err(says)?;
                }
            }
        }
    }
    if existing.exists() {
        let old = data().join("voice").join("old");
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(&existing, &old).map_err(says)?;
        if let Err(e) = std::fs::rename(&ready, &existing) {
            let _ = std::fs::rename(&old, &existing);
            return Err(e.to_string());
        }
        let _ = std::fs::remove_dir_all(&old);
    } else {
        std::fs::rename(&ready, &existing).map_err(says)?;
    }
    std::fs::remove_dir_all(new).map_err(says)
}

fn unpack(p: &Part, file: &Path, to: &Path, vad_name: &str) -> Result<(), String> {
    let says = |e: std::io::Error| e.to_string();
    if !os::sha256(file).map_err(says)?.starts_with(p.sha) {
        // Damaged, so the next try has to start over.
        let _ = std::fs::remove_file(file);
        return Err("sha256".into());
    }
    if p.take.is_empty() {
        return std::fs::copy(file, to.join(vad_name)).map(|_| ()).map_err(says);
    }
    let mut c = os::command(os::tar());
    c.arg("-xjf").arg(file).arg("-C").arg(to);
    if !cfg!(target_os = "linux") {
        // All files of one archive lie equally deep.
        c.arg("--strip-components").arg(p.take[0].matches('/').count().to_string());
    } else {
        c.args(["--no-same-owner", "--wildcards", "--transform", "s|.*/||"]);
    }
    let o = c.args(p.take).output().map_err(says)?;
    if o.status.success() { Ok(()) } else { Err(short(&String::from_utf8_lossy(&o.stderr))) }
}

fn local(model: &Local, spoken: Option<Lang>, file: &Path, sound: &[u8]) -> Result<String, Fail> {
    let dir = model.home();
    if let Some(f) = [model.engine, RUNTIME].iter().chain(model.files).find(|f| !dir.join(f).is_file()) {
        return Err(Fail::Says(format!("{} ?", dir.join(f).display())));
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(2, 8));
    let mut c = os::command(dir.join(model.engine));
    let mut own = vec![];
    if model.engine == FLOWS {
        if spoken.is_none() {
            c.arg("--language=auto");
        }
    } else if model.engine == FINDS {
        // Cut only at long pauses: from half a sentence no model knows what was meant, and often not even which language it is.
        c.args(["--silero-vad-model=vad.onnx", "--silero-vad-min-silence-duration=1.5", "--silero-vad-max-speech-duration=25"]);
    } else {
        // Whisper makes up sentences for breath and noise, so it only gets what the detector takes for speech.
        let o = os::command(dir.join(TELLS))
            .current_dir(&dir)
            .env(LIBRARIES, &dir)
            .args(["--silero-vad-model=vad.onnx", "--silero-vad-min-silence-duration=1", "--silero-vad-max-speech-duration=14"])
            .arg(file)
            .arg(if cfg!(windows) { "NUL" } else { "/dev/null" })
            .stdin(Stdio::null())
            .output()
            .map_err(|e| Fail::Says(e.to_string()))?;
        if !o.status.success() {
            return Err(Fail::Says(short(&String::from_utf8_lossy(&o.stderr))));
        }
        for (i, piece) in cut(sound, &spans(&String::from_utf8_lossy(&o.stderr))).iter().enumerate() {
            own.push(file.with_extension(format!("{i}.wav")));
            crate::config::write_private(&own[i], &wav(piece)).map_err(|e| Fail::Says(e.to_string()))?;
        }
        if own.is_empty() {
            return Ok(String::new());
        }
    }
    let o = c
        .current_dir(&dir)
        .env(LIBRARIES, &dir)
        .args(model.args)
        .args(model.tell.zip(spoken).map(|(t, l)| format!("{t}{}", speech(l))))
        .arg(format!("--num-threads={threads}"))
        .args(if own.is_empty() { vec![file.to_path_buf()] } else { own.clone() })
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Fail::Says(e.to_string()))?;
    for p in own {
        let _ = std::fs::remove_file(p);
    }
    if o.status.success() { Ok(pieces(&String::from_utf8_lossy(&o.stdout))) } else { Err(Fail::Says(short(&String::from_utf8_lossy(&o.stderr)))) }
}

/// The detector prints one line per piece of speech: `0.070 -- 8.792`.
fn spans(t: &str) -> Vec<(f32, f32)> {
    t.lines().filter_map(|l| l.split_once(" -- ")).filter_map(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?))).collect()
}

/// The engine prints one line per piece of speech, `0.134 -- 2.720: Hello there.` or `{"text": "Hello there.", …}`.
/// Parakeet has no sign for the ς at the end of Greek words.
fn pieces(t: &str) -> String {
    let said = |l: &str| {
        if l.starts_with('{') {
            return serde_json::from_str::<Value>(l).ok()?["text"].as_str().map(|t| t.trim().to_string());
        }
        let (time, text) = l.split_once(": ")?;
        let (a, b) = time.split_once(" -- ")?;
        (a.trim().parse::<f32>().is_ok() && b.trim().parse::<f32>().is_ok()).then(|| text.trim().replace("<unk>", "ς"))
    };
    t.lines().filter_map(said).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_lines() {
        assert_eq!(pieces("Started\n0.134 -- 2.720: Alles hat ein Ende: die Wurst.\n3.1 -- 4.2:  \n5.0 -- 6.0: Ja.\n"), "Alles hat ein Ende: die Wurst. Ja.");
        assert_eq!(pieces("0.1 -- 2.0: τη<unk> εποχή<unk>\n"), "της εποχής");
        assert_eq!(pieces("/tmp/a.0.wav\n{\"lang\": \"ja\", \"text\": \" はい。\", \"tokens\": []}\n----\n/tmp/a.1.wav\n{\"text\": \"次へ\"}\nnum threads: 4\n"), "はい。 次へ");
    }

    #[test]
    fn overlap_deduplication_joins_cleanly() {
        let mut chunks = vec!["Die Sedimente im Fluss".to_string()];
        append_chunk(&mut chunks, "im Fluss verteilen sich.", true);
        assert_eq!(chunks.join(" "), "Die Sedimente im Fluss verteilen sich.");

        let mut chunks = vec!["Das ist ein Test,".to_string()];
        append_chunk(&mut chunks, "test der klappt.", true);
        assert_eq!(chunks.join(" "), "Das ist ein Test, der klappt.");

        // Without forced_split flag, intentional repeated words are preserved.
        let mut chunks = vec!["Ja".to_string()];
        append_chunk(&mut chunks, "Ja genau.", false);
        assert_eq!(chunks.join(" "), "Ja Ja genau.");
    }

    #[test]
    fn streaming_leveler_lifts_quiet_speech_and_keeps_silence_quiet() {
        let mut lv = Leveler::new();
        let mut silence = vec![0.0005f32; TEN_WINDOW];
        lv.process(&mut silence);
        assert!(silence.iter().all(|s| s.abs() < 0.002));

        // Feed quiet speech (~-32 dBFS, RMS ~0.025) and verify gain rises smoothly.
        for _ in 0..40 {
            let mut quiet: Vec<f32> = (0..TEN_WINDOW).map(|i| (i as f32 * 0.2).sin() * 0.035).collect();
            lv.process(&mut quiet);
        }
        let mut probe: Vec<f32> = (0..TEN_WINDOW).map(|i| (i as f32 * 0.2).sin() * 0.035).collect();
        lv.process(&mut probe);
        let peak = probe.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.10 && peak <= 0.98, "expected lifted peak, got {peak}");
    }

    #[test]
    fn answers() {
        assert_eq!(answer("{\"text\":\" Hallo \"}\n200"), Ok("Hallo".into()));
        assert_eq!(answer("{\"results\":{\"channels\":[{\"alternatives\":[{\"transcript\":\"Hi\"}]}]}}\n200"), Ok("Hi".into()));
        assert_eq!(answer("{\"err_code\":\"INVALID_AUTH\"}\n401"), Err(Fail::Key));
        assert_eq!(answer("{\"error\":{\"message\":\"No credits\"}}\n402"), Err(Fail::Says("No credits".into())));
        assert_eq!(answer("<html>\n502"), Err(Fail::Says("HTTP 502".into())));
    }

    #[test]
    fn sound() {
        let loud: Vec<u8> = (0..SECOND / 2).flat_map(|i| (((i as f32 * 0.1).sin() * 9000.0) as i16).to_le_bytes()).collect();
        assert!(silent(&vec![0; SECOND]) && silent(&loud[..2000]) && !silent(&loud));
        assert!(loudness(&loud) > 0.8 && loudness(&vec![0; 1600]) == 0.0);
        assert_eq!(wav(&loud).len(), SECOND + 44);
    }

    #[test]
    fn quiet_words_come_up_and_silence_does_not() {
        let tone = |secs: usize, high: f32| (0..SECOND / 2 * secs).flat_map(move |i| (((i as f32 * 0.1).sin() * high) as i16).to_le_bytes());
        let sound: Vec<u8> = tone(4, 9000.0).chain(tone(4, 900.0)).chain(tone(4, 3.0)).collect();
        let out = level(&sound);
        let high = |at: usize| samples(&out[at * SECOND..(at + 1) * SECOND]).fold(0.0, |m: f32, s| m.max(s.abs())) * 32768.0;
        assert_eq!(out.len(), sound.len());
        assert!((high(1) - 9000.0).abs() < 50.0 && high(6) > 8000.0 && high(10) < 5.0, "{} {} {}", high(1), high(6), high(10));
        assert!(level(&[]).is_empty() && level(&[1, 0]).len() == 2);
    }

    #[test]
    fn long_speech_ends_at_a_quiet_place_and_nothing_is_lost() {
        assert_eq!(spans("VadModelConfig(…)\n0.070 -- 8.792\n14.918 -- 22.776\nSaved to /dev/null\n"), [(0.07, 8.792), (14.918, 22.776)]);
        let tone = |steps: usize, high: f32| (0..STEP / 2 * steps).flat_map(move |i| (((i as f32 * 0.1).sin() * high) as i16).to_le_bytes());
        // Four seconds, a pause of two, and forty seconds that are quieter in one place.
        let sound: Vec<u8> = tone(40, 9000.0).chain(tone(20, 0.0)).chain(tone(100, 9000.0)).chain(tone(4, 1000.0)).chain(tone(296, 9000.0)).collect();
        let all = cut(&sound, &[(0.0, 4.0), (6.0, 46.0)]);
        let spoken = |p: &Vec<u8>| p.len().div_ceil(STEP) - p.chunks(STEP).rev().take_while(|b| b.iter().all(|x| *x == 0)).count();
        let long: Vec<usize> = all.iter().map(spoken).collect();
        assert!(long[0] == 40 && (102..=106).contains(&long[1]) && long.iter().sum::<usize>() >= 440, "{long:?}");
        // Room for two times six tokens per second.
        assert!(all.iter().zip(&long).all(|(p, l)| *l <= 140 && p.len().div_ceil(STEP) >= l * 2 && p.len() <= SECOND * 30), "{long:?}");
        assert!(cut(&sound, &[]).is_empty() && cut(&sound[..SECOND], &[(0.0, 9.0)]).len() == 1);
    }

    #[test]
    fn every_language_has_a_model() {
        let l = crate::lang::pick;
        assert_eq!(["de", "uk", "hi", "ar", "bn", "ja", "el"].map(|c| best(l(c)).dir), ["parakeet-v3", "parakeet-v3", "nemotron-3.5", "nemotron-3.5", "omnilingual", "whisper-turbo", "whisper-turbo"]);
        assert_eq!(["nb", "zh-Hans", "he", "en"].map(|c| speech(l(c))), ["no", "zh", "he", "en"]);
        assert!(EUROPE.iter().chain(&SOUTH).chain(&WEAK).all(|c| l(c).code() == *c));
    }

    /// What each provider is really sent, against a small server on this computer.
    #[test]
    fn requests() {
        let file = std::env::temp_dir().join(format!("scode-test-{}.wav", std::process::id()));
        std::fs::write(&file, wav(&[1; 640])).unwrap();
        for a in &APIS {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/x", l.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let (mut s, _) = l.accept().unwrap();
                let (mut got, mut b) = (vec![], [0; 4096]);
                loop {
                    let n = s.read(&mut b).unwrap();
                    got.extend_from_slice(&b[..n]);
                    let t = String::from_utf8_lossy(&got).to_string();
                    let long = t.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ")?.trim().parse::<usize>().ok());
                    let head = got.windows(4).position(|w| w == b"\r\n\r\n");
                    if let (Some(long), Some(head)) = (long, head) {
                        if got.len() >= head + 4 + long {
                            break;
                        }
                    }
                }
                s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 13\r\nConnection: close\r\n\r\n{\"text\":\"ok\"}").unwrap();
                String::from_utf8_lossy(&got).to_string()
            });
            assert_eq!(ask(a, &url, "some/model", crate::lang::spoken("zh-Hant"), "k-1", &file), Ok("ok".into()));
            let got = server.join().unwrap();
            assert!(got.contains("RIFF"), "{}", a.id);
            if a.id == "deepgram" {
                assert!(got.starts_with("POST /xsome%2Fmodel&language=zh ") && got.contains("Authorization: Token k-1") && got.contains("Content-Type: audio/wav"));
            } else {
                assert!(got.contains("Authorization: Bearer k-1") && got.contains("name=\"model\"\r\n\r\nsome/model") && got.contains("name=\"language\"\r\n\r\nzh") && got.contains("name=\"file\"; filename="));
            }
        }
        let _ = std::fs::remove_file(file);
    }

    /// Loads half a gigabyte: SCODE_TEST_LANG=de SCODE_TEST_WAV=speech.wav cargo test the_engine -- --ignored --nocapture
    #[test]
    #[ignore]
    fn the_engine_on_this_computer_hears() {
        let Some(wav_path) = std::env::var_os("SCODE_TEST_WAV") else { return };
        let l = crate::lang::pick(&std::env::var("SCODE_TEST_LANG").unwrap_or("en".into()));
        let model = best(l);
        if !model.is_installed() {
            fetch(model, &data().join("voice").join("new"), &AtomicBool::new(false), &|_| {}).unwrap();
        }
        let raw = std::fs::read(&wav_path).unwrap();
        let pcm = &raw[44..];
        let said = if model.streaming {
            // Also verify exact 512-sample multiple and continuous speech without pauses!
            let aligned = (pcm.len() / 2 / 512) * 512 * 2;
            let full = local_stream_buffer(&pcm[..aligned]);
            // Construct a continuous speech clip (silences stripped) to verify forced-split drops zero clauses.
            let samples_i16: Vec<i16> = pcm.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
            let mut cont = Vec::new();
            for c in samples_i16.chunks(1600) {
                let rms = (c.iter().map(|&x| (x as f32).powi(2)).sum::<f32>() / c.len().max(1) as f32).sqrt();
                if rms > 300.0 {
                    cont.extend_from_slice(c);
                }
            }
            let cont_bytes: Vec<u8> = cont.iter().flat_map(|x| x.to_le_bytes()).collect();
            let cont_out = local_stream_buffer(&cont_bytes).unwrap();
            println!("continuous ({:.1}s): {} words -> {}", cont.len() as f32 / RATE as f32, cont_out.split_whitespace().count(), cont_out);
            assert!(cont_out.split_whitespace().count() >= full.as_ref().map_or(0, |t| t.split_whitespace().count()) * 85 / 100);
            full
        } else {
            let sound = level(pcm);
            let file = std::env::temp_dir().join(format!("scode-heard-{}.wav", std::process::id()));
            std::fs::write(&file, super::wav(&sound)).unwrap();
            let r = local(model, Some(l), &file, &sound);
            let _ = std::fs::remove_file(&file);
            r
        };
        println!("{said:?}");
        assert!(matches!(said, Ok(t) if t.chars().count() > 8));
    }
}

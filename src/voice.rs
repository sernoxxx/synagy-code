//! Voice input: listening to the microphone, and turning speech into text with a local model or an API key.

use crate::config::{cache, data, key, Config};
use crate::host::{Msg, Send};
use crate::os;
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const LOCAL: &str = "local";
/// Bytes of one second: 16000 samples of 16 bits, one channel. That is what speech models want.
const SECOND: usize = 32_000;
/// OpenAI and Groq take at most 25 MB, and nobody talks that long to an agent.
pub const LONGEST: u64 = 600;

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
    Api { id: "deepgram", name: "Deepgram", logo: "", env: "DEEPGRAM_API_KEY", model: "nova-3", page: "https://console.deepgram.com", url: "https://api.deepgram.com/v1/listen?detect_language=true&smart_format=true&model=" },
];

pub fn api(id: &str) -> Option<&'static Api> {
    APIS.iter().find(|a| a.id == id)
}

/// Whether speech can be written down this way right now.
pub fn ready(id: &str) -> bool {
    if id == LOCAL { installed() } else { api(id).is_some_and(|a| key(a.id, a.env).is_some()) }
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
    /// What was said when the writing down failed, so that nobody has to say it twice.
    Failed(Arc<Vec<u8>>),
}

// ── Microphone ──

pub struct Rec {
    mic: Option<mic::Mic>,
    sound: Arc<Mutex<Vec<u8>>>,
    level: Arc<AtomicU32>,
    pub since: Instant,
}

impl Rec {
    pub fn start() -> Option<Self> {
        let (sound, level) = (Arc::new(Mutex::new(vec![])), Arc::new(AtomicU32::new(0)));
        let (s, l) = (sound.clone(), level.clone());
        let mic = mic::open(move |b: &[u8]| {
            s.lock().unwrap().extend_from_slice(b);
            l.store(loudness(b).to_bits(), Relaxed);
        })?;
        Some(Self { mic: Some(mic), sound, level, since: Instant::now() })
    }
    /// How loud it is right now, 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Relaxed))
    }
    /// The recorder stopped by itself, or it went on for too long.
    pub fn over(&self) -> bool {
        self.mic.as_ref().is_none_or(mic::Mic::over) || self.since.elapsed().as_secs() >= LONGEST
    }
    pub fn stop(mut self) -> Vec<u8> {
        self.mic.take();
        std::mem::take(&mut *self.sound.lock().unwrap())
    }
}

/// The microphone: what it hears goes to `take`, until it is dropped.
#[cfg(target_os = "linux")]
mod mic {
    use std::io::Read;
    use std::process::{Child, Stdio};
    use std::thread::JoinHandle;

    pub struct Mic {
        child: Child,
        reader: Option<JoinHandle<()>>,
    }

    /// Starts the first recorder there is. PulseAudio's works with PipeWire too.
    pub fn open(take: impl Fn(&[u8]) + Send + 'static) -> Option<Mic> {
        let ways: [(&str, &[&str]); 3] = [
            ("parec", &["--raw", "--format=s16le", "--rate=16000", "--channels=1", "--latency-msec=50"]),
            ("pw-record", &["--raw", "--format", "s16", "--rate", "16000", "--channels", "1", "--latency", "50ms", "-"]),
            ("arecord", &["-q", "-t", "raw", "-f", "S16_LE", "-r", "16000", "-c", "1"]),
        ];
        let (program, args) = ways.iter().find_map(|w| Some((crate::config::find(w.0)?, w.1)))?;
        let mut child = crate::os::command(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let mut out = child.stdout.take()?;
        let reader = std::thread::spawn(move || {
            let mut b = [0; 1600];
            while let Ok(n @ 1..) = out.read(&mut b) {
                take(&b[..n]);
            }
        });
        Some(Mic { child, reader: Some(reader) })
    }

    impl Mic {
        pub fn over(&self) -> bool {
            self.reader.as_ref().is_none_or(JoinHandle::is_finished)
        }
    }
    impl Drop for Mic {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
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
    pub fn open(take: impl Fn(&[u8]) + Send + 'static) -> Option<Mic> {
        const SIZE: u32 = std::mem::size_of::<WAVEHDR>() as u32;
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let ends = stop.clone();
        let reader = std::thread::spawn(move || unsafe {
            let event = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: 16_000, nAvgBytesPerSec: 32_000, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
            let mut h: HWAVEIN = std::mem::zeroed();
            let open = waveInOpen(&mut h, WAVE_MAPPER, &format, event as usize, 0, CALLBACK_EVENT) == 0;
            let _ = tx.send(open);
            if !open {
                CloseHandle(event);
                return;
            }
            // They are filled one after the other, and each goes back to the end of the line.
            let mut data = vec![vec![0u8; 1600]; 8];
            let mut heads: Vec<WAVEHDR> = data.iter_mut().map(|d| WAVEHDR { lpData: d.as_mut_ptr(), dwBufferLength: d.len() as u32, ..std::mem::zeroed() }).collect();
            for q in &mut heads {
                waveInPrepareHeader(h, q, SIZE);
                waveInAddBuffer(h, q, SIZE);
            }
            waveInStart(h);
            let mut i = 0;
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
                    take(&data[i][..heads[i].dwBytesRecorded as usize]);
                    heads[i].dwFlags &= !WHDR_DONE;
                    if !over {
                        waveInAddBuffer(h, &mut heads[i], SIZE);
                    }
                    i = (i + 1) % heads.len();
                }
                if over {
                    break;
                }
            }
            for q in &mut heads {
                waveInUnprepareHeader(h, q, SIZE);
            }
            waveInClose(h);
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
            for _ in 0..8 {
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

// ── Speech to text ──

/// Writes down what was said and reports it under the number `n`.
pub fn write_down(n: u64, cfg: &Config, sound: Arc<Vec<u8>>, send: Send) {
    let source = cfg.voice.clone();
    let model = api(&source).map_or(String::new(), |a| model(cfg, a));
    std::thread::spawn(move || {
        // Speech does not belong on the disk, so it goes where the system keeps things in memory.
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(cache);
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join(format!("synagy-code-{}-{n}.wav", std::process::id()));
        let r = crate::config::write_private(&file, &wav(&sound)).map_err(|e| Fail::Says(e.to_string())).and_then(|_| match api(&source) {
            Some(a) => ask(a, a.url, &model, &key(a.id, a.env).ok_or(Fail::Key)?, &file),
            None => local(&file),
        });
        let _ = std::fs::remove_file(&file);
        send(Msg::Heard(n, r));
    });
}

fn ask(a: &Api, url: &str, model: &str, key: &str, file: &Path) -> Result<String, Fail> {
    let says = |e: std::io::Error| Fail::Says(e.to_string());
    let mut c = os::command("curl");
    c.args(["-sS", "-m", "180", "-K", "-", "-w", "\n%{http_code}"]);
    let mut url = url.to_string();
    let word = if a.id == "deepgram" {
        // Its model is part of the address, so whatever has a meaning there is written in numbers.
        url += &model.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
        c.args(["-H", "Content-Type: audio/wav", "--data-binary"]).arg(format!("@{}", file.display()));
        "Token"
    } else {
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

// ── The local model ──

struct Part {
    url: &'static str,
    size: u64,
    sha: &'static str,
    /// What to take out of the archive. Empty: the file is no archive.
    take: &'static [&'static str],
}

const ENGINE: &str = if cfg!(windows) { "sherpa-onnx-vad-with-offline-asr.exe" } else { "sherpa-onnx-vad-with-offline-asr" };
const FILES: [&str; 7] = [ENGINE, if cfg!(windows) { "onnxruntime.dll" } else if cfg!(target_os = "macos") { "libonnxruntime.dylib" } else { "libonnxruntime.so" }, "encoder.int8.onnx", "encoder.int8.weights", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"];

/// The engine (sherpa-onnx, Apache 2.0), NVIDIA's Parakeet v3 (CC BY 4.0) and a detector of speech (Silero, MIT).
fn parts() -> Option<[Part; 3]> {
    let engine = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts.tar.bz2",
            size: 32_427_158,
            sha: "156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8",
            take: &["*/bin/sherpa-onnx-vad-with-offline-asr.exe", "*/bin/onnxruntime.dll"],
        },
        ("linux", "x86_64") => Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-x64-shared-no-tts.tar.bz2",
            size: 41_877_951,
            sha: "cfcec5d93bf52bd3d4653fe766a6cf6018ca2986563a4245617b9353c1eb1327",
            take: &["*/bin/sherpa-onnx-vad-with-offline-asr", "*/lib/libonnxruntime.so"],
        },
        ("linux", "aarch64") => Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-linux-aarch64-shared-cpu.tar.bz2",
            size: 43_867_763,
            sha: "e17a7c8a8871863f7d6ea5521d33b1ac9700dbf5ee131772834fbe17a1eced4e",
            take: &["*/bin/sherpa-onnx-vad-with-offline-asr", "*/lib/libonnxruntime.so"],
        },
        ("macos", "aarch64") => Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-arm64-shared-no-tts.tar.bz2",
            size: 30_081_908,
            sha: "3cc8adbcccd438e6246c830ad27dff1bae7606fe83353a0af513b4c920dda824",
            take: &["*/bin/sherpa-onnx-vad-with-offline-asr", "*/lib/libonnxruntime*.dylib"],
        },
        ("macos", "x86_64") => Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4-osx-x64-shared-no-tts.tar.bz2",
            size: 33_829_674,
            sha: "d91a4de138514c454adc7f5c684358e1a8d32b6478ea0ac53529b3ff0e72598c",
            take: &["*/bin/sherpa-onnx-vad-with-offline-asr", "*/lib/libonnxruntime*.dylib"],
        },
        _ => return None,
    };
    Some([
        engine,
        Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
            size: 488_140_948,
            sha: "45894326b0394a80b928be7f80dad937e94275acd0ebbd8de356c95f4d539f9d",
            take: &["*/encoder.int8.onnx", "*/encoder.int8.weights", "*/decoder.int8.onnx", "*/joiner.int8.onnx", "*/tokens.txt"],
        },
        Part {
            url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.int8.onnx",
            size: 212_860,
            sha: "c36d490aff5ab924ca6c7aeec4d8f6bd3d22db6fa17611b9c5b17eae58ac3a20",
            take: &[],
        },
    ])
}

fn home() -> PathBuf {
    data().join("voice").join("parakeet-v3")
}

pub fn installed() -> bool {
    home().is_dir()
}

/// Downloads the local model. Reports percents, and at the end whether it worked. Set `stop` to give up;
/// what is there already is used the next time.
pub fn install(stop: Arc<AtomicBool>, send: Send) {
    std::thread::spawn(move || {
        let r = fetch(&data().join("voice").join("new"), &stop, &|p| send(Msg::Loading(p)));
        send(Msg::Installed(if stop.load(Relaxed) { None } else { Some(r) }));
    });
}

fn fetch(new: &Path, stop: &AtomicBool, tell: &dyn Fn(u8)) -> Result<(), String> {
    let says = |e: std::io::Error| e.to_string();
    let parts = parts().ok_or("x86_64, aarch64")?;
    let ready = new.join("ready");
    std::fs::create_dir_all(&ready).map_err(says)?;
    let whole: u64 = parts.iter().map(|p| p.size).sum();
    let (mut before, mut last) = (0, u8::MAX);
    let mut files = vec![];
    for p in &parts {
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
    // Checking and unpacking take a while, so all of them at once.
    std::thread::scope(|s| {
        let jobs: Vec<_> = parts.iter().zip(&files).map(|(p, f)| s.spawn(|| unpack(p, f, &ready))).collect();
        jobs.into_iter().try_for_each(|j| j.join().unwrap_or_else(|_| Err("tar".into())))
    })?;
    if stop.load(Relaxed) {
        return Ok(());
    }
    std::fs::rename(&ready, home()).map_err(says)?;
    std::fs::remove_dir_all(new).map_err(says)
}

fn unpack(p: &Part, file: &Path, to: &Path) -> Result<(), String> {
    let says = |e: std::io::Error| e.to_string();
    if !os::sha256(file).map_err(says)?.starts_with(p.sha) {
        // Damaged, so the next try has to start over.
        let _ = std::fs::remove_file(file);
        return Err("sha256".into());
    }
    if p.take.is_empty() {
        return std::fs::copy(file, to.join("vad.onnx")).map(|_| ()).map_err(says);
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

fn local(file: &Path) -> Result<String, Fail> {
    let dir = home();
    if let Some(f) = FILES.iter().find(|f| !dir.join(f).is_file()) {
        return Err(Fail::Says(format!("{} ?", dir.join(f).display())));
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(2, 8));
    let o = os::command(dir.join(ENGINE))
        .current_dir(&dir)
        .env(if cfg!(target_os = "macos") { "DYLD_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" }, &dir)
        .args(["--silero-vad-model=vad.onnx", "--encoder=encoder.int8.onnx", "--decoder=decoder.int8.onnx", "--joiner=joiner.int8.onnx", "--tokens=tokens.txt", "--model-type=nemo_transducer"])
        .arg(format!("--num-threads={threads}"))
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Fail::Says(e.to_string()))?;
    if o.status.success() { Ok(pieces(&String::from_utf8_lossy(&o.stdout))) } else { Err(Fail::Says(short(&String::from_utf8_lossy(&o.stderr)))) }
}

/// The engine prints one line per piece of speech: `0.134 -- 2.720: Hello there.`
fn pieces(t: &str) -> String {
    let said = |l: &str| {
        let (time, text) = l.split_once(": ")?;
        let (a, b) = time.split_once(" -- ")?;
        (a.trim().parse::<f32>().is_ok() && b.trim().parse::<f32>().is_ok()).then(|| text.trim().to_string())
    };
    t.lines().filter_map(said).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_lines() {
        assert_eq!(pieces("Started\n0.134 -- 2.720: Alles hat ein Ende: die Wurst.\n3.1 -- 4.2:  \n5.0 -- 6.0: Ja.\n"), "Alles hat ein Ende: die Wurst. Ja.");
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
            assert_eq!(ask(a, &url, "some/model", "k-1", &file), Ok("ok".into()));
            let got = server.join().unwrap();
            assert!(got.contains("RIFF"), "{}", a.id);
            if a.id == "deepgram" {
                assert!(got.contains("Authorization: Token k-1") && got.contains("Content-Type: audio/wav"));
            } else {
                assert!(got.contains("Authorization: Bearer k-1") && got.contains("name=\"model\"\r\n\r\nsome/model") && got.contains("name=\"file\"; filename="));
            }
        }
        let _ = std::fs::remove_file(file);
    }

    /// Loads half a gigabyte: SCODE_TEST_WAV=speech.wav cargo test -- --ignored
    #[test]
    #[ignore]
    fn the_engine_on_this_computer_hears() {
        let Some(wav) = std::env::var_os("SCODE_TEST_WAV") else { return };
        if !installed() {
            fetch(&data().join("voice").join("new"), &AtomicBool::new(false), &|_| {}).unwrap();
        }
        assert!(matches!(local(Path::new(&wav)), Ok(t) if t.split_whitespace().count() > 3));
    }
}

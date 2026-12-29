//! Short sounds for what happens in the window. They are played by the player that the desktop has.

use crate::config::{cache, Config, Sounds};
use crate::lang::T;
use crate::term::Screen;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Stdio;
use std::sync::mpsc::{channel, Sender};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sound {
    Done,
    Asks,
    Sent,
    MicOn,
    MicOff,
    Error,
    Limit,
    Picture,
    Session,
    Window,
    Button,
    Key(u8),
}

/// What can be switched: its name in the settings file, what the window calls it, how it starts out, and how it sounds.
pub const ALL: [(&str, T, bool, Sound); 11] = [
    ("done", T::sound_done, true, Sound::Done),
    ("asks", T::sound_asks, true, Sound::Asks),
    ("sent", T::sound_sent, false, Sound::Sent),
    ("voice", T::sound_voice, true, Sound::MicOn),
    ("error", T::sound_error, true, Sound::Error),
    ("limit", T::sound_limit, true, Sound::Limit),
    ("picture", T::sound_picture, false, Sound::Picture),
    ("session", T::sound_session, false, Sound::Session),
    ("window", T::sound_window, false, Sound::Window),
    ("button", T::sound_button, false, Sound::Button),
    ("typing", T::sound_typing, false, Sound::Key(0)),
];

pub fn on(c: &Sounds, name: &str) -> bool {
    c.each.get(name).copied().unwrap_or_else(|| ALL.iter().any(|s| s.0 == name && s.2))
}

impl Sound {
    fn name(self) -> &'static str {
        match self {
            Sound::MicOff => "voice",
            Sound::Key(_) => "typing",
            s => ALL.iter().find(|a| a.3 == s).map_or("", |a| a.0),
        }
    }
    fn wave(self) -> &'static [u8] {
        macro_rules! wave {
            ($n:literal) => {
                include_bytes!(concat!("../assets/sounds/", $n, ".wav"))
            };
        }
        match self {
            Sound::Done => wave!("done"),
            Sound::Asks => wave!("asks"),
            Sound::Sent => wave!("sent"),
            Sound::MicOn => wave!("mic_on"),
            Sound::MicOff => wave!("mic_off"),
            Sound::Error => wave!("error"),
            Sound::Limit => wave!("limit"),
            Sound::Picture => wave!("picture"),
            Sound::Session => wave!("session"),
            Sound::Window => wave!("window"),
            Sound::Button => wave!("button"),
            Sound::Key(0) => wave!("key_1"),
            Sound::Key(1) => wave!("key_2"),
            Sound::Key(_) => wave!("key_3"),
        }
    }
}

/// Plays what is sent to it, as loud as that says.
pub struct Player {
    to: Sender<(Sound, f32)>,
    last: HashMap<&'static str, Instant>,
    typed: u8,
}

impl Player {
    pub fn new() -> Self {
        let (to, from) = channel::<(Sound, f32)>();
        std::thread::spawn(move || {
            // One file for each sound and volume, since not every player can change the volume.
            let mut files: HashMap<(Sound, u32), PathBuf> = HashMap::new();
            let Some(player) = player() else { return };
            for (s, volume) in from {
                let id = (s, (volume * 100.0).round() as u32);
                let p = files.entry(id).or_insert_with(|| {
                    let p = cache().join("sounds").join(format!("{s:?}-{}.wav", id.1).to_lowercase().replace(['(', ')'], ""));
                    let _ = std::fs::create_dir_all(cache().join("sounds"));
                    let _ = std::fs::write(&p, louder(s.wave(), volume));
                    p
                });
                player(p);
            }
        });
        Self { to, last: HashMap::new(), typed: 0 }
    }

    pub fn play(&mut self, c: &Config, s: Sound) {
        if c.sounds.on && on(&c.sounds, s.name()) {
            self.always(c, s);
        }
    }
    /// Also if it is switched off: to hear what it is like.
    pub fn always(&mut self, c: &Config, s: Sound) {
        let mut s = s;
        if let Sound::Key(_) = s {
            // The same click over and over sounds like a machine.
            self.typed = (self.typed + 1) % 3;
            s = Sound::Key(self.typed);
        }
        // Several sessions that end at once are one sound.
        let least = Duration::from_millis(if matches!(s, Sound::Key(_)) { 35 } else { 250 });
        if c.sounds.volume < 0.01 || self.last.get(s.name()).is_some_and(|l| l.elapsed() < least) {
            return;
        }
        self.last.insert(s.name(), Instant::now());
        let _ = self.to.send((s, c.sounds.volume));
    }
}

/// What plays a file, without waiting for its end.
#[cfg(unix)]
fn player() -> Option<impl Fn(&Path)> {
    let ways: [(&str, &[&str]); 4] = [("afplay", &[]), ("pw-play", &[]), ("paplay", &[]), ("aplay", &["-q"])];
    let (program, args) = ways.iter().find_map(|w| Some((crate::config::find(w.0)?, w.1.to_vec())))?;
    Some(move |p: &Path| {
        if let Ok(mut c) = crate::os::command(&program).args(&args).arg(p).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
            std::thread::spawn(move || c.wait());
        }
    })
}
#[cfg(windows)]
fn player() -> Option<impl Fn(&Path)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    Some(|p: &Path| {
        let p: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
        unsafe { PlaySoundW(p.as_ptr(), std::ptr::null_mut(), SND_ASYNC | SND_FILENAME | SND_NODEFAULT) };
    })
}

/// The same recording at another volume. The ear hears in ratios, so half way is a quarter.
fn louder(wave: &[u8], volume: f32) -> Vec<u8> {
    let k = volume.clamp(0.0, 1.0).powi(2);
    let mut out = wave[..44].to_vec();
    for s in wave[44..].chunks_exact(2) {
        out.extend(((i16::from_le_bytes([s[0], s[1]]) as f32 * k) as i16).to_le_bytes());
    }
    out
}

/// Whether the last lines of an agent say that something went wrong: an error of its API, or a limit that is reached.
pub fn trouble(s: &Screen, end: usize) -> Option<Sound> {
    let end = end.min(s.rows);
    // Up to the last message of the user: what went wrong before that is over.
    let lines = (0..end).rev().map(|r| s.line(r)).filter(|l| !l.trim().is_empty()).take(8).take_while(|l| !l.trim_start().starts_with(['❯', '›']));
    lines.filter_map(|l| wrong(&l)).next()
}
fn wrong(line: &str) -> Option<Sound> {
    // An agent that writes about errors has words before it.
    let t = line.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase().replace('’', "'");
    let limit = ["you've hit your", "you've reached your", "claude usage limit reached", "usage limit reached", "5-hour limit reached", "weekly limit reached", "session limit reached", "quota exceeded"];
    let error = ["api error", "error: api", "stream error", "stream disconnected", "unexpected status", "overloaded_error", "rate limit exceeded", "rate_limit_error"];
    let has = |l: &[&str]| l.iter().any(|p| t.starts_with(p));
    if has(&limit) && t.contains("limit") || t.starts_with("quota exceeded") { Some(Sound::Limit) } else if has(&error) { Some(Sound::Error) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_needed_ones_are_on() {
        let mut c = Sounds::default();
        assert_eq!(ALL.iter().filter(|s| on(&c, s.0)).count(), 5);
        c.each.insert("typing".into(), true);
        c.each.insert("done".into(), false);
        assert!(on(&c, "typing") && !on(&c, "done") && !on(&c, "button"));
        assert!(ALL.iter().all(|s| s.3.name() == s.0) && Sound::MicOff.name() == "voice");
    }

    #[test]
    fn every_file_is_a_plain_wave() {
        for s in ALL.iter().map(|a| a.3).chain([Sound::MicOff, Sound::Key(1), Sound::Key(2)]) {
            let w = s.wave();
            assert_eq!((&w[..4], &w[36..40], w[22], w[34]), (&b"RIFF"[..], &b"data"[..], 1, 16), "{s:?}");
            let peak = |b: &[u8]| b[44..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs()).max().unwrap();
            let half = louder(w, 0.5);
            assert!(half.len() == w.len() && (peak(&half) as i32 - peak(w) as i32 / 4).abs() < 3);
        }
    }

    #[test]
    fn tells_errors_and_limits_from_talk() {
        assert_eq!(wrong("  ⎿  API Error: 529 Overloaded"), Some(Sound::Error));
        assert_eq!(wrong("■ stream disconnected before completion"), Some(Sound::Error));
        assert_eq!(wrong("● You've hit your limit · resets 3pm"), Some(Sound::Limit));
        assert_eq!(wrong("5-hour limit reached ∙ resets 2pm"), Some(Sound::Limit));
        assert_eq!(wrong("● I fixed the API error in the parser"), None);
        assert_eq!(wrong("● You've hit your stride"), None);
    }
}

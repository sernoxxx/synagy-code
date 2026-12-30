//! TinyASR, the model on this computer that writes along while somebody speaks: its languages, how it gets here, and
//! the thread that listens. What it is made of stands in `vendor/tinyasr`.

use crate::config::data;
use crate::host::{Msg, Send};
use crate::lang::{self, Lang};
use crate::os;
use crate::voice::{samples, speech, Cmd, Fail, Leveler, IDLE_UNLOAD, RATE};
use std::cell::OnceCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use tinyasr::{lid, Event, Models, Session, Word};

/// Always the same version of the files, whatever is published there later.
const FROM: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/";

/// A file of the model, how large it is while it is packed, and the checksum of that.
#[derive(PartialEq, Debug)]
struct File {
    name: &'static str,
    size: u64,
    sha: &'static str,
}
/// Finds out where somebody speaks: Silero VAD (MIT).
static VAD: File = File { name: "silero_vad.onnx", size: 1_936_861, sha: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13" };
/// Finds out which language it is.
static LID: File = File { name: "tinylid.bin", size: 3_877_996, sha: "40237963d6012b31ac8a62a3efe887f0a1a1a07ed6dd99bf0b3e48b739029876" };

/// Languages that come in one file.
struct Pack {
    file: File,
    speaks: &'static [&'static str],
}
const fn pack(name: &'static str, size: u64, sha: &'static str, speaks: &'static [&'static str]) -> Pack {
    Pack { file: File { name, size, sha }, speaks }
}
static PACKS: [Pack; 20] = [
    pack("en-es-it-pt.tzf", 32_201_841, "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20", &["en", "es", "it", "pt"]),
    pack("fr-de.tzf", 32_274_593, "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226", &["fr", "de"]),
    pack("nl-sv-no-da-is-af.tzf", 38_278_216, "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234", &["nl", "sv", "nb", "da"]),
    pack("pl-cs-sk.tzf", 31_813_763, "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd", &["pl", "cs"]),
    pack("hu-fi-et.tzf", 37_774_766, "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353", &["hu", "fi"]),
    pack("ro-sq.tzf", 36_809_390, "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91", &["ro"]),
    pack("el.tzf", 35_845_004, "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361", &["el"]),
    pack("en-ru-uk.tzf", 33_400_935, "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53", &["uk", "ru"]),
    pack("tr-az.tzf", 31_313_496, "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78", &["tr"]),
    pack("ar.tzf", 31_288_180, "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3", &["ar"]),
    pack("fa.tzf", 35_815_690, "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f", &["fa"]),
    pack("he.tzf", 37_799_563, "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365", &["he"]),
    pack("hi-mr-ur.tzf", 31_845_582, "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed", &["hi"]),
    pack("bn.tzf", 35_834_382, "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791", &["bn"]),
    pack("th-lo.tzf", 36_804_870, "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8", &["th"]),
    pack("vi.tzf", 36_794_068, "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe", &["vi"]),
    pack("id-ms.tzf", 31_307_736, "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac", &["id"]),
    pack("ja.tzf", 38_764_152, "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7", &["ja"]),
    pack("ko.tzf", 37_771_646, "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0", &["ko"]),
    pack("zh.tzf", 37_248_428, "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59", &["zh-Hans", "zh-Hant"]),
];

/// Where its files are.
fn home() -> PathBuf {
    data().join("voice").join("tiny")
}
fn here(f: &File) -> bool {
    home().join(f.name).is_file()
}
fn at(l: Lang) -> usize {
    PACKS.iter().position(|p| p.speaks.contains(&l.code())).unwrap_or(0)
}

/// What it needs for a language. Without a chosen one it knows that of the window, those of the computer, and English,
/// and finds out by itself which of them somebody speaks.
fn needs(spoken: Option<Lang>, window: Lang, computer: &[Lang]) -> Vec<&'static File> {
    let mut v = vec![&VAD];
    let all = match spoken {
        Some(l) => vec![l],
        None => {
            v.push(&LID);
            [&[window], computer, &[Lang::En]].concat()
        }
    };
    for l in all {
        let f = &PACKS[at(l)].file;
        if !v.contains(&f) {
            v.push(f);
        }
    }
    v
}
fn missing(spoken: Option<Lang>, window: Lang) -> Vec<&'static File> {
    needs(spoken, window, lang::of_computer()).into_iter().filter(|f| !here(f)).collect()
}

/// Whether it can listen in this language right now.
pub fn ready(spoken: Option<Lang>, window: Lang) -> bool {
    missing(spoken, window).is_empty()
}
/// Whether somebody uses it already, in whatever language.
pub fn known() -> bool {
    PACKS.iter().any(|p| here(&p.file))
}
/// What has to be loaded for it, in megabytes.
pub fn size(spoken: Option<Lang>, window: Lang) -> u64 {
    megabytes(&missing(spoken, window))
}
fn megabytes(l: &[&File]) -> u64 {
    l.iter().map(|f| f.size).sum::<u64>().div_ceil(1_000_000)
}

/// Loads what is missing. Reports percents, and at the end whether it worked. Set `stop` to give up; what is there
/// already is used the next time.
pub fn install(spoken: Option<Lang>, window: Lang, stop: Arc<AtomicBool>, send: Send) {
    std::thread::spawn(move || {
        let r = fetch(&missing(spoken, window), &stop, &|p| send(Msg::Loading(p)));
        send(Msg::Installed(if stop.load(Relaxed) { None } else { Some(r) }));
    });
}

fn fetch(files: &[&File], stop: &AtomicBool, tell: &dyn Fn(u8)) -> Result<(), String> {
    // Never the same file twice at the same time.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let says = |e: std::io::Error| e.to_string();
    let files: Vec<&&File> = files.iter().filter(|f| !here(f)).collect();
    std::fs::create_dir_all(home()).map_err(says)?;
    let whole = files.iter().map(|f| f.size).sum::<u64>().max(1);
    let (mut before, mut last) = (0, u8::MAX);
    for f in files {
        let packed = home().join(format!("{}.gz", f.name));
        let mut tell = |have: u64| {
            let now = ((before + have) * 98 / whole).min(98) as u8;
            if now != last {
                last = now;
                tell(now);
            }
        };
        if !os::download(&format!("{FROM}{}.gz", f.name), f.size, &packed, stop, &mut tell)? {
            return Ok(());
        }
        before += f.size;
        if os::sha256(&packed).map_err(says)? != f.sha {
            // Damaged, so the next try has to start over.
            let _ = std::fs::remove_file(&packed);
            return Err("sha256".into());
        }
        // It only gets its name once it is whole.
        let half = home().join(format!("{}.new", f.name));
        let mut to = std::fs::File::create(&half).map_err(says)?;
        std::io::copy(&mut flate2::read::GzDecoder::new(std::fs::File::open(&packed).map_err(says)?), &mut to).map_err(says)?;
        drop(to);
        std::fs::rename(&half, home().join(f.name)).map_err(says)?;
        let _ = std::fs::remove_file(&packed);
    }
    Ok(())
}

// ── Listening ──

/// Words that people say to agents all day and that no language has by itself. It listens more closely for them.
const TERMS: [&str; 24] = [
    "Synagy", "Claude", "Claude Code", "Codex", "Gemini", "Cursor", "GitHub", "Commit", "Pull Request", "Merge", "Branch", "Terminal", "Prompt", "Agent", "Frontend", "Backend", "Server", "JSON", "API", "Token", "Skill", "Repo", "Deploy", "Bug",
];
/// So much speech is needed before a language counts, in seconds, and so sure it has to be.
const HEARD: f32 = 0.8;
const SURE: f32 = 0.6;
/// The same for one that has to be loaded first.
const HEARD_NEW: f32 = 2.0;
const SURE_NEW: f32 = 0.85;
/// After so much speech the language stays as it is.
const SETTLED: f32 = 6.0;

/// Set when somebody does not want to wait for a language that is being loaded.
static GIVE_UP: AtomicBool = AtomicBool::new(false);

pub fn cancel(id: u64) {
    GIVE_UP.store(true, Relaxed);
    let _ = worker().send(Cmd::Cancel { id });
}

/// What is in memory while somebody speaks, and for a while after that.
struct Ear {
    packs: [OnceCell<Models>; PACKS.len()],
    lid: OnceCell<Option<lid::Model>>,
    threads: usize,
}

impl Ear {
    fn new() -> Self {
        // Two or three threads are enough, and leave the computer to the others.
        let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 4).clamp(2, 3));
        Self { packs: [const { OnceCell::new() }; PACKS.len()], lid: OnceCell::new(), threads }
    }
    fn pack(&self, l: Lang) -> Result<&Models, String> {
        let k = at(l);
        if self.packs[k].get().is_none() {
            let mut m = Models::load_file(home().join(PACKS[k].file.name), home().join(VAD.name))?;
            m.set_threads(self.threads);
            let _ = self.packs[k].set(m);
        }
        self.packs[k].get().ok_or_else(|| "model ?".into())
    }
    fn lid(&self) -> Option<&lid::Model> {
        self.lid
            .get_or_init(|| {
                let mut m = lid::Model::from_file(home().join(LID.name)).ok()?;
                m.set_vad(&std::fs::read(home().join(VAD.name)).ok()?).ok()?;
                m.set_threads(self.threads);
                Some(m)
            })
            .as_ref()
    }
}

/// The likeliest of these languages, and how sure that is.
fn likeliest(m: &lid::Model, heard: &[f32], among: &[Lang]) -> Option<(Lang, f32)> {
    let codes: Vec<&str> = among.iter().map(|l| speech(*l)).collect();
    let p = m.restrict(heard, &codes);
    let of = |l: &Lang| m.languages().iter().position(|c| c == speech(*l)).map_or(0.0, |k| p[k]);
    among.iter().map(|l| (*l, of(l))).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Which way to go on after a look at the language: with another one, or with one that has to be loaded first.
#[derive(Debug, PartialEq)]
enum Turn {
    To(Lang),
    Learn(Lang),
}
/// `any` is the likeliest of all languages, `own` that of those that are here.
fn turn(now: Lang, secs: f32, any: Option<(Lang, f32)>, own: Option<(Lang, f32)>, here: &[Lang]) -> Option<Turn> {
    if let Some((l, _)) = any.filter(|(l, p)| *p >= SURE_NEW && secs >= HEARD_NEW && !here.contains(l)) {
        return Some(Turn::Learn(l));
    }
    own.filter(|(l, p)| *p >= SURE && *l != now).map(|(l, _)| Turn::To(l))
}

/// Somebody who speaks.
struct Talk<'e> {
    id: u64,
    send: Send,
    ear: &'e Ear,
    session: Result<Session<'e>, String>,
    lang: Lang,
    window: Lang,
    leveler: Leveler,
    /// What is written down for good, and what may still change.
    done: String,
    open: Vec<Word>,
    shown: String,
    /// Everything that was said, for as long as it may be another language than it seemed. None: that is settled.
    all: Option<Vec<f32>>,
    /// How long `all` has to be for the next look at it.
    look: usize,
    /// A language that is being loaded.
    learns: Option<(Lang, JoinHandle<Result<(), String>>)>,
}

impl<'e> Talk<'e> {
    fn new(id: u64, send: Send, ear: &'e Ear, spoken: Option<Lang>, window: Lang, last: Option<Lang>) -> Self {
        // Most people speak the same language as a moment ago.
        let lang = spoken.or(last.filter(|l| here(&PACKS[at(*l)].file))).unwrap_or(window);
        let all = spoken.is_none().then(Vec::new);
        let mut t = Self { id, send, ear, session: Err(String::new()), lang, window, leveler: Leveler::new(), done: String::new(), open: vec![], shown: String::new(), all, look: RATE, learns: None };
        t.begin(lang);
        t
    }
    fn begin(&mut self, l: Lang) {
        self.lang = l;
        self.session = self.ear.pack(l).and_then(|m| {
            // Chinese has two ways of writing, and the others are called as they are in speech.
            let mut s = Session::new(m, if l.code().starts_with("zh") { l.code() } else { speech(l) }, Default::default())?;
            s.set_context_phrases(&TERMS, 0.0);
            Ok(s)
        });
    }
    /// The same from the beginning, in another language.
    fn change(&mut self, l: Lang) {
        self.begin(l);
        self.done.clear();
        self.open.clear();
        if let (Ok(s), Some(all)) = (&mut self.session, &self.all) {
            let news = s.push(all);
            self.write(news);
        }
    }

    fn hear(&mut self, pcm: &[u8]) {
        let mut x: Vec<f32> = samples(pcm).collect();
        x.chunks_mut(RATE / 50).for_each(|c| {
            self.leveler.process(c);
        });
        if let Some(all) = &mut self.all {
            all.extend_from_slice(&x);
        }
        if let Ok(s) = &mut self.session {
            let news = s.push(&x);
            self.write(news);
        }
        if self.learns.as_ref().is_some_and(|l| l.1.is_finished()) {
            // It came while somebody was still speaking, so the rest is live again.
            let _ = self.learned();
        } else if self.learns.is_none() && self.all.as_ref().is_some_and(|a| a.len() >= self.look) {
            self.which(false);
        }
        self.show();
    }

    fn write(&mut self, news: Vec<Event>) {
        for e in news {
            match e {
                Event::Commit(w) => {
                    add(&mut self.done, &w);
                    self.open.clear();
                }
                Event::Partial { open, tail } => self.open = open.into_iter().chain(tail).collect(),
                _ => {}
            }
        }
    }
    fn show(&mut self) {
        let mut t = self.done.clone();
        add(&mut t, &self.open);
        // It is written with the wrong ears until the right ones are here.
        let t = if self.learns.is_some() { String::new() } else { t.trim_end_matches("...").to_string() };
        if t != self.shown {
            self.shown.clone_from(&t);
            (self.send)(Msg::HeardPart(self.id, t));
        }
    }

    /// Finds out which language it is.
    fn which(&mut self, end: bool) {
        let (Some(all), Some(m)) = (&self.all, self.ear.lid()) else { return };
        let said = m.speech(all).unwrap_or_default();
        let secs = said.len() as f32 / RATE as f32;
        self.look = all.len() + if secs < HEARD { RATE / 2 } else { RATE * 2 };
        if said.is_empty() || secs < HEARD && !end {
            return;
        }
        let heard = m.predict_parallel(&said[..said.len().min(RATE * 10)], lid::Mode::Fast);
        // Both ways to write Chinese sound the same.
        let chinese = if self.window.code() == "zh-Hant" { "zh-Hans" } else { "zh-Hant" };
        let any: Vec<Lang> = Lang::all().filter(|l| l.code() != chinese).collect();
        let own: Vec<Lang> = any.iter().copied().filter(|l| here(&PACKS[at(*l)].file)).collect();
        match turn(self.lang, secs, likeliest(m, &heard, &any), likeliest(m, &heard, &own), &own) {
            Some(Turn::To(l)) => self.change(l),
            Some(Turn::Learn(l)) => {
                let f = &PACKS[at(l)].file;
                (self.send)(Msg::Learns(self.id, l, megabytes(&[f])));
                self.learns = Some((l, std::thread::spawn(move || fetch(&[f], &GIVE_UP, &|_| {}))));
            }
            None => {}
        }
        if self.learns.is_none() && secs >= SETTLED {
            self.all = None;
        }
    }
    /// The language is here, or it could not be loaded.
    fn learned(&mut self) -> Result<(), String> {
        let Some((l, job)) = self.learns.take() else { return Ok(()) };
        let r = job.join().unwrap_or_else(|_| Err("model ?".into()));
        if r.is_ok() && here(&PACKS[at(l)].file) {
            self.change(l);
        }
        self.all = None;
        r
    }

    fn finish(mut self) -> (Lang, Result<String, Fail>) {
        if self.learns.is_none() && self.all.is_some() {
            self.which(true);
        }
        if let Err(e) = self.learned() {
            return (self.lang, Err(Fail::Says(e)));
        }
        let news = match &mut self.session {
            Ok(s) => s.finish(),
            Err(e) => return (self.lang, Err(Fail::Says(std::mem::take(e)))),
        };
        self.write(news);
        add(&mut self.done, &self.open);
        // It puts three dots behind half a sentence. Whoever stops there goes on typing.
        (self.lang, Ok(self.done.trim_end_matches("...").trim().to_string()))
    }
}

/// Words one after the other, with a space where the language has one.
fn add(to: &mut String, words: &[Word]) {
    for w in words {
        // Now and then a mark comes once more, as a word of its own.
        if !w.text.contains(char::is_alphanumeric) && w.text.chars().all(|c| ".,!?…。、！？»”".contains(c)) {
            if !to.ends_with(|c| ".,!?…。、！？»”".contains(c)) {
                to.push_str(&w.text);
            }
            continue;
        }
        if !w.join && !to.is_empty() && !to.ends_with(['。', '！', '？', '、', '，']) {
            to.push(' ');
        }
        for c in w.text.chars() {
            // The same goes for quotes, and for a full stop in a language that has another one, or none like Thai.
            let twice = matches!(c, '«' | '»' | '„' | '“' | '”') && to.ends_with(c);
            let foreign = c == '.' && to.ends_with(|p| matches!(p, '。' | '！' | '？' | '\u{0e01}'..='\u{0e4e}'));
            if !twice && !foreign {
                to.push(c);
            }
        }
    }
}

/// The thread that listens. It keeps the model for a few minutes, and lets go of it after that.
pub fn worker() -> &'static mpsc::Sender<Cmd> {
    static TX: OnceLock<mpsc::Sender<Cmd>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Cmd>();
        let _ = std::thread::Builder::new().name("synagy-tiny".into()).spawn(move || {
            // It needs a third of one core. If it had to wait for whatever the agents are building, the words would come late.
            let (mut ear, mut last, mut next) = (None, None, None);
            loop {
                let cmd = match next.take().map_or_else(|| rx.recv_timeout(IDLE_UNLOAD), Ok) {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) => {
                        ear = None;
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                // Everything else belongs to a recording that is over.
                if let Cmd::Start { id, send, spoken, window } = cmd {
                    GIVE_UP.store(false, Relaxed);
                    let talk = Talk::new(id, send, ear.get_or_insert_with(Ear::new), spoken, window, last);
                    next = listen(talk, &rx, &mut last);
                }
            }
        });
        tx
    })
}
/// Until it is over. Returns what came for the next one already.
fn listen(mut t: Talk, rx: &Receiver<Cmd>, last: &mut Option<Lang>) -> Option<Cmd> {
    loop {
        match rx.recv().ok()? {
            Cmd::Audio { id, pcm } if id == t.id => t.hear(&pcm),
            Cmd::Finish { id, send } if id == t.id => {
                let (l, r) = t.finish();
                *last = Some(l);
                send(Msg::Heard(id, r));
                return None;
            }
            Cmd::Cancel { id } if id == t.id => return None,
            c @ Cmd::Start { .. } => return Some(c),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::pick;

    #[test]
    fn every_language_is_in_one_pack() {
        for l in Lang::all() {
            assert_eq!(PACKS.iter().filter(|p| p.speaks.contains(&l.code())).count(), 1, "{}", l.code());
        }
        let files: Vec<&File> = PACKS.iter().map(|p| &p.file).chain([&VAD, &LID]).collect();
        assert!(files.iter().all(|f| f.sha.len() == 64 && f.size < 40_000_000 && files.iter().filter(|g| g.sha == f.sha || g.name == f.name).count() == 1));
        assert!(PACKS.iter().flat_map(|p| p.speaks).all(|c| pick(c).code() == *c));
    }

    #[test]
    fn only_what_is_spoken_is_loaded() {
        let names = |spoken: Option<&str>, window: &str, computer: &[&str]| needs(spoken.map(pick), pick(window), &computer.iter().map(|c| pick(c)).collect::<Vec<_>>()).iter().map(|f| f.name).collect::<Vec<_>>();
        assert_eq!(names(Some("de"), "en", &["en"]), ["silero_vad.onnx", "fr-de.tzf"]);
        assert_eq!(names(None, "de", &["de"]), ["silero_vad.onnx", "tinylid.bin", "fr-de.tzf", "en-es-it-pt.tzf"]);
        assert_eq!(names(None, "en", &["en"]), ["silero_vad.onnx", "tinylid.bin", "en-es-it-pt.tzf"]);
        assert_eq!(names(None, "en", &["en", "ja"]), ["silero_vad.onnx", "tinylid.bin", "en-es-it-pt.tzf", "ja.tzf"]);
        assert_eq!(megabytes(&needs(None, pick("de"), &[])), 71);
    }

    #[test]
    fn a_language_has_to_be_sure() {
        let [de, en, ja] = ["de", "en", "ja"].map(pick);
        let here = [de, en];
        // A short sound says little, and what is spoken already stays.
        assert_eq!(turn(de, 1.0, Some((en, 0.5)), Some((en, 0.5)), &here), None);
        assert_eq!(turn(de, 1.0, Some((de, 0.9)), Some((de, 0.9)), &here), None);
        assert_eq!(turn(de, 1.0, Some((en, 0.7)), Some((en, 0.8)), &here), Some(Turn::To(en)));
        // One that is not here has to be surer, and longer.
        assert_eq!(turn(de, 1.0, Some((ja, 0.95)), Some((de, 0.7)), &here), None);
        assert_eq!(turn(de, 3.0, Some((ja, 0.95)), Some((en, 0.7)), &here), Some(Turn::Learn(ja)));
    }

    #[test]
    fn words_become_a_text() {
        let text = |l: &[(&str, bool)]| {
            let mut t = String::new();
            add(&mut t, &l.iter().map(|(t, join)| Word { text: t.to_string(), start: 0.0, end: 0.0, join: *join }).collect::<Vec<_>>());
            t
        };
        assert_eq!(text(&[("Bau", false), ("das", false), ("ein.", false)]), "Bau das ein.");
        assert_eq!(text(&[("今日", true), ("は。", true), (".", false), ("明日", false)]), "今日は。明日");
        assert_eq!(text(&[("あります。.", false), ("はい。", false)]), "あります。はい。");
        assert_eq!(text(&[("โลก.", false), ("7000", false)]), "โลก 7000");
        assert_eq!(text(&[("Er", false), ("sagt:", false), ("««Ach»»,", false), ("ja", false), ("–", false), ("nein", false), (".", false)]), "Er sagt: «Ach», ja – nein.");
    }

    /// Loads what is missing: SCODE_TEST_LANG=de SCODE_TEST_WAV=speech.wav cargo test the_model -- --ignored --nocapture
    /// Without SCODE_TEST_LANG it has to find out the language, and SCODE_TEST_WINDOW is that of the window.
    #[test]
    #[ignore]
    fn the_model_on_this_computer_hears() {
        let Some(wav) = std::env::var_os("SCODE_TEST_WAV") else { return };
        let spoken = std::env::var("SCODE_TEST_LANG").ok().map(|l| pick(&l));
        let window = std::env::var("SCODE_TEST_WINDOW").map_or(Lang::En, |l| pick(&l));
        fetch(&missing(spoken, window), &AtomicBool::new(false), &|_| {}).unwrap();
        let sound = std::fs::read(&wav).unwrap();
        let (tx, rx) = mpsc::channel();
        let from = std::time::Instant::now();
        let send: Send = Arc::new(move |m| match m {
            Msg::HeardPart(_, t) => println!("{:5.2} {t}", from.elapsed().as_secs_f32()),
            Msg::Learns(_, l, mb) => println!("{:5.2} learns {} {mb} MB", from.elapsed().as_secs_f32(), l.code()),
            Msg::Heard(_, r) => drop(tx.send(r)),
            _ => {}
        });
        let w = worker();
        let _ = w.send(Cmd::Start { id: 1, send: send.clone(), spoken, window });
        // As it comes from a microphone.
        let live = std::env::var_os("SCODE_TEST_LIVE").is_some();
        for c in sound[44..].chunks(1600) {
            if live {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let _ = w.send(Cmd::Audio { id: 1, pcm: c.to_vec() });
        }
        let _ = w.send(Cmd::Finish { id: 1, send });
        let said = rx.recv().unwrap();
        println!("{:5.2} {said:?}", from.elapsed().as_secs_f32());
        assert!(matches!(said, Ok(t) if t.chars().count() > 8));
    }
}

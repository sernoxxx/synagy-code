//! Programs that need a word from the user: `scode ask` and `scode secret`. They run in a session, and the window shows
//! the question in that session. The window listens on a socket of its own for them. Only a click or a key in the window
//! answers, nothing that comes over a socket.

use crate::forms::{Choice, Question, Space};
use crate::host::{Msg, Send};
use crate::os::{self, Both, Listener, Stream};
use crate::safe::Want;
use crate::{secret, server};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

const ASK: &str = "scode ask: a program asks the user, in the session that it runs in

Usage: scode ask [OPTIONS] <QUESTION>

  --about <TEXT>   What it is about, such as the reason. Can be there more than once
  --yes <TEXT>     The word for yes, and --no <TEXT> the one for no
  --pick <TEXT>    An answer to choose from, one for each. The chosen one is printed
  --text           The user writes the answer, and it is printed

Ends with 0 for yes or an answer, 1 for no, and 3 if nobody can answer: no window shows this session, or the user
does not want programs to ask. Then go on as if there was no Synagy Code.";

const SECRET: &str = "scode secret: the user gives a program a key or a password, without writing it into the chat

Usage: scode secret <KEY> [OPTIONS]        Ask for it, and write it into the file
       scode secret list [--env <FILE>]    The names in the file, without the values

  --env <FILE>     The file, .env if nothing is said
  --about <TEXT>   What it is for
  --replace        Ask also if the file has a value for it already

Ends with 0 when the file has it, 1 if the user does not want to, and 3 if no window shows this session.";

/// What a program asks for, as it comes over the socket.
#[derive(Serialize, Deserialize, Default)]
struct Wire {
    session: String,
    ask: String,
    about: Vec<String>,
    /// The words for yes and no. An empty one is that of the window.
    words: Option<(String, String)>,
    pick: Vec<String>,
    /// The key, and the file for it.
    secret: Option<(String, PathBuf)>,
}

/// One that waits in its session.
pub struct Request {
    pub n: u64,
    pub session: String,
    pub q: Question,
    pub secret: Option<(String, PathBuf)>,
    /// What the vault wants, if it is the one that asks.
    pub want: Option<Want>,
    /// What was typed for a secret so far.
    pub typed: String,
    /// Since when it is the one that is shown.
    pub seen: Option<Instant>,
    /// Whether the keys go into it by now.
    pub on: bool,
    /// Whether the answers are yes and no.
    plain: bool,
    line: Box<dyn Write + std::marker::Send>,
}

impl Request {
    /// Whether a click or an answer was for this one, and not for what stood there a moment ago.
    pub fn meant(&self) -> bool {
        self.seen.is_some_and(|t| t.elapsed() > Duration::from_millis(600))
    }
    /// Whether keys go into the box for a secret. Whoever is in the middle of a sentence when it comes up goes on with
    /// that sentence, until there is a short break.
    pub fn takes_keys(&self, last: Instant) -> bool {
        self.q.space == Some(Space::Secret) && (self.on || self.meant() && last.elapsed() > Duration::from_millis(800))
    }
    pub fn of_vault(n: u64, session: String, q: Question, want: Want, line: Box<dyn Write + std::marker::Send>) -> Self {
        Self { n, session, q, secret: None, want: Some(want), typed: String::new(), seen: None, on: false, plain: false, line }
    }
    /// The user does not want to, or nobody can answer.
    pub fn no(self) {
        self.end(json!({"no": true}));
    }
    pub fn nobody(self, why: &str) {
        self.end(json!({"nobody": why}));
    }
    fn end(self, mut v: Value) {
        if self.want.is_some() {
            v = json!({"do": "answer", "n": self.n << 1 >> 1, "nobody": !v["nobody"].is_null()});
        }
        self.reply(v);
    }
    pub fn reply(mut self, v: Value) {
        let _ = writeln!(self.line, "{v}");
    }
    pub fn picked(self, n: u8) {
        let c = self.q.list.iter().find(|c| c.n == n).map(|c| c.text.clone()).unwrap_or_default();
        let v = if self.plain { json!({"yes": n == 1}) } else { json!({"answer": c}) };
        self.reply(v);
    }
}

/// Where the window with these sessions listens.
fn place(session: Option<&str>) -> PathBuf {
    server::socket(session).with_extension("window")
}

/// Takes the questions of programs from now on. A window that opens later takes them over.
pub fn listen(session: Option<String>, send: Send) {
    std::thread::spawn(move || {
        let at = place(session.as_deref());
        let Some(dir) = at.parent() else { return };
        // The server makes this folder too, but it may only just begin.
        if std::fs::create_dir_all(dir).and_then(|_| os::only_mine(dir)).is_err() {
            return;
        }
        let _ = std::fs::remove_file(&at);
        let Ok(l) = Listener::bind(&at) else { return };
        for c in l.incoming().flatten() {
            let send = send.clone();
            std::thread::spawn(move || take(c, send));
        }
    });
}

fn take(line: Stream, send: Send) {
    static COUNT: AtomicU64 = AtomicU64::new(1);
    let line = Both::new(line);
    let mut read = BufReader::new(line.clone().take(200_000));
    let mut t = String::new();
    if read.read_line(&mut t).is_err() {
        return;
    }
    let Ok(w) = serde_json::from_str::<Wire>(&t) else { return };
    let n = COUNT.fetch_add(1, Relaxed);
    let plain = w.pick.is_empty() && w.words.is_some();
    let words = if let Some((y, n)) = w.words.filter(|_| plain) { vec![y, n] } else { w.pick.into_iter().filter(|p| !p.trim().is_empty()).collect() };
    let clean = |t: &str| t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string();
    let list = words.iter().take(9).enumerate().map(|(i, t)| Choice { n: i as u8 + 1, text: clean(t), ..Default::default() }).collect::<Vec<_>>();
    let space = if w.secret.is_some() { Some(Space::Secret) } else if list.is_empty() { Some(Space::Words) } else { None };
    let mut about: Vec<String> = w.about.iter().flat_map(|a| a.lines()).map(clean).filter(|a| !a.is_empty()).collect();
    if let Some((_, file)) = &w.secret {
        // Whoever types it shall see where it goes, also behind a link.
        let file = file.canonicalize().unwrap_or(file.clone());
        let short = file.strip_prefix(os::home()).map(|f| PathBuf::from("~").join(f));
        about.insert(0, clean(&short.unwrap_or(file.clone()).to_string_lossy()));
    }
    let q = Question::new(clean(&w.ask), about, list, space);
    send(Msg::Request(Box::new(Request { n, session: w.session, q, secret: w.secret, want: None, typed: String::new(), seen: None, on: false, plain, line: Box::new(line) })));
    // Nothing more comes, only the end: the program was stopped, or it has its answer.
    let _ = read.read_line(&mut t);
    send(Msg::RequestGone(n));
}

// ── The commands ──

enum End {
    Said(Value),
    Nobody(&'static str),
}

fn send(mut w: Wire) -> End {
    let Some(me) = std::env::var("SYNAGY_CODE_SESSION").ok().filter(|m| !m.is_empty()) else { return End::Nobody("This does not run in a session of Synagy Code") };
    w.session = me;
    let Ok(t) = serde_json::to_string(&w) else { return End::Nobody("This cannot be asked") };
    let files = server::socket(None).parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path());
    for at in files.filter(|p| p.extension().is_some_and(|e| e == "window")) {
        let Ok(mut s) = Stream::connect(&at) else { continue };
        let mut line = String::new();
        if writeln!(s, "{t}").is_err() || BufReader::new(s).read_line(&mut line).is_err() {
            continue;
        }
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        match v["nobody"].as_str() {
            Some("off") => return End::Nobody("The user does not want programs to ask here"),
            // The window of other sessions.
            Some(_) => continue,
            None if v.is_null() => return End::Nobody("The window was closed"),
            None => return End::Said(v),
        }
    }
    End::Nobody("No window shows this session")
}

/// Whoever reads this may have stopped early, as `head` does.
fn print(t: &str) {
    let _ = writeln!(std::io::stdout(), "{t}");
}
fn nobody(why: &str) -> i32 {
    eprintln!("scode: {why}");
    3
}
fn usage(t: &str) -> i32 {
    eprintln!("{t}");
    2
}

/// `scode ask`. Returns what the program ends with.
pub fn ask(args: &[String]) -> i32 {
    let (mut w, mut yes, mut no, mut text, mut words) = (Wire::default(), String::new(), String::new(), false, vec![]);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print(ASK);
                return 0;
            }
            "--text" => text = true,
            o @ ("--about" | "--pick" | "--yes" | "--no") => {
                let Some(t) = it.next().cloned() else { return usage(ASK) };
                match o {
                    "--about" => w.about.push(t),
                    "--pick" => w.pick.push(t),
                    "--yes" => yes = t,
                    _ => no = t,
                }
            }
            t if t.starts_with("--") => return usage(ASK),
            t => words.push(t),
        }
    }
    w.ask = words.join(" ");
    if w.ask.trim().is_empty() || text && !w.pick.is_empty() {
        return usage(ASK);
    }
    if !text && w.pick.is_empty() {
        w.words = Some((yes, no));
    }
    let v = match send(w) {
        End::Nobody(why) => return nobody(why),
        End::Said(v) => v,
    };
    if let Some(y) = v["yes"].as_bool() {
        print(if y { "yes" } else { "no" });
        return !y as i32;
    }
    match v["answer"].as_str() {
        Some(t) => {
            print(t);
            0
        }
        None => {
            eprintln!("scode: The user does not want to answer");
            1
        }
    }
}

/// `scode secret`. Returns what the program ends with.
pub fn secret(args: &[String]) -> i32 {
    let (mut w, mut file, mut again, mut words) = (Wire::default(), PathBuf::from(".env"), false, vec![]);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print(SECRET);
                return 0;
            }
            "--replace" => again = true,
            o @ ("--env" | "--about") => {
                let Some(t) = it.next() else { return usage(SECRET) };
                if o == "--env" { file = t.into() } else { w.about.push(t.clone()) }
            }
            t if t.starts_with("--") => return usage(SECRET),
            t => words.push(t),
        }
    }
    let file = std::path::absolute(&file).unwrap_or(file);
    let [key] = words[..] else { return usage(SECRET) };
    if key == "list" {
        let l: Vec<String> = secret::names(&file).into_iter().map(|(k, set)| if set { k } else { format!("{k}  (empty)") }).collect();
        print(&if l.is_empty() { format!("There is nothing in {}", file.display()) } else { l.join("\n") });
        return 0;
    }
    if !secret::valid(key) {
        eprintln!("scode: {key:?} cannot be the name of a key. It has only letters, digits and _");
        return 2;
    }
    if !again && has(&file, key) {
        print(&format!("{key} is in {} already. With --replace the user is asked for another one.", file.display()));
        return 0;
    }
    w.ask = key.into();
    w.secret = Some((key.into(), file.clone()));
    match send(w) {
        End::Nobody(why) => nobody(why),
        End::Said(v) if v["saved"] == true => {
            print(&format!("{key} is in {} now.", file.display()));
            if let Some(list) = secret::keep_out_of_git(&file) {
                print(&format!("Git did not ignore that file yet, so it stands in {} now.", list.display()));
            }
            0
        }
        End::Said(v) => {
            eprintln!("scode: {}", v["error"].as_str().unwrap_or("The user does not want to give it"));
            1
        }
    }
}
fn has(file: &Path, key: &str) -> bool {
    secret::names(file).iter().any(|(k, set)| k == key && *set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_program_asks_and_gets_its_answer() {
        let (mut mine, theirs) = Stream::pair().unwrap();
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let send: Send = Arc::new(move |m| _ = tx.lock().unwrap().send(m));
        std::thread::spawn(move || take(theirs, send));
        let w = Wire { session: "w1".into(), ask: "May it\x1b[31m?".into(), about: vec!["one\ntwo".into()], words: Some(("Allow".into(), "Deny".into())), ..Default::default() };
        writeln!(mine, "{}", serde_json::to_string(&w).unwrap()).unwrap();
        let Ok(Msg::Request(r)) = rx.recv() else { panic!() };
        assert_eq!((r.session.as_str(), r.q.ask.as_str(), r.q.about.len(), r.q.space), ("w1", "May it [31m?", 2, None));
        assert!(!r.meant() && !r.takes_keys(Instant::now()));
        r.picked(2);
        let mut line = String::new();
        BufReader::new(mine.try_clone().unwrap()).read_line(&mut line).unwrap();
        assert_eq!(line.trim(), r#"{"yes":false}"#);
        drop(mine);
        assert!(matches!(rx.recv(), Ok(Msg::RequestGone(_))));
    }
}

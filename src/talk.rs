//! `synagy-talk`: agents see each other, send each other messages and read each other's screens. It asks the server that
//! they live in, over the same socket as the window.

use crate::host::{Host, Pane, Status};
use crate::{agents, os};
use serde_json::json;
use std::io::Write;

const HELP: &str = "synagy-talk: the agents in Synagy Code talk to each other

Usage: synagy-talk [--session <NAME>] <COMMAND>        (scode talk is the same)

  who                  All agents: address, state, agent, folder and title
  send <AGENT> <TEXT>  Give an agent a message, with the address for an answer
  read <AGENT> [N]     The last N lines of its terminal, 40 if nothing is said

<AGENT> is an address from `who`. The name of the agent or a part of its title will do if only one fits.
Without --session it is the set of sessions that this command runs in, or the usual one.";

/// Runs the command. Returns what the program ends with.
pub fn run(args: &[String]) -> i32 {
    let (session, args) = match args {
        [o, n, rest @ ..] if o == "--session" => (Some(n.clone()), rest),
        [o, rest @ ..] if o.starts_with("--session=") => (Some(o["--session=".len()..].into()), rest),
        _ => (None, args),
    };
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match words[..] {
        [] | ["-h" | "--help" | "help", ..] => Ok(HELP.into()),
        ["who"] => Room::enter(session).map(|r| r.who()),
        ["send", to, ref text @ ..] if !text.is_empty() => Room::enter(session).and_then(|r| r.send(to, &text.join(" "))),
        ["read", from] => Room::enter(session).and_then(|r| r.read(from, 40)),
        ["read", from, n] if n.parse::<usize>().is_ok_and(|n| n > 0) => Room::enter(session).and_then(|r| r.read(from, n.parse().unwrap_or(40))),
        _ => {
            eprintln!("{HELP}");
            return 2;
        }
    };
    match r {
        // Whoever reads this may have stopped early, as `head` does.
        Ok(t) => _ = writeln!(std::io::stdout(), "{t}"),
        Err(e) => {
            eprintln!("synagy-talk: {e}");
            return 1;
        }
    }
    0
}

/// The sessions of one server, and which of them this command runs in.
struct Room {
    host: Host,
    all: Vec<Pane>,
    me: Option<String>,
}

impl Room {
    fn enter(session: Option<String>) -> Result<Self, String> {
        let me = std::env::var("SYNAGY_CODE_SESSION").ok().filter(|m| !m.is_empty());
        let look = |name: Option<String>| {
            let host = Host::new(name);
            host.list().map(|all| Self { me: me.clone().filter(|m| all.iter().any(|p| p.id == *m)), host, all })
        };
        let named = session.is_some();
        let first = look(session);
        if !named && me.is_some() && !first.as_ref().is_ok_and(|r| r.me.is_some()) {
            // It runs in a set of sessions with a name.
            if let Some(r) = crate::server::names().into_iter().filter_map(|n| look(Some(n)).ok()).find(|r| r.me.is_some()) {
                return Ok(r);
            }
        }
        first.map_err(|_| "Synagy Code is not running".into())
    }

    fn who(&self) -> String {
        let l: Vec<String> = self.all.iter().filter(|p| p.agent.is_some()).map(|p| self.line(p)).collect();
        if l.is_empty() { "No agent is open.".into() } else { l.join("\n") }
    }
    fn line(&self, p: &Pane) -> String {
        let you = if self.me.as_ref() == Some(&p.id) { "  (you)" } else { "" };
        format!("{:<16} {:<8} {:<12} {}  {}{you}", p.id, state(p.status), p.agent.as_deref().unwrap_or(""), p.cwd, p.title).trim_end().into()
    }

    /// The agent that is meant: by its address, its name, or a part of its title.
    fn find(&self, word: &str) -> Result<&Pane, String> {
        if let Some(p) = self.all.iter().find(|p| p.id == word) {
            // What a shell gets would be run as a command.
            return if p.agent.is_some() { Ok(p) } else { Err(format!("No agent runs in {word}")) };
        }
        let others = || self.all.iter().filter(|p| p.agent.is_some() && self.me.as_ref() != Some(&p.id));
        let low = word.trim().to_lowercase();
        // Its other names count as well: antigravity is agy.
        let known = agents::named(std::slice::from_ref(&low));
        let mut fit: Vec<&Pane> = others().filter(|p| p.agent.as_deref().is_some_and(|a| a.to_lowercase() == low || Some(a) == known)).collect();
        if fit.is_empty() && !low.is_empty() {
            fit = others().filter(|p| p.title.to_lowercase().contains(&low)).collect();
        }
        match fit[..] {
            [p] => Ok(p),
            [] => Err(format!("No agent fits \"{word}\". There are:\n{}", self.who())),
            _ => Err(format!("More than one agent fits \"{word}\". Take the address:\n{}", fit.iter().map(|p| self.line(p)).collect::<Vec<_>>().join("\n"))),
        }
    }

    fn send(&self, to: &str, text: &str) -> Result<String, String> {
        let p = self.find(to)?;
        if self.me.as_ref() == Some(&p.id) {
            return Err("This is your own session".into());
        }
        if p.status == Status::Blocked {
            // Enter would choose one of the answers.
            return Err(format!("{} asks the user something right now, and a message would answer it. Try again later.", p.id));
        }
        let text: String = text.trim().chars().filter(|c| !c.is_control() || "\n\t".contains(*c)).collect();
        if text.is_empty() {
            return Err("The message is empty".into());
        }
        // An update from a version without this command does not bring the short name along.
        let command = if os::find("synagy-talk").is_some() { "synagy-talk" } else { "scode talk" };
        let from = self.me.as_ref().and_then(|m| self.all.iter().find(|p| p.id == *m));
        self.host.ask("prompt", json!({"id": p.id, "text": letter(from, &text, command)}))?;
        Ok(format!("Delivered to {} ({})", p.id, p.agent.as_deref().unwrap_or("")))
    }

    fn read(&self, from: &str, n: usize) -> Result<String, String> {
        let p = self.find(from)?;
        // Empty lines are left out, so some more are needed.
        let v = self.host.ask("recent", json!({"id": p.id, "lines": n.saturating_mul(4).clamp(400, 2000)}))?;
        let text = plain(v.as_str().unwrap_or(""));
        let l: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
        Ok(l[l.len().saturating_sub(n)..].join("\n"))
    }
}

fn state(s: Status) -> &'static str {
    match s {
        Status::Idle => "idle",
        Status::Working => "working",
        Status::Blocked => "asks",
        Status::Done => "done",
        Status::Unknown => "unknown",
    }
}

/// The message as the other agent gets it: who wrote it, and how to answer.
fn letter(from: Option<&Pane>, text: &str, command: &str) -> String {
    match from {
        Some(p) => format!("[synagy-talk from {} {}] {text}\n(If an answer is needed: {command} send {} \"…\")", p.agent.as_deref().unwrap_or("shell"), p.id, p.id),
        None => format!("[synagy-talk] {text}\n(Sent from outside of Synagy Code, there is no address for an answer.)"),
    }
}

/// Text without its colours and links.
fn plain(t: &str) -> String {
    let (mut out, mut it) = (String::with_capacity(t.len()), t.chars());
    while let Some(c) = it.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('[') => _ = it.find(|c| ('@'..='~').contains(c)),
            Some(']') => {
                while let Some(c) = it.next() {
                    if c == '\x07' || c == '\x1b' && it.next().is_some() {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(id: &str, agent: Option<&str>, title: &str) -> Pane {
        Pane { id: id.into(), agent: agent.map(String::from), title: title.into(), ..Default::default() }
    }
    fn room() -> Room {
        let all = vec![pane("s1-0", Some("claude"), "Fix the login"), pane("s1-1", Some("claude"), "Write the docs"), pane("s1-2", Some("agy"), ""), pane("s1-3", None, "docs")];
        Room { host: Host::new(Some("nobody".into())), all, me: Some("s1-0".into()) }
    }

    #[test]
    fn finds_who_is_meant() {
        let mut r = room();
        let id = |r: &Room, w: &str| r.find(w).map(|p| p.id.clone());
        assert_eq!(id(&r, "s1-1").unwrap(), "s1-1");
        assert_eq!(id(&r, "Agy").unwrap(), "s1-2");
        assert_eq!(id(&r, "antigravity").unwrap(), "s1-2");
        // Nobody means itself with a name, and no message goes to a shell.
        assert_eq!(id(&r, "claude").unwrap(), "s1-1");
        assert_eq!(id(&r, "DOCS").unwrap(), "s1-1");
        assert!(id(&r, "s1-3").is_err());
        assert!(id(&r, "login").is_err());
        assert!(id(&r, "").is_err());
        r.me = None;
        let e = id(&r, "claude").unwrap_err();
        assert!(e.contains("s1-0") && e.contains("s1-1") && !e.contains("s1-2"));
    }

    #[test]
    fn sends_nothing_that_would_answer_a_question() {
        let mut r = room();
        r.all[1].status = Status::Blocked;
        assert!(r.send("s1-1", "yes").unwrap_err().contains("asks the user"));
        assert!(r.send("s1-0", "me").unwrap_err().contains("your own"));
        assert!(r.send("s1-2", " \x1b ").unwrap_err().contains("empty"));
    }

    #[test]
    fn a_letter_says_how_to_answer() {
        let r = room();
        let l = letter(Some(&r.all[0]), "Hello", "synagy-talk");
        assert!(l.starts_with("[synagy-talk from claude s1-0] Hello\n") && l.contains("synagy-talk send s1-0 "));
        assert!(!letter(None, "Hello", "synagy-talk").contains(" send "));
    }

    #[test]
    fn reads_without_colours() {
        assert_eq!(plain("\x1b[0;1;38;2;1;2;3mhi\x1b[0m \x1b]8;;https://a.b\x1b\\link\x1b]8;;\x1b\\!\nä"), "hi link!\nä");
    }
}

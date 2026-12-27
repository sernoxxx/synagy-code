//! What an agent has running: the commands it started that have not ended yet, and since when. They are found in the
//! list of processes, so this works for every agent and for commands that run on in the background.

use crate::herdr::{Herdr, Msg, Send};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pid: i32,
    /// The whole command as the agent gave it.
    pub text: String,
    /// The part that says what it does, in one line.
    pub label: String,
    /// Seconds since 1970.
    pub since: i64,
}

/// Sessions with an agent: id, and the name of the agent.
pub type Agents = Arc<Mutex<Vec<(String, String)>>>;

/// Commands shorter than this come and go too fast to be read.
const SHORT: f64 = 2.0;
/// What an agent starts within its first seconds are its own helpers.
const OPENING: f64 = 3.0;

struct Proc {
    parent: i32,
    /// Seconds after the start of the computer.
    start: f64,
}

pub fn watch(h: Herdr, agents: Agents, send: Send) {
    std::thread::spawn(move || {
        let boot = std::time::UNIX_EPOCH.elapsed().map_or(0.0, |d| d.as_secs_f64()) - uptime();
        // The first process of each agent, and when herdr was asked for it.
        let mut roots: HashMap<String, (i32, Instant)> = HashMap::new();
        let mut last: Vec<(String, Vec<Run>)> = vec![];
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let list = agents.lock().unwrap().clone();
            roots.retain(|id, _| list.iter().any(|a| a.0 == *id));
            let all = if list.is_empty() { HashMap::new() } else { table() };
            let mut now = vec![];
            for (id, agent) in list {
                let known = roots.get(&id).filter(|r| all.contains_key(&r.0) && r.1.elapsed() < Duration::from_secs(15)).map(|r| r.0);
                let root = known.or_else(|| {
                    let v = h.ask("pane.process_info", json!({"pane_id": id})).ok()?;
                    let pid = v["process_info"]["foreground_process_group_id"].as_i64()? as i32;
                    roots.insert(id.clone(), (pid, Instant::now()));
                    Some(pid)
                });
                let runs = root.map_or(vec![], |r| under(r, &agent, &all, uptime(), boot));
                if !runs.is_empty() {
                    now.push((id, runs));
                }
            }
            if now != last {
                last = now.clone();
                send(Msg::Runs(now));
            }
        }
    });
}

use list::{args, table, uptime};

/// The list of processes: when they started, who started them, and with which words.
#[cfg(unix)]
mod list {
    use super::{HashMap, Proc};

    pub fn uptime() -> f64 {
        std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split(' ').next()?.parse().ok()).unwrap_or(0.0)
    }

    pub fn table() -> HashMap<i32, Proc> {
        let Ok(dir) = std::fs::read_dir("/proc") else { return HashMap::new() };
        dir.flatten()
            .filter_map(|e| {
                let pid: i32 = e.file_name().to_str()?.parse().ok()?;
                Some((pid, stat(&std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)?))
            })
            .collect()
    }

    /// The name in brackets may contain anything, so reading starts after its last bracket.
    pub fn stat(t: &str) -> Option<Proc> {
        let f: Vec<&str> = t.rsplit_once(')')?.1.split_whitespace().collect();
        // Times are in hundredths of a second for every program, whatever the kernel uses itself.
        (f.first()? != &"Z").then_some(Proc { parent: f.get(1)?.parse().ok()?, start: f.get(19)?.parse::<f64>().ok()? / 100.0 })
    }

    pub fn args(pid: i32) -> Vec<String> {
        let b = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        b.split(|c| *c == 0).map(|a| String::from_utf8_lossy(a).into_owned()).collect()
    }
}
#[cfg(windows)]
mod list {
    use super::{HashMap, Proc};
    use std::sync::Mutex;
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    static ALL: Mutex<Option<System>> = Mutex::new(None);

    /// Here all times count from 1970.
    pub fn uptime() -> f64 {
        std::time::UNIX_EPOCH.elapsed().map_or(0.0, |d| d.as_secs_f64())
    }
    pub fn table() -> HashMap<i32, Proc> {
        let mut all = ALL.lock().unwrap();
        let s = all.get_or_insert_with(System::new);
        s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet));
        s.processes().iter().map(|(pid, p)| (pid.as_u32() as i32, Proc { parent: p.parent().map_or(0, |p| p.as_u32() as i32), start: p.start_time() as f64 })).collect()
    }
    pub fn args(pid: i32) -> Vec<String> {
        let all = ALL.lock().unwrap();
        all.as_ref().and_then(|s| s.process(Pid::from_u32(pid as u32))).map_or(vec![], |p| p.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect())
    }
}

fn base(p: &str) -> &str {
    let n = p.rsplit(crate::os::SEPARATORS).next().unwrap_or(p);
    if cfg!(windows) { n.strip_suffix(".exe").unwrap_or(n) } else { n }
}

/// The commands below the process of an agent, the oldest first.
fn under(root: i32, agent: &str, all: &HashMap<i32, Proc>, up: f64, boot: f64) -> Vec<Run> {
    let Some(begin) = all.get(&root).map(|p| p.start) else { return vec![] };
    let agent = agent.to_lowercase();
    let (mut out, mut todo) = (vec![], vec![root]);
    while let Some(p) = todo.pop() {
        for (&pid, c) in all.iter().filter(|c| c.1.parent == p) {
            let a = args(pid);
            if let Some(cmd) = given(&a) {
                if up - c.start >= SHORT && c.start - begin >= OPENING {
                    let text = unwrap(cmd);
                    out.push(Run { pid, label: label(&text), text, since: (boot + c.start).round() as i64 });
                }
            } else if a.iter().take(4).any(|a| {
                // An agent may consist of several processes, and Codex puts a sandbox around its commands.
                let b = base(a);
                b == "bwrap" || b.contains("sandbox") || b.trim_start_matches('.').starts_with(&agent)
            }) {
                todo.push(pid);
            }
        }
    }
    out.sort_by_key(|r| (r.since, r.pid));
    out
}

/// The command that a shell was started for, as in `bash -lc "…"`.
fn given(a: &[String]) -> Option<&str> {
    // Two shells of Windows, with words of their own for it.
    let word: &[&str] = match base(a.first()?).to_lowercase().as_str() {
        "cmd" => &["/c"],
        "powershell" | "pwsh" => &["-command", "-c"],
        _ => &[],
    };
    if !word.is_empty() {
        let i = a.iter().position(|a| word.contains(&a.to_lowercase().as_str()))?;
        return a.get(i + 1).map(|s| s.trim().trim_matches('"')).filter(|s| !s.is_empty());
    }
    if !["sh", "bash", "zsh", "fish", "dash", "ksh"].contains(&base(a.first()?).trim_start_matches('-')) {
        return None;
    }
    let i = a.iter().skip(1).take_while(|a| a.starts_with('-')).position(|a| !a.starts_with("--") && a.contains('c'))? + 1;
    a[i + 1..].iter().find(|a| !a.starts_with('-')).map(|s| s.trim()).filter(|s| !s.is_empty())
}

/// Splits shell text into its words, as (start, word without quotes). Unquoted `;`, `&&`, `||` and line ends are words too.
fn words(t: &str) -> Vec<(usize, String)> {
    let (mut out, mut word): (Vec<(usize, String)>, Option<(usize, String)>) = (vec![], None);
    let mut it = t.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '\'' => {
                let w = word.get_or_insert((i, String::new()));
                w.1.extend(it.by_ref().map(|c| c.1).take_while(|c| *c != '\''));
            }
            '"' => {
                let w = word.get_or_insert((i, String::new()));
                while let Some((_, c)) = it.next() {
                    match c {
                        '"' => break,
                        '\\' => match it.next() {
                            Some((_, c)) if "\"\\$`".contains(c) => w.1.push(c),
                            Some((_, c)) => w.1.extend(['\\', c]),
                            None => {}
                        },
                        c => w.1.push(c),
                    }
                }
            }
            '\\' => {
                let w = word.get_or_insert((i, String::new()));
                w.1.extend(it.next().map(|c| c.1));
            }
            '#' if word.is_none() => while it.next_if(|n| n.1 != '\n').is_some() {},
            ';' | '\n' => {
                out.extend(word.take());
                out.push((i, ";".into()));
            }
            '&' | '|' if it.peek().is_some_and(|n| n.1 == c) => {
                it.next();
                out.extend(word.take());
                out.push((i, ";".into()));
            }
            c if c.is_whitespace() => out.extend(word.take()),
            c => word.get_or_insert((i, String::new())).1.push(c),
        }
    }
    out.extend(word);
    out
}

/// Claude Code and OpenCode prepare the shell first and hand over the command itself with `eval`.
fn unwrap(t: &str) -> String {
    if ["source ", "shopt ", "[[ ", ". "].iter().any(|s| t.starts_with(s)) {
        let w = words(t);
        if let Some(c) = w.iter().rposition(|w| w.1 == "eval").and_then(|i| w.get(i + 1)) {
            return c.1.trim().into();
        }
    }
    t.into()
}

/// Leaves out what only prepares: changing the folder, variables, options, comments.
fn label(t: &str) -> String {
    let set = |w: &str| w.split_once('=').is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    let t = &t.replace("\\\n", " ");
    let w = words(t);
    let mut from = None;
    let mut i = 0;
    while i < w.len() {
        let end = w[i..].iter().position(|w| w.1 == ";").map_or(w.len(), |n| i + n);
        let first = w[i..end].iter().find(|w| !set(&w.1));
        if let Some(f) = first.filter(|f| !["cd", "export", "set", "shopt", "source", ".", "unset", "ulimit", "trap", "{", "("].contains(&f.1.as_str())) {
            from = Some(f.0);
            break;
        }
        i = end + 1;
    }
    let rest = &t[from.unwrap_or(0)..];
    rest.lines().next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "45 s", "12 min", "3 h 05"
pub fn long(secs: i64) -> String {
    match secs.max(0) {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s if s < 86400 => format!("{} h {:02}", s / 3600, s / 60 % 60),
        s => format!("{} d {} h", s / 86400, s / 3600 % 24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_command_of_an_agent() {
        let a = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(given(&a(&["/bin/bash", "-c", "ls"])), Some("ls"));
        assert_eq!(given(&a(&["bash", "-c", "-l", "ls -a"])), Some("ls -a"));
        assert_eq!(given(&a(&["/usr/bin/zsh", "-lc", "ls"])), Some("ls"));
        assert_eq!(given(&a(&["bash", "own.sh"])), None);
        assert_eq!(given(&a(&["node", "-c", "x.js"])), None);
        assert_eq!(given(&a(&["pwsh", "-NoProfile", "-Command", "npm test"])), Some("npm test"));
        assert_eq!(given(&a(&["cmd", "/d", "/s", "/c", "\"npm run dev\""])), Some("npm run dev"));
        let claude = r#"source /h/.claude/shell-snapshots/s.sh 2>/dev/null || true && { 'eval' 'case x in esac' ; } && eval 'cd /p && echo '"'"'it is'"'"'
npm run dev' && pwd -P >| /tmp/claude-1-cwd"#;
        assert_eq!(unwrap(claude), "cd /p && echo 'it is'\nnpm run dev");
        assert_eq!(unwrap("shopt -s x; eval \"echo \\\"a\\\" \\$HOME\""), "echo \"a\" $HOME");
        assert_eq!(unwrap("eval \"$(x)\"; make"), "eval \"$(x)\"; make");
    }

    #[test]
    fn says_what_it_does() {
        assert_eq!(label("cd ~/p; export PATH=\"$PATH:x\"; set -o pipefail; cargo test  --release 2>&1 | tail -3"), "cargo test --release 2>&1 | tail -3");
        assert_eq!(label("# it's a note; cd x\nKEY=abc npm run dev\necho done"), "npm run dev");
        assert_eq!(label("cd /tmp && for i in 1 2; do sleep 1; done"), "for i in 1 2; do sleep 1; done");
        assert_eq!(label("cd /tmp"), "cd /tmp");
        assert_eq!(label("echo 'größer; als' && x"), "echo 'größer; als' && x");
        assert_eq!(label(""), "");
    }

    #[test]
    fn times() {
        assert_eq!([5, 65, 3900, 180_000].map(long), ["5 s", "1 min", "1 h 05", "2 d 2 h"]);
    }

    #[test]
    fn sees_running_children() {
        let (shell, how, what) = if cfg!(windows) { ("cmd", "/c", "ping -n 20 127.0.0.1") } else { ("bash", "-c", "sleep 20; echo ä") };
        let mut c = std::process::Command::new(shell).args([how, what]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let (me, all) = (std::process::id() as i32, table());
        // As if both had begun long ago.
        let up = uptime() + 10.0;
        let mut all = all;
        all.get_mut(&me).unwrap().start -= 10.0;
        let runs = under(me, "claude", &all, up, 0.0);
        let _ = c.kill();
        let _ = c.wait();
        assert!(runs.iter().any(|r| r.text == what && r.pid == c.id() as i32));
        #[cfg(unix)]
        assert!(list::stat("7 (a) b) Z 1 2").is_none());
    }
}

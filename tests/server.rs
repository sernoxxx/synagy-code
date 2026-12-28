//! The server as a whole: the real program, a real shell, and the same socket that the window uses.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
#[cfg(windows)]
use uds_windows::UnixStream;

struct Server {
    home: PathBuf,
    child: Child,
}
impl Server {
    fn start(home: &Path) -> Self {
        let mut c = Command::new(env!("CARGO_BIN_EXE_scode"));
        c.args(["server", "--session", "t"]).stdin(Stdio::null()).stdout(Stdio::null());
        for k in ["XDG_STATE_HOME", "HOME", "LOCALAPPDATA", "ZDOTDIR"] {
            c.env(k, home);
        }
        #[cfg(unix)]
        c.env("SHELL", "/bin/sh");
        let s = Self { home: home.into(), child: c.spawn().unwrap() };
        until("the server answers", || s.line().is_some());
        s
    }
    fn socket(&self) -> PathBuf {
        let mut todo = vec![self.home.clone()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                match e.file_name().to_str() {
                    Some("t.sock") => return e.path(),
                    _ if e.path().is_dir() => todo.push(e.path()),
                    _ => {}
                }
            }
        }
        self.home.join("none")
    }
    fn line(&self) -> Option<UnixStream> {
        UnixStream::connect(self.socket()).ok()
    }
    fn ask(&self, method: &str, params: Value) -> Value {
        let mut l = self.line().unwrap();
        writeln!(l, "{}", json!({"method": method, "params": params})).unwrap();
        let mut t = String::new();
        BufReader::new(l).read_line(&mut t).unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        assert!(v["error"].is_null(), "{method}: {v}");
        v["result"].clone()
    }
    fn screen(&self, id: &str) -> String {
        self.ask("screen", json!({"id": id})).as_str().unwrap().into()
    }
    fn list(&self) -> Vec<Value> {
        let mut l = self.line().unwrap();
        writeln!(l, "{}", json!({"method": "watch"})).unwrap();
        let mut t = String::new();
        BufReader::new(l).read_line(&mut t).unwrap();
        serde_json::from_str(&t).unwrap()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn until(what: &str, mut is: impl FnMut() -> bool) {
    let from = Instant::now();
    while !is() {
        assert!(from.elapsed() < Duration::from_secs(30), "waited too long until {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Two agents that are only scripts: one asks, the other one answers to the address that the message brings along.
#[cfg(unix)]
#[test]
fn agents_talk_to_each_other() {
    use std::os::unix::fs::PermissionsExt;
    let home = PathBuf::from(format!("/tmp/scode-talk-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let agent = |name: &str, does: &str| {
        let p = home.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{does}\n")).unwrap();
        std::fs::set_permissions(&p, PermissionsExt::from_mode(0o755)).unwrap();
        p
    };
    let asks = agent("claude", "read go; synagy-talk send codex ping; cat");
    let answers = agent("codex", r#"while read -r l; do case "$l" in *" send s"*) to="${l##* send }"; synagy-talk send "${to%% *}" pong;; esac; done"#);
    let s = Server::start(&home);
    let bin = Path::new(env!("CARGO_BIN_EXE_synagy-talk")).parent().unwrap();
    let vars = json!({"PATH": format!("{}:/usr/bin:/bin", bin.display()), "HOME": home, "XDG_STATE_HOME": home, "SHELL": "/bin/sh"});
    let open = |p: &Path| s.ask("create", json!({"cwd": home, "run": p, "env": vars})).as_str().unwrap().to_string();
    let (a, b) = (open(&asks), open(&answers));
    until("both agents are known", || s.list().iter().filter(|p| p["agent"].is_string()).count() == 2);

    // The command finds the server that it runs in by itself, although that one has a name.
    s.ask("text", json!({"id": a, "text": "go\r"}));
    until("the answer is there", || s.screen(&a).contains(&format!("[synagy-talk from codex {b}] pong")));
    assert!(s.screen(&b).contains(&format!("[synagy-talk from claude {a}] ping")));

    // From outside.
    let talk = |args: &[&str]| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_synagy-talk"));
        for k in ["HOME", "XDG_STATE_HOME"] {
            c.env(k, &home);
        }
        let o = c.args(["--session", "t"]).args(args).env_remove("SYNAGY_CODE_SESSION").output().unwrap();
        (o.status.success(), String::from_utf8_lossy(&o.stdout).to_string())
    };
    let (ok, who) = talk(&["who"]);
    assert!(ok && who.contains(&a) && who.contains(&b) && !who.contains("(you)"), "{who}");
    let (ok, text) = talk(&["read", "codex", "50"]);
    assert!(ok && text.contains("ping"), "{text}");
    assert!(!talk(&["send", "nobody", "hello"]).0);
    s.ask("stop", json!({}));
    drop(s);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_session_lives_in_the_server() {
    // Short, because the path of a socket must not be long.
    let base = if cfg!(windows) { std::env::temp_dir() } else { "/tmp".into() };
    let home = base.join(format!("scode-test-{}", std::process::id()));
    let work = home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let mut s = Server::start(&home);

    // A command runs in the folder that was asked for, and the session shows what it writes.
    let id: String = s.ask("create", json!({"cwd": work, "run": "echo one-$((40+2))"})).as_str().unwrap().into();
    until("the command has run", || s.screen(&id).contains("one-42"));
    let there = |p: &Value| Path::new(p["cwd"].as_str().unwrap()).file_name().is_some_and(|n| n == "work");
    until("the folder is known", || s.list().iter().any(|p| p["id"] == id.as_str() && there(p)));

    // A window sees it, writes into it and changes its size.
    let mut l = s.line().unwrap();
    writeln!(l, "{}", json!({"method": "attach", "params": {"id": id, "cols": 70, "rows": 20}})).unwrap();
    let mut from = BufReader::new(l.try_clone().unwrap());
    let mut frame = move || {
        let mut head = String::new();
        from.read_line(&mut head).unwrap();
        let n: Vec<usize> = head.split_whitespace().map(|n| n.parse().unwrap()).collect();
        let mut b = vec![0; n[2]];
        from.read_exact(&mut b).unwrap();
        ((n[0], n[1]), String::from_utf8(b).unwrap())
    };
    let (size, text) = frame();
    assert!(size == (70, 20) && text.contains("one-42"), "{size:?} {text:?}");
    // "echo two-$((1+1))" and Enter.
    writeln!(l, "{}", json!({"keys": "ZWNobyB0d28tJCgoMSsxKSkN"})).unwrap();
    until("the window sees the answer", || frame().1.contains("two-2"));
    writeln!(l, "{}", json!({"size": [90, 25]})).unwrap();
    until("the size is another one", || frame().0 == (90, 25));
    drop(l);

    // A text of several lines goes in and is sent.
    s.ask("prompt", json!({"id": id, "text": "echo three-$((1+2))"}));
    until("the message was sent", || s.screen(&id).contains("three-3"));

    // A window that asks for it hears where it stands in what is kept, and goes to any line of that.
    let rows = if cfg!(windows) { "1..90 | % { \"row-$_\" }" } else { "i=0; while [ $i -lt 90 ]; do i=$((i+1)); echo row-$i; done" };
    s.ask("prompt", json!({"id": id, "text": rows}));
    until("everything was written", || s.screen(&id).contains("row-90"));
    let mut l = s.line().unwrap();
    writeln!(l, "{}", json!({"method": "attach", "params": {"id": id, "cols": 90, "rows": 25, "parts": true}})).unwrap();
    let mut from = BufReader::new(l.try_clone().unwrap());
    let mut place = move || {
        let mut head = String::new();
        from.read_line(&mut head).unwrap();
        let n: Vec<usize> = head.split_whitespace().map(|n| n.parse().unwrap()).collect();
        let mut b = vec![0; n[2] + n[5]];
        from.read_exact(&mut b).unwrap();
        (n[3], n[4])
    };
    until("it is at the end", || matches!(place(), (60.., 0)));
    writeln!(l, "{}", json!({"to": 7})).unwrap();
    until("it is where it wanted to go", || matches!(place(), (above, up) if above - up == 7));
    drop(l);

    // The computer goes off without a word, and the session is there again afterwards, in its folder.
    let kept = || s.socket().with_file_name("t.json");
    until("it is written down", || std::fs::read_to_string(kept()).is_ok_and(|t| t.contains(&id)));
    let _ = s.child.kill();
    let _ = s.child.wait();
    drop(s);
    let mut s = Server::start(&home);
    until("the session is back", || s.list().iter().any(|p| p["id"] == id.as_str() && there(p)));

    // The shell ends, and so does the session. The last one gone, the server stops when it is told to.
    s.ask("text", json!({"id": id, "text": "exit\r"}));
    until("the session is gone", || s.list().is_empty());
    s.ask("stop", json!({}));
    until("the server is gone", || s.child.try_wait().unwrap().is_some());
    assert!(!s.socket().exists());
    drop(s);
    let _ = std::fs::remove_dir_all(&home);
}

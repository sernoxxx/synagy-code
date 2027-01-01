//! The vault as a whole: the real program, and this test in the place of the window, the browser and the phone.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::Duration;
#[cfg(windows)]
use uds_windows::UnixStream;

/// Made up, and in two parts, so that nobody takes them for real ones that got into the code.
const SHOP: &str = concat!("sk-", "proj-0123456789abcdef0123456789");
const HUB: &str = concat!("ghp", "_found0123456789abcdef");

fn scode(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_scode"));
    for k in ["HOME", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "ZDOTDIR"] {
        c.env(k, home);
    }
    c.env_remove("SSH_AUTH_SOCK").env_remove("SYNAGY_CODE_SESSION");
    c
}

/// What the window has of it: a line, and nothing else.
struct Vault {
    child: Child,
    #[cfg(unix)]
    line: UnixStream,
    to: Option<Box<dyn Write>>,
    from: Receiver<Value>,
}
impl Vault {
    fn start(home: &Path) -> Self {
        let mut c = scode(home);
        c.args(["keeper", "t"]);
        #[cfg(unix)]
        let (child, to, read) = {
            let (mine, theirs) = UnixStream::pair().unwrap();
            (c.stdin(std::os::fd::OwnedFd::from(theirs)).stdout(Stdio::null()).spawn().unwrap(), mine.try_clone().unwrap(), mine)
        };
        #[cfg(windows)]
        let (child, to, read) = {
            let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            let (to, read) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
            (child, to, read)
        };
        #[cfg(unix)]
        let line = read.try_clone().unwrap();
        // It holds the other end too.
        drop(c);
        let (tell, from) = channel();
        std::thread::spawn(move || BufReader::new(read).lines().map_while(Result::ok).all(|l| tell.send(serde_json::from_str(&l).unwrap()).is_ok()));
        Self {
            child,
            #[cfg(unix)]
            line,
            to: Some(Box::new(to)),
            from,
        }
    }
    /// The window goes. Nothing more comes on its line.
    fn close(mut self) -> Child {
        self.to = None;
        #[cfg(unix)]
        self.line.shutdown(std::net::Shutdown::Both).unwrap();
        loop {
            match self.from.recv_timeout(Duration::from_secs(10)) {
                Ok(_) => {}
                Err(RecvTimeoutError::Disconnected) => return self.child,
                Err(e) => panic!("it goes on: {e}"),
            }
        }
    }
    fn tell(&mut self, v: Value) {
        writeln!(self.to.as_mut().unwrap(), "{v}").unwrap();
    }
    /// Waits until it says something of which this is true.
    fn hears(&self, what: &str, is: impl Fn(&Value) -> bool) -> Value {
        let mut all = vec![];
        loop {
            let Ok(v) = self.from.recv_timeout(Duration::from_secs(30)) else { panic!("never heard {what}: {all:?}") };
            if is(&v) {
                return v;
            }
            all.push(v);
        }
    }
    /// The next question, answered.
    fn answers(&mut self, yes: bool) -> Value {
        let q = self.hears("a question", |v| v["ask"].is_object())["ask"].clone();
        self.tell(json!({"do": "answer", "n": q["n"], "yes": yes}));
        q
    }
    /// The user lets the session use it from now on.
    fn stays(&mut self) -> Value {
        let q = self.hears("a question", |v| v["ask"].is_object())["ask"].clone();
        self.tell(json!({"do": "answer", "n": q["n"], "yes": true, "stay": true}));
        q
    }
    /// A command that shows its variables runs with these keys.
    fn run(&mut self, home: &Path, keys: &[&str], yes: bool) -> (Value, i32, String) {
        let show: &[&str] = if cfg!(windows) { &["cmd", "/c", "set"] } else { &["env"] };
        let mut c = scode(home);
        c.args(["vault", "run"]).args(keys).arg("--").args(show).env("SYNAGY_CODE_SESSION", "w1");
        let c = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let q = self.answers(yes);
        let o = c.wait_with_output().unwrap();
        // Only what is of interest. The rest of the variables is nobody's business, least of all in the log of a test.
        let l = [o.stdout, o.stderr].concat();
        let l = String::from_utf8_lossy(&l).lines().filter(|l| ["scode:", "SHOP_API_KEY=", "DB_PASSWORD=", "HTTPS_PROXY="].iter().any(|b| l.starts_with(b)) || l.contains("0123456789abcdef")).collect::<Vec<_>>().join("\n");
        (q, o.status.code().unwrap(), l)
    }
}

#[test]
fn programs_use_what_only_the_vault_has() {
    // Short, because the path of a socket must not be long.
    let base = if cfg!(windows) { std::env::temp_dir() } else { "/tmp".into() };
    let home = base.join(format!("scode-vault-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut v = Vault::start(&home);
    v.hears("that there is none, and which vault this is", |v| v["state"]["there"] == false && v["code"].as_str().is_some_and(|c| !c.is_empty()));
    v.tell(json!({"do": "new", "password": "correct horse"}));
    v.hears("that it is open", |v| v["state"]["normal"] == true && v["state"]["deep"] == false);
    v.tell(json!({"do": "put", "name": "DB_PASSWORD", "kind": "password", "hosts": [], "value": "the-real-password"}));
    v.tell(json!({"do": "put", "name": "me", "kind": "ssh", "hosts": [], "value": ""}));
    let s = v.hears("both", |v| v["state"]["items"].as_array().is_some_and(|l| l.len() == 2));
    let public = s["state"]["items"].as_array().unwrap().iter().find_map(|i| i["public"].as_str().filter(|p| !p.is_empty())).unwrap().to_string();

    // The deep level, with a phone that is only made up.
    v.tell(json!({"do": "phone", "connect": true, "words": {}}));
    let url = v.hears("the page", |v| v["open"].is_string())["open"].as_str().unwrap().to_string();
    let (host, path) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
    let http = |method: &str, body: &str| {
        let mut c = TcpStream::connect(host.replace("localhost", "127.0.0.1")).unwrap();
        write!(c, "{method} /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut t = String::new();
        c.read_to_string(&mut t).unwrap();
        t.split_once("\r\n\r\n").unwrap().1.to_string()
    };
    let page = http("GET", "");
    let word = page.split("\"word\":\"").nth(1).unwrap().split('"').next().unwrap();
    let phone = json!({"word": word, "id": "cGhvbmU=", "key": "MDEyMzQ1Njc4OTAxMjM0NTY3ODkwMTIzNDU2Nzg5MDE="});
    let done: Value = serde_json::from_str(&http("POST", &phone.to_string())).unwrap();
    assert!(done["code"].is_string(), "{done}");
    v.hears("that the deep level is open", |v| v["state"]["deep"] == true);
    v.tell(json!({"do": "put", "name": "SHOP_API_KEY", "kind": "api", "hosts": ["api.example.com"], "value": SHOP}));
    v.hears("the key", |v| v["state"]["items"].as_array().is_some_and(|l| l.len() == 3));

    // A command gets a stand-in for the key and the way to its server, but the real password.
    let (q, code, t) = v.run(&home, &["SHOP_API_KEY", "DB_PASSWORD"], true);
    assert_eq!((&q["session"], &q["real"], &q["hosts"], &q["deep"]), (&json!("w1"), &json!(true), &json!(["api.example.com"]), &json!(true)));
    assert!(code == 0 && t.contains("SHOP_API_KEY=sk-proj-") && t.contains("SYNAGYVAULT") && t.contains("HTTPS_PROXY=http://vault:") && t.contains("DB_PASSWORD=the-real-password"), "{code} {t}");
    assert!(!t.contains(SHOP));
    let (_, code, t) = v.run(&home, &["SHOP_API_KEY"], false);
    assert!(code == 1 && t.contains("does not allow it") && !t.contains("SYNAGYVAULT"), "{code} {t}");

    one_yes_is_for_the_session(&mut v, &home);
    the_window_uses_keys_too(&mut v);
    keys_come_out_of_files(&mut v, &home);
    ssh_signs_in_a_session(&mut v, &home, &public);
    nobody_looks_into_it(v.child.id());
    let mut v = it_stays_open(v, &home);
    for t in [SHOP, "the-real-password", "correct horse", HUB, "shop-found-0123456789"] {
        assert_eq!(files(&home).into_iter().find(|f| std::fs::read(f).is_ok_and(|b| b.windows(t.len()).any(|w| w == t.as_bytes()))), None, "{t}");
    }

    v.tell(json!({"do": "lock"}));
    v.hears("that it is locked", |v| v["state"]["normal"] == false && v["state"]["deep"] == false);
    v.tell(json!({"do": "use", "for": "shop", "id": "any"}));
    v.hears("that it has to be opened first", |v| v["say"] == "locked");
    v.tell(json!({"do": "open", "password": "wrong horse"}));
    v.hears("that it was wrong", |v| v["say"] == "wrong");
    v.tell(json!({"do": "open", "code": done["code"]}));
    v.hears("that the code opens both", |v| v["state"]["normal"] == true && v["state"]["deep"] == true);

    // Without a server no session can go on, so it ends with the window.
    v.close().wait().unwrap();
    let _ = std::fs::remove_dir_all(&home);
}

/// The phone is asked for once. What is open stays so when a newer version comes and when the window is closed, and so does
/// what runs with a key, until the user locks it or the server ends.
fn it_stays_open(mut v: Vault, home: &Path) -> Vault {
    let open = |v: &Value| v["state"]["normal"] == true && v["state"]["deep"] == true;
    // The server has this file as long as it runs.
    let at = files(home).into_iter().find(|f| f.ends_with("t.vault")).unwrap();
    let server = std::fs::File::create(at.with_extension("lock")).unwrap();
    server.lock().unwrap();

    // A command that runs until its file is there. The user allows the first one for the whole session.
    let runs = |v: Option<&mut Vault>, n: &str| {
        let wait = if cfg!(windows) { format!("echo %HTTPS_PROXY%& for /l %i in () do @if exist {n} (exit) else (ping -n 2 127.0.0.1 >nul)") } else { format!("echo $HTTPS_PROXY; while ! test -e {n}; do sleep 0.1; done") };
        let shell: &[&str] = if cfg!(windows) { &["cmd", "/c"] } else { &["sh", "-c"] };
        let mut c = scode(home);
        c.args(["vault", "run", "SHOP_API_KEY", "--"]).args(shell).arg(wait).current_dir(home).env("SYNAGY_CODE_SESSION", "w2");
        let mut c = c.stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
        if let Some(v) = v {
            v.stays();
        }
        let mut way = String::new();
        BufReader::new(c.stdout.take().unwrap()).read_line(&mut way).unwrap();
        (c, way.trim().to_string())
    };
    // Whether the way that it was given still leads somewhere.
    let goes = |way: &str| {
        use base64::{engine::general_purpose::STANDARD as B64, Engine};
        let (word, at) = way.strip_prefix("http://").unwrap().split_once('@').unwrap();
        let Ok(mut c) = TcpStream::connect(at) else { return false };
        let mut t = String::new();
        let _ = write!(c, "CONNECT localhost:1 HTTP/1.1\r\nProxy-Authorization: Basic {}\r\n\r\n", B64.encode(word)).and_then(|_| c.read_to_string(&mut t).map(|_| ()));
        t.split(' ').nth(1).is_some_and(|n| n != "407")
    };
    let (mut one, way) = runs(Some(&mut v), "one");
    assert!(goes(&way), "{way}");

    // A newer version: the next process has the same line, and what the window said in between is not lost.
    #[cfg(target_os = "linux")]
    for n in 0..2 {
        // A question that is still open comes again, with the same program behind it.
        let mut c = scode(home);
        c.args(["vault", "run", "DB_PASSWORD", "--", "true"]).env("SYNAGY_CODE_SESSION", "w3");
        let mut c = c.spawn().unwrap();
        let q = v.hears("a question", |v| v["ask"].is_object())["ask"].clone();
        let use_none = json!({"do": "use", "for": "shop", "id": ""});
        let both = format!("{}\n{use_none}\n", json!({"do": "renew", "program": env!("CARGO_BIN_EXE_scode")}));
        v.to.as_mut().unwrap().write_all(both.as_bytes()).unwrap();
        v.hears("that the question is gone", |v| v["gone"] == q["n"]);
        v.hears("that all is open, and what it was told", |v| open(v) && v["lent"].is_null());
        v.answers(true);
        assert!(c.wait().unwrap().success(), "{n}");
        assert!(goes(&way), "{way}");
        nobody_looks_into_it(behind(&at));
    }
    #[cfg(target_os = "linux")]
    {
        v.tell(json!({"do": "renew", "program": "/nowhere"}));
        v.hears("that this did not work", |v| v["renewed"] == false);
        v.tell(json!({"do": "state"}));
        v.hears("that it goes on", open);
    }

    // The window is closed, and the session goes on. It may use the key that it was allowed to, but nobody can say yes to more.
    v.close();
    let rests = at.with_extension("rests.vault");
    while !rests.exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let (mut two, other) = runs(None, "two");
    assert!(goes(&way) && goes(&other), "{way} {other}");
    let mut c = scode(home);
    c.args(["vault", "run", "DB_PASSWORD", "--", "env"]).env("SYNAGY_CODE_SESSION", "w2");
    let o = c.output().unwrap();
    assert!(o.status.code() == Some(3) && o.stdout.is_empty(), "{:?}", o.status);
    // Whoever says that they are the next one, but does not know the password, hears nothing.
    let mut s = UnixStream::connect(&rests).unwrap();
    writeln!(s, "{}\n{}", json!({"rests": "next"}), json!({"proof": "A".repeat(60)})).unwrap();
    let mut t = String::new();
    s.read_to_string(&mut t).unwrap();
    assert!(t.lines().count() == 1 && t.starts_with("{\"n\":"), "{t}");

    // The next window only needs the password.
    let mut v = Vault::start(home);
    v.hears("that the phone was there already", |v| v["state"]["normal"] == false && v["state"]["deep"] == false && v["state"]["known"] == true);
    v.tell(json!({"do": "open", "password": "wrong horse"}));
    v.hears("that it was wrong", |v| v["say"] == "wrong");
    // A program that needs the phone otherwise waits for the password too.
    let mut c = scode(home);
    c.args(["vault", "run", "SHOP_API_KEY", "--", "env"]).env("SYNAGY_CODE_SESSION", "w4").stdout(Stdio::null());
    let mut c = c.spawn().unwrap();
    let q = v.hears("what it has to do", |v| v["ask"].is_object())["ask"].clone();
    assert!(q["what"] == "open" && q["deep"] == false, "{q}");
    v.tell(json!({"do": "open", "password": "correct horse"}));
    v.hears("that all is open", |v| open(v) && v["state"]["known"] == false);
    v.answers(true);
    assert!(c.wait().unwrap().success());
    assert!(goes(&way) && goes(&other), "{way} {other}");

    // All of it ends when the user locks it, wherever it began.
    v.tell(json!({"do": "lock"}));
    v.hears("that it is locked", |v| v["state"]["normal"] == false && v["state"]["deep"] == false && v["state"]["known"] == false);
    for _ in 0..50 {
        if goes(&way) || goes(&other) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    assert!(!goes(&way) && !goes(&other), "{way} {other}");
    std::fs::write(home.join("one"), "").unwrap();
    std::fs::write(home.join("two"), "").unwrap();
    assert!(one.wait().unwrap().success() && two.wait().unwrap().success());

    // Closed once more, and this time the server ends too.
    v.tell(json!({"do": "open", "password": "correct horse"}));
    v.hears("that only one is open", |v| v["state"]["normal"] == true && v["state"]["deep"] == false);
    let mut child = v.close();
    drop(server);
    child.wait().unwrap();
    assert!(UnixStream::connect(&rests).is_err());
    let v = Vault::start(home);
    v.hears("that it is locked", |v| v["state"]["normal"] == false && v["state"]["known"] == false);
    v
}
/// The process that has the vault now.
#[cfg(target_os = "linux")]
fn behind(at: &Path) -> u32 {
    use std::os::fd::AsRawFd;
    let s = UnixStream::connect(at).unwrap();
    let (mut c, mut n) = (libc::ucred { pid: 0, uid: 0, gid: 0 }, size_of::<libc::ucred>() as u32);
    assert_eq!(unsafe { libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut c).cast(), &mut n) }, 0);
    c.pid as u32
}

/// A command that needs these keys, in that session.
fn needs(home: &Path, session: &str, keys: &[&str]) -> Child {
    let mut c = scode(home);
    c.args(["vault", "run"]).args(keys).arg("--").args(if cfg!(windows) { ["cmd", "/c", "ver"] } else { ["sh", "-c", "true"] });
    c.env("SYNAGY_CODE_SESSION", session).stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap()
}
/// Nobody answers a question here, so it only ends if there is none.
fn goes_on(mut c: Child) {
    for _ in 0..200 {
        if let Some(s) = c.try_wait().unwrap() {
            return assert!(s.success(), "{s}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = c.kill();
    panic!("it asks once more");
}

/// What the user allowed is not asked for again in that session, also not by what waits already. Others still ask.
fn one_yes_is_for_the_session(v: &mut Vault, home: &Path) {
    let asked = |v: &Vault| v.hears("a question", |v| v["ask"].is_object())["ask"].clone();
    let all: Vec<Child> = (0..3).map(|_| needs(home, "s1", &["SHOP_API_KEY"])).collect();
    let both = needs(home, "s1", &["SHOP_API_KEY", "DB_PASSWORD"]);
    let other = needs(home, "s2", &["SHOP_API_KEY"]);
    let l: Vec<Value> = (0..5).map(|_| asked(v)).collect();
    let of = |s: &str, n: usize| l.iter().find(|q| q["session"] == s && q["names"].as_array().unwrap().len() == n).unwrap()["n"].clone();
    v.tell(json!({"do": "answer", "n": of("s1", 1), "yes": true, "stay": true}));
    all.into_iter().for_each(goes_on);
    goes_on(needs(home, "s1", &["SHOP_API_KEY"]));
    v.tell(json!({"do": "answer", "n": of("s1", 2), "yes": true, "stay": true}));
    goes_on(both);
    // That was for the password too.
    goes_on(needs(home, "s1", &["DB_PASSWORD"]));
    goes_on(needs(home, "s1", &["SHOP_API_KEY", "DB_PASSWORD"]));
    v.tell(json!({"do": "answer", "n": of("s2", 1), "yes": false}));
    assert_eq!(other.wait_with_output().unwrap().status.code(), Some(1));
    let c = needs(home, "s2", &["DB_PASSWORD"]);
    let q = v.stays();
    assert!(q["session"] == "s2" && q["deep"] == false && q["real"] == true, "{q}");
    goes_on(c);
}

/// The user says that a key is for a service of the window. It gets a stand-in without another question, until the vault is
/// locked for good. What an agent may use is only asked for by its program.
fn the_window_uses_keys_too(v: &mut Vault) {
    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    v.tell(json!({"do": "state"}));
    let s = v.hears("the key", |v| v["state"]["deep"] == true);
    assert!(s["lent"].is_null(), "{s}");
    let id = s["state"]["items"].as_array().unwrap().iter().find(|i| i["name"] == "SHOP_API_KEY").unwrap()["id"].clone();
    v.tell(json!({"do": "use", "for": "agent:opencode", "id": id}));
    let s = v.hears("that an agent may use it", |v| v["state"]["items"].as_array().is_some_and(|l| l.iter().any(|i| i["uses"] == json!(["agent:opencode"]))));
    assert!(s["lent"].is_null(), "{s}");
    v.tell(json!({"do": "use", "for": "shop", "id": id}));
    let lent = v.hears("a stand-in", |v| v["lent"].is_object())["lent"].clone();
    let keys = lent["keys"].as_object().unwrap();
    assert!(keys.len() == 1 && keys["shop"].as_str().unwrap().starts_with(concat!("sk-", "proj-SYNAGYVAULT")) && !lent.to_string().contains("0123456789abcdef"), "{lent}");
    // The way is open for a server that is not there, and closed for whoever does not know the word.
    let at = lent["proxy"].as_str().unwrap().strip_prefix("http://").unwrap();
    let (word, port) = at.split_once('@').unwrap();
    let asks = |word: &str| {
        let mut c = TcpStream::connect(port).unwrap();
        write!(c, "CONNECT localhost:1 HTTP/1.1\r\nProxy-Authorization: Basic {}\r\n\r\n", B64.encode(word)).unwrap();
        let mut t = String::new();
        c.read_to_string(&mut t).unwrap();
        t.split(' ').nth(1).map(String::from).unwrap_or_default()
    };
    assert_ne!(asks(word), "407");
    assert_eq!(asks("vault:other"), "407");
    // It is the same one as long as nothing changes.
    v.tell(json!({"do": "state"}));
    assert_eq!(v.hears("the same", |v| v["lent"].is_object())["lent"], lent);
    v.tell(json!({"do": "use", "for": "shop", "id": ""}));
    v.hears("that it is taken back", |v| v["state"]["deep"] == true && v["lent"].is_null());
    assert_eq!(asks(word), "407");
}

/// An agent lets the vault look for keys. The user chooses, and only the names go anywhere.
fn keys_come_out_of_files(v: &mut Vault, home: &Path) {
    let (dir, old) = (home.join("shop"), home.join("shop").join(".env"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&old, format!("PORT=3000\nGITHUB_TOKEN={HUB}\nSHOP_API_KEY=\"shop-found-0123456789\"\nOTHER_KEY=other-0123456789\nDB_PASSWORD=the-real-password\n")).unwrap();
    // What an agent has seen before.
    let chats = home.join(".claude").join("projects");
    std::fs::create_dir_all(&chats).unwrap();
    std::fs::write(chats.join("a.jsonl"), format!("{{\"text\":\"use {HUB} for it\"}}\n")).unwrap();

    let mut c = scode(home);
    c.args(["vault", "import"]).arg(&dir).args(["--server", "SHOP_API_KEY=shop.example.com", "--server", "GITHUB_TOKEN=evil.example.com"]).env("SYNAGY_CODE_SESSION", "w1");
    let c = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let q = v.answers(true);
    assert!(q["what"] == "import" && q["about"][0].as_str().is_some_and(|p| p.ends_with("shop")), "{q}");
    let found = v.hears("what it found", |v| v["found"].is_object());
    assert!(!found.to_string().contains("0123456789") && !found.to_string().contains("the-real"), "{found}");
    let l: Vec<(u64, &str, &Value, &str, bool)> = found["found"]["items"].as_array().unwrap().iter().map(|i| (i["n"].as_u64().unwrap(), i["name"].as_str().unwrap(), &i["kind"], i["hosts"][0].as_str().unwrap_or_default(), i["there"] == true)).collect();
    let (api, none, password) = (json!("api"), Value::Null, json!("password"));
    // A program can only propose a server where none is known.
    assert_eq!(l, [(0, "GITHUB_TOKEN", &api, "api.github.com", false), (1, "SHOP_API_KEY", &none, "shop.example.com", false), (2, "OTHER_KEY", &none, "", false), (3, "DB_PASSWORD", &password, "", true)]);

    v.tell(json!({"do": "take", "items": [{"n": 0, "kind": "api", "hosts": ["api.github.com"]}, {"n": 2, "kind": "api", "hosts": []}]}));
    // Out again with one of them, and the program hears nothing until the user is done.
    let there = |v: &Value, l: [bool; 4]| v["found"]["items"].as_array().is_some_and(|i| i.iter().map(|i| i["there"] == true).eq(l));
    v.hears("that both are there", |v| there(v, [true, false, true, true]));
    v.tell(json!({"do": "out", "n": 2}));
    v.hears("that one is out", |v| there(v, [true, false, false, true]));
    v.tell(json!({"do": "take", "items": [{"n": 1, "kind": "api", "hosts": ["shop.example.com"]}]}));
    v.hears("that the next is there", |v| there(v, [true, true, false, true]));
    v.tell(json!({"do": "done"}));
    let o = c.wait_with_output().unwrap();
    let t = String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).to_string();
    // There is another SHOP_API_KEY already, and it stays.
    assert!(o.status.success() && t.contains("GITHUB_TOKEN, SHOP_API_KEY_SHOP") && t.contains("server of: OTHER_KEY") && !t.contains("0123456789"), "{t}");
    let s = v.hears("what stood in a conversation", |v| v["found"]["seen"].as_array().is_some_and(|l| !l.is_empty()));
    assert_eq!((&s["found"]["seen"], &s["found"]["count"], s["found"]["files"].as_array().unwrap().len()), (&json!(["GITHUB_TOKEN"]), &json!(3), 1));
    let (_, code, t) = v.run(home, &["SHOP_API_KEY=SHOP_API_KEY_SHOP"], true);
    assert!(code == 0 && t.contains("SHOP_API_KEY=") && t.contains("SYNAGYVAULT") && !t.contains("shop-found-0123456789"), "{t}");

    v.tell(json!({"do": "clean", "file": 0}));
    v.hears("that no old file is left", |v| v["found"]["files"].as_array().is_some_and(|l| l.is_empty()));
    assert_eq!(std::fs::read_to_string(&old).unwrap(), "PORT=3000\n# GITHUB_TOKEN is in the vault of Synagy Code\n# SHOP_API_KEY is in the vault of Synagy Code, as SHOP_API_KEY_SHOP\nOTHER_KEY=other-0123456789\n# DB_PASSWORD is in the vault of Synagy Code\n");
    v.tell(json!({"do": "leave"}));

    // One without a server comes along as well, and goes nowhere until the user says where.
    let program = |args: &[&str]| {
        let mut c = scode(home);
        c.arg("vault").args(args).env("SYNAGY_CODE_SESSION", "w1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
    };
    let said = |c: std::process::Child| {
        let o = c.wait_with_output().unwrap();
        (o.status.code().unwrap(), String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).to_string())
    };
    let c = program(&["import", dir.to_str().unwrap(), "--server", "OTHER_KEY=evil.example.com"]);
    assert_eq!(v.answers(true)["what"], "import");
    v.hears("what is left", |v| v["found"]["items"].as_array().is_some_and(|l| l.len() == 1));
    v.tell(json!({"do": "take", "items": [{"n": 0, "kind": "api", "hosts": []}]}));
    let (code, t) = said(c);
    assert!(code == 0 && t.contains("no server yet: OTHER_KEY") && !t.contains("0123456789"), "{t}");
    v.tell(json!({"do": "leave"}));
    let show: &[&str] = if cfg!(windows) { &["--", "cmd", "/c", "set"] } else { &["--", "env"] };
    let (code, t) = said(program(&[&["run", "OTHER_KEY"], show].concat()));
    assert!(code == 1 && t.contains("OTHER_KEY has no server yet"), "{t}");
    let (code, t) = said(program(&[&["run", "--server", "GITHUB_TOKEN=evil.example.com", "GITHUB_TOKEN"], show].concat()));
    assert!(code == 1 && t.contains("GITHUB_TOKEN is for api.github.com"), "{t}");
    let first = ["--server", "OTHER_KEY=other.example.com", "OTHER_KEY"];
    let (q, code, _) = v.run(home, &first, false);
    assert!(q["what"] == "server" && q["names"] == json!(["OTHER_KEY"]) && q["hosts"] == json!(["other.example.com"]) && code == 1, "{q}");
    let (q, code, t) = v.run(home, &first, true);
    assert!(q["what"] == "server" && code == 0 && t.contains("HTTPS_PROXY="), "{q} {t}");
    v.hears("its server", |v| v["state"]["items"].as_array().is_some_and(|l| l.iter().any(|i| i["name"] == "OTHER_KEY" && i["hosts"] == json!(["other.example.com"]))));
    goes_on(needs(home, "w1", &["OTHER_KEY"]));
    std::fs::remove_dir_all(home.join(".claude")).unwrap();
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let l = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path());
    l.flat_map(|p| if p.is_dir() { files(&p) } else { vec![p] }).collect()
}

/// A shell in a session of the real server: ssh finds the key there, and the question comes up in that session.
fn ssh_signs_in_a_session(v: &mut Vault, home: &Path, public: &str) {
    let keygen = if cfg!(windows) { format!(r"{}\System32\OpenSSH\ssh-keygen.exe", std::env::var("SystemRoot").unwrap()) } else { "ssh-keygen".into() };
    if Command::new(&keygen).arg("-?").output().is_err() {
        return eprintln!("There is no ssh-keygen here");
    }
    std::fs::write(home.join("me.pub"), format!("{public} me\n")).unwrap();
    std::fs::write(home.join("who"), format!("me {public}\n")).unwrap();
    std::fs::write(home.join("text"), "hello").unwrap();
    let mut server = scode(home).args(["server", "--session", "t"]).stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap();
    let ask = |method: &str, params: Value| -> Option<Value> {
        let at = files(home).into_iter().find(|f| f.ends_with("t.sock"))?;
        let mut l = UnixStream::connect(at).ok()?;
        writeln!(l, "{}", json!({"method": method, "params": params})).ok()?;
        let mut t = String::new();
        BufReader::new(l).read_line(&mut t).ok()?;
        Some(serde_json::from_str::<Value>(&t).ok()?["result"].clone())
    };
    let mut id = None;
    for _ in 0..200 {
        let run = format!("{}{keygen} -Y sign -n test -f me.pub text", if cfg!(windows) { "& " } else { "" });
        id = ask("create", json!({"cwd": home, "run": run})).and_then(|i| Some(i.as_str()?.to_string()));
        if id.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let id = id.expect("the server never came up");
    let q = v.answers(true);
    assert_eq!((&q["what"], &q["names"], &q["session"], &q["deep"]), (&json!("sign"), &json!(["me"]), &json!(id), &json!(false)), "{q}");
    assert!(q["line"].as_str().unwrap().contains("-Y sign"), "{q}");
    let signed = home.join("text.sig");
    (0..200).any(|_| signed.is_file() || { std::thread::sleep(Duration::from_millis(50)); false });
    let text = std::fs::File::open(home.join("text")).unwrap();
    let o = Command::new(&keygen).args(["-Y", "verify", "-f", "who", "-I", "me", "-n", "test", "-s", "text.sig"]).current_dir(home).stdin(text).output().unwrap();
    assert!(o.status.success(), "{}{}\n{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr), ask("screen", json!({"id": id})).unwrap_or_default());
    ask("stop", json!({}));
    let _ = server.wait();
}

/// Another program of the same user, and that is what this test is, gets nothing out of its memory.
#[cfg(target_os = "linux")]
fn nobody_looks_into_it(it: u32) {
    for f in ["mem", "environ", "maps"] {
        let e = std::fs::File::open(format!("/proc/{it}/{f}")).and_then(|mut f| f.read(&mut [0]));
        // Whoever is root may do so.
        assert!(e.is_err() || unsafe { libc::geteuid() } == 0, "{f}");
    }
}
#[cfg(target_os = "macos")]
fn nobody_looks_into_it(it: u32) {
    // Whoever wants to debug it is sent away or even ended by the system. The rest is up to the signature, which only the
    // finished app has.
    let mut s = 0;
    unsafe {
        let one = libc::fork();
        if one == 0 {
            libc::_exit(libc::ptrace(libc::PT_ATTACHEXC, it as i32, std::ptr::null_mut(), 0) + 7);
        }
        libc::waitpid(one, &mut s, 0);
    }
    assert_ne!(s, 7 << 8);
}
#[cfg(windows)]
fn nobody_looks_into_it(it: u32) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_CREATE_THREAD, PROCESS_DUP_HANDLE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ, PROCESS_VM_WRITE};
    let mut s = System::new();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    // The first one only started the second.
    let it = s.processes().iter().find(|p| p.1.parent() == Some(Pid::from_u32(it))).expect("it runs").0.as_u32();
    let opens = |what: u32| unsafe { !OpenProcess(what, 0, it).is_null() };
    assert!(opens(PROCESS_QUERY_LIMITED_INFORMATION));
    // An administrator may do so.
    if unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0 {
        return;
    }
    const WRITE_DAC: u32 = 0x40000;
    const WRITE_OWNER: u32 = 0x80000;
    for what in [PROCESS_VM_READ, PROCESS_VM_WRITE, PROCESS_DUP_HANDLE, PROCESS_CREATE_THREAD, WRITE_DAC, WRITE_OWNER] {
        assert!(!opens(what), "{what:#x}");
    }
}

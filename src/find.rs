//! Finds the keys that lie in files of the user, so that the vault can take them over. Only the process of the vault does
//! this. The window and agents hear the names, the places and the servers, and never a value.

use crate::known;
use crate::safe::{host, Kind};
use crate::secret;
use crate::vault::Text;
use crate::{os, ssh};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A key that lies somewhere.
pub struct Found {
    pub name: String,
    pub value: Text,
    /// Nothing if only the user can say what it is for.
    pub kind: Option<Kind>,
    pub hosts: Vec<String>,
    pub files: Vec<PathBuf>,
    /// Whether it is one that agents are likely to need. The passwords for websites in an export are not.
    pub on: bool,
}

/// Folders with nothing in them that the user wrote.
const SKIP: [&str; 18] = [
    "node_modules", "target", "dist", "build", "vendor", "venv", "env", "site-packages", "__pycache__", "Library", "AppData", "Application Data", "snap", "Pods", "Cache", "Caches", "Trash", "$RECYCLE.BIN",
];
/// What a shell reads at its start. Many keep their keys there.
const SHELLS: [&str; 7] = [".bashrc", ".bash_profile", ".profile", ".zshrc", ".zshenv", ".zprofile", ".envrc"];

/// Whether this is a secret, and what kind. The kind is missing if nobody can know its server from here.
fn what(name: &str, value: &str) -> Option<(Option<Kind>, Vec<String>)> {
    let name = name.to_uppercase();
    let words: Vec<&str> = name.split('_').collect();
    let has = |l: &[&str]| words.iter().any(|w| l.contains(w));
    let ends = |l: &[&str]| words.last().is_some_and(|w| l.iter().any(|e| w.ends_with(e)));
    let low = value.to_lowercase();
    let empty = value.chars().count() < 6
        || ["your", "changeme", "change_me", "change-me", "xxx", "example", "<", "todo", "replace", "insert", "dummy", "..."].iter().any(|p| low.starts_with(p))
        || value.chars().all(|c| value.starts_with(c));
    if empty || has(&["PUBLIC", "PUBLISHABLE"]) {
        return None;
    }
    // An address with a password in it, such as that of a database.
    if value.split_once("://").and_then(|(_, r)| r.split('/').next()?.split_once('@')).is_some_and(|(who, _)| who.split_once(':').is_some_and(|w| !w.1.is_empty())) {
        return Some((Some(Kind::Password), vec![]));
    }
    if let Some(h) = known::owner(value) {
        return Some((Some(Kind::Api), h));
    }
    let password = has(&["PASSWORD", "PASS", "PASSWD", "PASSPHRASE", "PWD"]) && !ends(&["FILE", "PATH", "USER", "NAME", "LENGTH"]);
    let hook = has(&["WEBHOOK"]) && !ends(&["ID", "PORT", "PATH", "HOST", "NAME"]);
    if !password && !hook && !ends(&["KEY", "TOKEN", "SECRET", "PAT", "CREDENTIALS", "DSN"]) {
        return None;
    }
    let number = value.bytes().all(|b| b.is_ascii_digit());
    let path = value.starts_with(['/', '~', '.']) && value.contains('/') || value.get(1..3) == Some(":\\");
    if !password && (number || path) {
        return None;
    }
    let usual = known::usual(&name);
    // A program signs or encrypts with these itself, sends them as the text of a form, or they are whole addresses, so it
    // needs the real one.
    let form = ["CLIENT_SECRET", "TOKEN_SECRET", "APP_SECRET", "CONSUMER_SECRET", "AUTH_SECRET"].iter().any(|e| name.ends_with(e)) || name.ends_with("SHARED_SECRET") && usual.is_none();
    let own = has(&["WEBHOOK", "JWT", "SESSION", "COOKIE", "ENCRYPTION", "SIGNING", "AWS", "S3", "R2", "DSN"]) || value.contains("://");
    if password || own || form || !value.bytes().all(|b| (33..127).contains(&b)) {
        return Some((Some(Kind::Password), vec![]));
    }
    Some((usual.is_some().then_some(Kind::Api), usual.unwrap_or_default()))
}

/// A name that a program can find in its environment.
pub fn as_name(t: &str) -> String {
    let t: String = t.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
    let t = t.split('_').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("_");
    if t.is_empty() { "KEY".into() } else if t.starts_with(|c: char| c.is_ascii_digit()) { format!("_{t}") } else { t }
}

/// The rows of a table with commas, each field without its quotes.
fn table(t: &str) -> Vec<Vec<Text>> {
    let (mut rows, mut row, mut field, mut inside) = (vec![], vec![], Text::default(), false);
    let mut c = t.chars().peekable();
    while let Some(ch) = c.next() {
        match ch {
            '"' if inside && c.peek() == Some(&'"') => {
                c.next();
                field.push('"');
            }
            '"' => inside = !inside,
            ',' if !inside => row.push(std::mem::take(&mut field)),
            '\r' if !inside => {}
            '\n' if !inside => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            ch => field.push(ch),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// The columns of an export that count: the name, the password, and the website.
fn columns(head: &str) -> Option<[Option<usize>; 3]> {
    let l: Vec<String> = head.trim_start_matches('\u{feff}').split(',').map(|c| c.trim().trim_matches('"').to_lowercase()).collect();
    let at = |names: &[&str]| l.iter().position(|c| names.contains(&c.as_str()));
    let password = at(&["password", "login_password"])?;
    let url = at(&["url", "login_uri", "website", "web site", "urls"]);
    let name = at(&["title", "name", "account"]);
    (name.is_some() || url.is_some()).then_some([name, Some(password), url])
}

/// One entry of an export. The website is no more than a hint, because an API mostly has another server.
fn entry(title: &str, value: &str, site: &str, out: &mut Vec<Found>) {
    if value.trim().is_empty() {
        return;
    }
    let site = host(site);
    let name = as_name(if title.trim().is_empty() { site.as_deref().unwrap_or_default() } else { title });
    let words = |l: &[&str]| name.split('_').any(|w| l.contains(&w));
    let (kind, hosts, on) = match what(&name, value) {
        Some((k, h)) => (k, h, true),
        None if words(&["API", "KEY", "TOKEN"]) => (None, vec![], true),
        None => (Some(Kind::Password), vec![], false),
    };
    let hosts = if kind.is_none() { site.into_iter().collect() } else { hosts };
    out.push(Found { name, value: Text::new(value.into()), kind, hosts, files: vec![], on });
}

/// Whether a file is an export of a password manager, by its beginning.
pub fn is_export(p: &Path) -> bool {
    let Some(e) = p.extension().map(|e| e.to_ascii_lowercase()).filter(|e| e == "csv" || e == "json") else { return false };
    let mut b = vec![0; 4096];
    let n = std::fs::File::open(p).and_then(|mut f| f.read(&mut b)).unwrap_or(0);
    let t = String::from_utf8_lossy(&b[..n]);
    if e == "csv" { columns(t.lines().next().unwrap_or_default()).is_some() } else { t.contains("\"encrypted\"") && (t.contains("\"items\"") || t.contains("\"folders\"")) }
}

fn export(t: &str, out: &mut Vec<Found>) {
    if let Ok(v) = serde_json::from_str::<Value>(t) {
        for i in v["items"].as_array().into_iter().flatten() {
            let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
            let title = s(&i["name"]);
            entry(&title, &s(&i["login"]["password"]), &s(&i["login"]["uris"][0]["uri"]), out);
            for f in i["fields"].as_array().into_iter().flatten().filter(|f| f["type"] == 1) {
                entry(&format!("{title} {}", s(&f["name"])), &s(&f["value"]), "", out);
            }
            let key = Text::new(s(&i["sshKey"]["privateKey"]));
            if ssh::public(&key).is_ok() {
                out.push(Found { name: title, value: key, kind: Some(Kind::Ssh), hosts: vec![], files: vec![], on: true });
            }
        }
        return;
    }
    let mut rows = table(t).into_iter();
    let head = rows.next().map(|r| r.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(",")).unwrap_or_default();
    let Some(at) = columns(&head) else { return };
    for r in rows {
        let [title, value, site] = at.map(|i| i.and_then(|i| r.get(i)).map(|f| f.as_str()).unwrap_or_default());
        entry(title, value, site, out);
    }
}

fn is_env(name: &str) -> bool {
    let n = name.to_lowercase();
    (n == ".env" || n.starts_with(".env.") || n.ends_with(".env")) && !["example", "sample", "template", "default", "dist"].iter().any(|w| n.contains(w))
}

/// What is in one file.
fn read(p: &Path, out: &mut Vec<Found>) {
    if !std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() < 10_000_000) {
        return;
    }
    let Ok(t) = std::fs::read_to_string(p).map(Text::new) else { return };
    let mut l = vec![];
    if t.starts_with("-----BEGIN ") {
        if ssh::public(&t).is_ok() {
            l.push(Found { name: p.file_name().map_or(String::new(), |n| n.to_string_lossy().into()), value: t, kind: Some(Kind::Ssh), hosts: vec![], files: vec![], on: true });
        }
    } else if is_export(p) {
        export(&t, &mut l);
    } else {
        let all = secret::all(&t);
        for (name, value) in &all {
            let Some((mut kind, mut hosts)) = what(name, value) else { continue };
            // Whoever could write the address there could read the key as well, so nobody is fooled by it.
            if let Some(h) = known::beside(name, &all).filter(|_| kind.is_none()) {
                (kind, hosts) = (Some(Kind::Api), vec![h]);
            }
            l.push(Found { name: name.clone(), value: value.clone(), kind, hosts, files: vec![], on: true });
        }
    }
    for mut f in l {
        f.value = Text::new(tidy(&f.value).into());
        // The same key can lie in many files, and more than once in one.
        match out.iter_mut().find(|o| o.value == f.value && (o.name == f.name || f.kind == Some(Kind::Ssh))) {
            Some(o) if !o.files.iter().any(|o| o == p) => o.files.push(p.into()),
            Some(_) => {}
            None => {
                f.files.push(p.into());
                out.push(f);
            }
        }
    }
}

/// As the vault keeps it.
pub fn tidy(t: &str) -> &str {
    t.trim_matches(['\r', '\n', ' '])
}

/// Files below a folder that can have keys in them.
fn below(dir: &Path, deep: usize, hidden: bool, until: Instant, out: &mut Vec<PathBuf>) {
    let mut todo = vec![(dir.to_path_buf(), 0)];
    while let Some((dir, d)) = todo.pop() {
        if Instant::now() > until {
            return;
        }
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            // Links are left alone, so nothing is found twice and nobody runs in a circle.
            let Ok(kind) = f.file_type() else { continue };
            if kind.is_dir() {
                if d < deep && name != ".git" && (hidden || !name.starts_with('.')) && !SKIP.contains(&name.as_str()) {
                    todo.push((f.path(), d + 1));
                }
            } else if kind.is_file() && (is_env(&name) || SHELLS.contains(&name.as_str()) || d < 2 && is_export(&f.path())) {
                out.push(f.path());
            }
        }
    }
}

/// Looks at the usual places, or only at those that somebody named.
pub fn all(places: &[PathBuf]) -> Vec<Found> {
    let until = Instant::now() + Duration::from_secs(25);
    let (home, mut files) = (os::home(), vec![]);
    if places.is_empty() {
        files.extend(std::fs::read_dir(home.join(".ssh")).into_iter().flatten().flatten().map(|f| f.path()));
        // Many programs have a folder of their own there.
        for f in std::fs::read_dir(&home).into_iter().flatten().flatten().filter(|f| f.file_name().to_string_lossy().starts_with('.')) {
            let deep = if f.file_name() == ".config" { 2 } else { 0 };
            below(&f.path(), deep, false, until, &mut files);
        }
        below(&home, 6, false, until, &mut files);
    }
    for p in places {
        if p.is_dir() {
            below(p, 8, true, until, &mut files);
        } else {
            files.push(p.clone());
        }
    }
    files.sort();
    files.dedup();
    let mut out = vec![];
    files.iter().for_each(|f| read(f, &mut out));
    out
}

/// Takes what is in the vault out of a file. Everything else in there stays as it is. `kept` says under which name a value
/// lies in the vault. An export has nothing else in it, so all of it goes. False if a value still stands somewhere in there.
pub fn clean(p: &Path, kept: &[(Text, String)]) -> std::io::Result<bool> {
    let p = p.canonicalize()?;
    if is_export(&p) {
        return std::fs::remove_file(p).map(|_| true);
    }
    secret::change(&p, |name, value| {
        let own = &kept.iter().find(|k| *k.0 == *tidy(value))?.1;
        Some(if own == name { format!("# {name} is in the vault of Synagy Code") } else { format!("# {name} is in the vault of Synagy Code, as {own}") })
    })?;
    let t = Text::new(std::fs::read_to_string(&p)?);
    Ok(!kept.iter().any(|k| t.contains(k.0.as_str())))
}

/// Which of these stood in a conversation with an agent, or in what a shell remembers. Whoever reads those has the key.
pub fn seen(l: &[(String, Text)]) -> Vec<String> {
    let l: Vec<_> = l.iter().filter(|k| k.1.len() >= 12).collect();
    if l.is_empty() {
        return vec![];
    }
    let any = Text::new(l.iter().map(|k| regex::escape(&k.1)).collect::<Vec<_>>().join("|"));
    let Ok(any) = regex::bytes::Regex::new(&any) else { return vec![] };
    let most = l.iter().map(|k| k.1.len()).max().unwrap_or(0);
    let (home, until) = (os::home(), Instant::now() + Duration::from_secs(120));
    let mut todo: Vec<PathBuf> = [".claude/projects", ".claude/history.jsonl", ".codex/sessions", ".codex/history.jsonl", ".gemini/tmp", ".gemini/history", ".local/share/opencode", ".bash_history", ".zsh_history", ".local/share/fish/fish_history"].iter().map(|p| home.join(p)).collect();
    let mut hit = vec![false; l.len()];
    let mut b = vec![0; 1 << 20];
    while let Some(p) = todo.pop() {
        if Instant::now() > until || hit.iter().all(|h| *h) {
            break;
        }
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if m.is_dir() {
            todo.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|f| f.path()));
            continue;
        }
        let Some(mut f) = Some(&p).filter(|_| m.is_file()).and_then(|p| std::fs::File::open(p).ok()) else { continue };
        // A key can begin in one part and end in the next.
        let mut old = 0;
        while let Ok(n) = f.read(&mut b[old..]) {
            if n == 0 {
                break;
            }
            let end = old + n;
            for m in any.find_iter(&b[..end]) {
                l.iter().zip(&mut hit).filter(|(k, _)| k.1.as_bytes() == m.as_bytes()).for_each(|(_, h)| *h = true);
            }
            old = end.min(most - 1);
            b.copy_within(end - old..end, 0);
        }
    }
    l.iter().zip(hit).filter(|(_, h)| *h).map(|(k, _)| k.0.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_a_secret_and_where_it_belongs() {
        let api = |h: &str| Some((Some(Kind::Api), vec![h.to_string()]));
        let real = Some((Some(Kind::Password), vec![]));
        assert_eq!(what("MY_KEY", concat!("sk-", "ant-0123456789abcdef")), api("api.anthropic.com"));
        // What the key itself says counts more than its name.
        assert_eq!(what("OPENAI_API_KEY", "sk-or-v1-0123456789abcdef"), api("openrouter.ai"));
        assert_eq!(what("OPENAI_API_KEY", "0123456789abcdef"), api("api.openai.com"));
        assert_eq!(what("SHOP_API_KEY", "0123456789abcdef"), Some((None, vec![])));
        assert_eq!(what("SUBQ_API_KEY", concat!("sk-", "proj-0123456789abcdef")), api("api.subq.ai"));
        assert_eq!(what("ETSY_SHARED_SECRET", "0123456789abcdef"), Some((Some(Kind::Api), vec!["api.etsy.com".into(), "openapi.etsy.com".into()])));
        for (n, v) in [("DB_PASSWORD", "correct horse"), ("DATABASE_URL", "postgres://me:secret@db.example.com/x"), ("STRIPE_WEBHOOK_SECRET", "whsec_0123456789"), ("AWS_SECRET_ACCESS_KEY", "0123456789abcdef"), ("GOOGLE_CLIENT_SECRET", "0123456789abcdef"), ("FORM_TOKEN_SECRET", "0123456789abcdef"), ("DISCORD_WEBHOOK_URL", "https://discord.com/api/webhooks/1/abc")] {
            assert_eq!(what(n, v), real, "{n}");
        }
        for (n, v) in [
            ("OPENAI_API_KEY", "your-key-here"), ("OPENAI_API_KEY", ""), ("API_KEY", "xxxxxxxxxxxx"), ("NEXT_PUBLIC_API_KEY", "0123456789abcdef"), ("PRIVATE_KEY", "/home/me/key.pem"),
            ("DATABASE_URL", "postgres://db.example.com/x"), ("MAX_TOKENS", "200000"), ("TOKEN_LIMIT", "200000"), ("MONKEY_NAME", "capuchin"), ("KEYBOARD", "german-de"), ("AWS_REGION", "eu-central-1"),
        ] {
            assert_eq!(what(n, v), None, "{n}");
        }
        assert_eq!([as_name("OpenAI – API key"), as_name("1Password"), as_name("  ")], ["OPENAI_API_KEY", "_1PASSWORD", "KEY"]);
    }

    #[test]
    fn it_reads_what_password_managers_write() {
        let mut l = vec![];
        export("Title,Url,Username,Password,Notes\n\"OpenAI, API key\",https://platform.openai.com,me,\"sk-\"\"1\n234567\",\nBank,https://bank.example.com,me,hunter22,\nShop API,https://shop.example.com/x,,0123456789,\nEmpty,,,,\n", &mut l);
        let short = |f: &Found| (f.name.clone(), f.value.to_string(), f.kind, f.hosts.join(" "), f.on);
        assert_eq!(l.iter().map(short).collect::<Vec<_>>(), [
            ("OPENAI_API_KEY".into(), "sk-\"1\n234567".into(), Some(Kind::Password), String::new(), true),
            ("BANK".into(), "hunter22".into(), Some(Kind::Password), String::new(), false),
            ("SHOP_API".into(), "0123456789".into(), None, "shop.example.com".into(), true),
        ]);
        l.clear();
        let key = ssh::fresh();
        export(&serde_json::json!({"encrypted": false, "items": [
            {"name": "GitHub", "login": {"password": concat!("ghp", "_0123456789abcdef0123"), "uris": [{"uri": "https://github.com"}]}, "fields": [{"name": "Deploy token", "value": "0123456789abcdef", "type": 1}, {"name": "Hint", "value": "nothing", "type": 0}]},
            {"name": "server", "sshKey": {"privateKey": key.as_str()}},
        ]}).to_string(), &mut l);
        assert_eq!(l.iter().map(|f| (f.name.as_str(), f.kind)).collect::<Vec<_>>(), [("GITHUB", Some(Kind::Api)), ("GITHUB_DEPLOY_TOKEN", Some(Kind::Api)), ("server", Some(Kind::Ssh))]);
        // Whoever exported it encrypted has to do that once more, so there is nothing to find.
        l.clear();
        export("{\"encrypted\": true, \"data\": \"2.abc\"}", &mut l);
        assert!(l.is_empty());
    }

    #[test]
    fn it_finds_them_in_files_and_takes_them_out_again() {
        let dir = std::env::temp_dir().join(format!("scode-find-{}", std::process::id()));
        for d in ["a/node_modules", "b/.hidden", "c"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let put = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        put("a/.env", "# mine\nPORT=3000\nSHOP_API_KEY='0123456789abcdef' # the shop\nexport DB_PASSWORD=\"a \\\"b\\\" c\"\n");
        put("a/.env.example", "SHOP_API_KEY=0123456789abcdef\n");
        put("a/node_modules/.env", "SHOP_API_KEY=0123456789abcdef\n");
        put("b/.env.local", "SHOP_API_KEY=0123456789abcdef\n");
        put("c/.env", "SHOP_API_KEY=another-0123456789\n");
        put("logins.csv", "name,url,username,password\nBank,https://bank.example.com,me,hunter22\n");
        put("other.csv", "a,b\n1,2\n");
        let l = all(std::slice::from_ref(&dir));
        let at = |f: &Found| f.files.iter().map(|p| p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/")).collect::<Vec<_>>().join(" ");
        assert_eq!(l.iter().map(|f| (f.name.as_str(), f.value.as_str(), at(f))).collect::<Vec<_>>(), [
            ("SHOP_API_KEY", "0123456789abcdef", "a/.env b/.env.local".to_string()),
            ("DB_PASSWORD", "a \"b\" c", "a/.env".into()),
            ("SHOP_API_KEY", "another-0123456789", "c/.env".into()),
            ("BANK", "hunter22", "logins.csv".into()),
        ]);

        let kept = [(Text::new("0123456789abcdef".into()), "SHOP".to_string())];
        assert!(clean(&dir.join("a/.env"), &kept).unwrap());
        assert_eq!(std::fs::read_to_string(dir.join("a/.env")).unwrap(), "# mine\nPORT=3000\n# SHOP_API_KEY is in the vault of Synagy Code, as SHOP\nexport DB_PASSWORD=\"a \\\"b\\\" c\"\n");
        put("b/.env.local", "SHOP_API_KEY=0123456789abcdef\n# old: 0123456789abcdef\n");
        assert!(!clean(&dir.join("b/.env.local"), &kept).unwrap());
        assert!(clean(&dir.join("logins.csv"), &kept).unwrap());
        assert!(!dir.join("logins.csv").exists() && dir.join("other.csv").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

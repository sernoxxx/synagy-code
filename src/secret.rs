//! Keys and passwords in a file such as `.env`: each on a line of its own, readable only by its owner.

use crate::os;
use std::io::Write;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

pub fn valid(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn key_of(line: &str) -> Option<&str> {
    let l = line.trim_start();
    let (k, _) = l.strip_prefix("export ").unwrap_or(l).split_once('=')?;
    Some(k.trim()).filter(|k| valid(k))
}

/// The names in the file, and whether each has a value.
pub fn names(file: &Path) -> Vec<(String, bool)> {
    let t = std::fs::read_to_string(file).unwrap_or_default();
    t.lines().filter_map(|l| Some((key_of(l)?.to_string(), !matches!(l.split_once('=')?.1.trim(), "" | "\"\"" | "''")))).collect()
}

/// As it can stand behind the `=`, also for a shell that reads the file.
fn quoted(v: &str) -> String {
    if !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || "_./:+@=~-".contains(c)) {
        return v.into();
    }
    let mut out = String::from("\"");
    for c in v.chars() {
        match c {
            '\\' | '"' | '$' | '`' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out + "\""
}

/// The name and the value on a line. Nothing if it is no such line, or one that only a shell can work out.
fn read(line: &str) -> Option<(&str, Zeroizing<String>)> {
    let (name, v) = (key_of(line)?, line.split_once('=')?.1.trim());
    let mut out = Zeroizing::new(String::new());
    let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''));
    let Some(q) = quote else {
        let v = v.split(" #").next().unwrap_or_default().trim_end();
        let plain = !v.contains(|c: char| c.is_whitespace() || c == '`') && !v.contains("$(") && !v.contains("${");
        out.push_str(v);
        return plain.then_some((name, out));
    };
    let mut c = v[1..].chars();
    loop {
        match c.next()? {
            e if e == q => break,
            '\\' if q == '"' => match c.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                e => out.push(e),
            },
            '`' if q == '"' => return None,
            '$' if q == '"' && c.as_str().starts_with(['(', '{']) => return None,
            e => out.push(e),
        }
    }
    let rest = c.as_str().trim();
    (rest.is_empty() || rest.starts_with('#')).then_some((name, out))
}
/// Whether a value begins here that only ends on a later line, and with what.
fn goes_on(line: &str) -> Option<char> {
    key_of(line)?;
    let v = line.split_once('=')?.1.trim();
    v.chars().next().filter(|q| matches!(q, '"' | '\'') && !v[1..].contains(*q))
}
/// Goes through the lines, and says of each whether it belongs to a value that is longer than a line.
fn lines(t: &str, mut each: impl FnMut(&str, bool)) {
    let mut open = None;
    for l in t.split_inclusive('\n') {
        let inside = open.is_some();
        match open {
            Some(q) if l.contains(q) => open = None,
            Some(_) => {}
            None => open = goes_on(l),
        }
        each(l, inside || open.is_some());
    }
}

/// All names and values in such a file.
pub fn all(t: &str) -> Vec<(String, Zeroizing<String>)> {
    let mut out = vec![];
    lines(t, |l, long| out.extend(read(l).filter(|_| !long).map(|(k, v)| (k.to_string(), v))));
    out
}

/// Puts another line in the place of those for which there is one. The file keeps its rights.
pub fn change(file: &Path, line: impl Fn(&str, &str) -> Option<String>) -> std::io::Result<()> {
    let old = Zeroizing::new(std::fs::read_to_string(file)?);
    let mut out = Zeroizing::new(String::new());
    lines(&old, |l, long| match read(l).filter(|_| !long).and_then(|(k, v)| line(k, &v)) {
        Some(new) => {
            out.push_str(&new);
            out.push_str(&l[l.trim_end_matches(['\r', '\n']).len()..]);
        }
        None => out.push_str(l),
    });
    if out == old {
        return Ok(());
    }
    replace(file, &out, Some(std::fs::metadata(file)?.permissions()))
}

/// Writes the value into the file. Everything else in there stays as it is, and the old file until the new one is whole.
pub fn put(file: &Path, key: &str, value: &str) -> std::io::Result<()> {
    // Behind a link lies the real one.
    let file = file.canonicalize().unwrap_or(file.to_path_buf());
    let old = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let line = format!("{key}={}", quoted(value));
    let mut done = false;
    let mut out = String::new();
    for l in old.lines() {
        if key_of(l) != Some(key) {
            out += l;
        } else if !std::mem::replace(&mut done, true) {
            out += &line;
        } else {
            continue;
        }
        out.push('\n');
    }
    if !done {
        out += &line;
        out.push('\n');
    }
    replace(&file, &out, None)
}

/// The file is always whole: the old one, or the new one.
fn replace(file: &Path, t: &str, rights: Option<std::fs::Permissions>) -> std::io::Result<()> {
    let dir = file.parent().filter(|d| !d.as_os_str().is_empty()).map_or(PathBuf::from("."), PathBuf::from);
    std::fs::create_dir_all(&dir)?;
    let new = dir.join(format!(".{}.{}.new", file.file_name().map_or("env".into(), |n| n.to_string_lossy()), std::process::id()));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let r = o.open(&new).and_then(|mut f| f.write_all(t.as_bytes()).and_then(|_| f.sync_all())).and_then(|_| rights.map_or(Ok(()), |r| std::fs::set_permissions(&new, r))).and_then(|_| std::fs::rename(&new, file));
    if r.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    r
}

/// Keeps the file out of git. Returns the list that it was added to.
pub fn keep_out_of_git(file: &Path) -> Option<PathBuf> {
    let file = file.canonicalize().ok()?;
    let dir = file.parent()?;
    let git = |a: &[&str]| os::command("git").arg("-C").arg(dir).args(a).output().ok();
    let root = git(&["rev-parse", "--show-toplevel"]).filter(|o| o.status.success())?;
    let root = PathBuf::from(String::from_utf8_lossy(&root.stdout).trim_end()).canonicalize().ok()?;
    let name = file.file_name()?.to_str()?;
    // 1 says that it is not ignored, anything else that git cannot tell.
    if git(&["check-ignore", "-q", "--", name])?.status.code() != Some(1) {
        return None;
    }
    let name = file.strip_prefix(&root).ok()?.to_string_lossy().replace('\\', "/");
    let list = root.join(".gitignore");
    let old = std::fs::read_to_string(&list).unwrap_or_default();
    let gap = if old.is_empty() || old.ends_with('\n') { "" } else { "\n" };
    std::fs::write(&list, format!("{old}{gap}/{name}\n")).ok()?;
    Some(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_goes_into_its_file_and_the_rest_stays() {
        let dir = std::env::temp_dir().join(format!("scode-secret-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("keys");
        std::fs::write(&f, "# mine\nA=1\nexport KEY=old\nB=\nKEY=twice").unwrap();
        put(&f, "KEY", "sk-1$x \"y\"\nz").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "# mine\nA=1\nKEY=\"sk-1\\$x \\\"y\\\"\\nz\"\nB=\n");
        put(&f, "NEW", "sk-abc_1").unwrap();
        assert_eq!(names(&f), [("A".into(), true), ("KEY".into(), true), ("B".into(), false), ("NEW".into(), true)]);
        assert!(std::fs::read_to_string(&f).unwrap().ends_with("B=\nNEW=sk-abc_1\n"));
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&f).unwrap().permissions()) & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert!(valid("_A1") && !valid("1A") && !valid("A B") && !valid(""));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn values_are_read_as_they_were_written() {
        for v in ["sk-1$x \"y\"\nz", "plain", "with # in it", "a'b`c\\d"] {
            assert_eq!(read(&format!("KEY={}", quoted(v))).unwrap().1.as_str(), v);
        }
        let one = |l: &str| read(l).map(|(k, v)| format!("{k}:{}", *v));
        assert_eq!(one(" export A = 'x y' # mine").as_deref(), Some("A:x y"));
        assert_eq!(one("A=x#y # mine").as_deref(), Some("A:x#y"));
        for bad in ["# A=1", "A=$(pass show a)", "A=\"${B}c\"", "A=1; export B=2", "A=\"x", "A='x' y"] {
            assert_eq!(one(bad), None, "{bad}");
        }
        // What stands inside of a longer value is no line of its own.
        let l = all("A=1\nPEM=\"-----BEGIN\nB=2\n-----END\"\r\nC=3\n");
        assert_eq!(l.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["A", "C"]);
    }
}

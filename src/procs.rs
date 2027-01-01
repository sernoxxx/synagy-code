//! The processes of this computer: who started them, when, with which words, and which of them stands in front in a
//! terminal.

use std::collections::HashMap;

pub struct Proc {
    pub parent: i32,
    /// Seconds after the start of the computer. Outside of Linux, seconds since 1970.
    pub start: f64,
    /// Those that belong together in a terminal. Windows knows no such groups.
    #[cfg_attr(windows, allow(dead_code))]
    pub group: i32,
}

pub use list::{args, cwd, env, table, uptime};

/// Everything that a terminal has in front, the one that was started first at the beginning. `shell` is what the
/// terminal was opened with, and `group` what the system says is in front.
pub fn front(shell: i32, group: Option<i32>, all: &HashMap<i32, Proc>) -> Vec<i32> {
    let mut l: Vec<i32> = if cfg!(windows) {
        let (mut l, mut todo) = (vec![], vec![shell]);
        while let Some(p) = todo.pop() {
            let below = all.iter().filter(|c| c.1.parent == p && *c.0 != p).map(|c| *c.0);
            let from = l.len();
            l.extend(below);
            todo.extend_from_slice(&l[from..]);
        }
        l
    } else {
        let group = group.unwrap_or(shell);
        all.iter().filter(|p| p.1.group == group).map(|p| *p.0).collect()
    };
    let start = |p: &i32| all.get(p).map_or(0.0, |p| p.start);
    // The head of a group has its number.
    l.sort_by(|a, b| (Some(*b) == group).cmp(&(Some(*a) == group)).then(start(a).total_cmp(&start(b))).then(a.cmp(b)));
    if l.is_empty() {
        l.push(shell);
    }
    l
}

#[cfg(target_os = "linux")]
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
        (f.first()? != &"Z").then_some(Proc { parent: f.get(1)?.parse().ok()?, group: f.get(2)?.parse().ok()?, start: f.get(19)?.parse::<f64>().ok()? / 100.0 })
    }

    pub fn args(pid: i32) -> Vec<String> {
        let b = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        b.split(|c| *c == 0).map(|a| String::from_utf8_lossy(a).into_owned()).collect()
    }

    /// One of its variables, as it was started with.
    pub fn env(pid: i32, name: &str) -> Option<String> {
        let b = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
        b.split(|c| *c == 0).find_map(|e| Some(String::from_utf8_lossy(e.strip_prefix(name.as_bytes())?.strip_prefix(b"=")?).into_owned()))
    }

    pub fn cwd(pid: i32) -> Option<String> {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok().map(|p| p.to_string_lossy().into())
    }
}
#[cfg(not(target_os = "linux"))]
mod list {
    use super::{HashMap, Proc};
    use std::sync::Mutex;
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

    static ALL: Mutex<Option<System>> = Mutex::new(None);

    /// Here all times count from 1970.
    pub fn uptime() -> f64 {
        std::time::UNIX_EPOCH.elapsed().map_or(0.0, |d| d.as_secs_f64())
    }

    /// Also remembers the words of each one for `args`.
    pub fn table() -> HashMap<i32, Proc> {
        let mut all = ALL.lock().unwrap();
        let s = all.get_or_insert_with(System::new);
        s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet));
        #[cfg(unix)]
        let group = |pid: i32| unsafe { libc::getpgid(pid) };
        #[cfg(windows)]
        let group = |_| 0;
        s.processes().iter().map(|(pid, p)| (pid.as_u32() as i32, p)).map(|(pid, p)| (pid, Proc { parent: p.parent().map_or(0, |p| p.as_u32() as i32), start: p.start_time() as f64, group: group(pid) })).collect()
    }

    pub fn args(pid: i32) -> Vec<String> {
        let mut all = ALL.lock().unwrap();
        let s = all.get_or_insert_with(System::new);
        // A program may have taken the place of another one in the same process.
        s.refresh_processes_specifics(ProcessesToUpdate::Some(&[Pid::from_u32(pid as u32)]), false, ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always));
        s.process(Pid::from_u32(pid as u32)).map_or(vec![], |p| p.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect())
    }

    /// macOS keeps those of its own programs to itself.
    pub fn env(pid: i32, name: &str) -> Option<String> {
        let mut all = ALL.lock().unwrap();
        let s = all.get_or_insert_with(System::new);
        let pid = Pid::from_u32(pid as u32);
        s.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), false, ProcessRefreshKind::nothing().with_environ(UpdateKind::Always));
        s.process(pid)?.environ().iter().find_map(|e| Some(e.to_str()?.strip_prefix(name)?.strip_prefix('=')?.to_string()))
    }

    pub fn cwd(pid: i32) -> Option<String> {
        let mut all = ALL.lock().unwrap();
        let s = all.get_or_insert_with(System::new);
        let pid = Pid::from_u32(pid as u32);
        s.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), false, ProcessRefreshKind::nothing().with_cwd(UpdateKind::Always));
        s.process(pid)?.cwd().map(|p| p.to_string_lossy().trim_end_matches('\\').to_string()).filter(|p| !p.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn reads_a_line_of_the_list() {
        let p = list::stat("42 (a b) c) S 7 40 42 0 -1 0 0 0 0 0 1 2 0 0 20 0 1 0 12345 0 0").unwrap();
        assert_eq!((p.parent, p.group, p.start), (7, 40, 123.45));
        assert!(list::stat("42 (gone) Z 7 40 42 0 -1 0 0 0 0 0 1 2 0 0 20 0 1 0 12345 0 0").is_none());
    }

    #[test]
    fn finds_this_program_itself() {
        let me = std::process::id() as i32;
        let all = table();
        assert!(all.contains_key(&me) && all[&me].start > 0.0 && all[&me].start <= uptime() + 1.0);
        assert!(args(me)[0].contains("scode"));
        let here = std::env::current_dir().unwrap();
        assert_eq!(cwd(me).map(std::path::PathBuf::from).and_then(|p| p.canonicalize().ok()), here.canonicalize().ok());
    }

    #[test]
    fn the_head_of_the_group_comes_first() {
        let p = |parent, group, start| Proc { parent, group, start };
        let all = HashMap::from([(10, p(1, 10, 1.0)), (21, p(20, 20, 5.0)), (20, p(10, 20, 5.0)), (22, p(20, 20, 6.0))]);
        assert_eq!(front(10, Some(20), &all), [20, 21, 22]);
        assert_eq!(front(99, Some(98), &all), [99]);
    }
}

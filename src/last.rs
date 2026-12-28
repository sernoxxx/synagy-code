//! What was picked last with an agent, in any session. New sessions start with it, because not every agent keeps it:
//! Claude Code forgets the highest effort and Ultracode, Codex and Hermes forget all that is picked with a command.
//! Antigravity and OpenCode keep everything themselves.

use crate::config;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Last {
    /// The id of the model. Claude Code keeps that itself, so it stays empty there.
    pub model: String,
    pub effort: String,
    /// Claude Code works with several agents on every task.
    pub ultra: bool,
    /// When it was picked, if the agent says so. It is written in a way that sorts by itself.
    pub at: String,
}

type All = BTreeMap<String, Last>;

fn file() -> PathBuf {
    config::state().join("picks.json")
}
fn load(p: &Path) -> All {
    std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Remembers a pick, unless a later one is known. An old conversation tells of its picks again when it is opened.
fn put(all: &mut All, agent: &str, p: Last) -> bool {
    let new = all.get(agent).is_none_or(|o| *o != p && (p.at.is_empty() || p.at > o.at));
    if new {
        all.insert(agent.into(), p);
    }
    new
}
pub fn save(agent: &str, p: Last) {
    let mut all = load(&file());
    if put(&mut all, agent, p) {
        config::write(&file(), &serde_json::to_string_pretty(&all).unwrap_or_default());
    }
}

/// What the command of a new session gets in addition.
pub fn start(agent: &str) -> String {
    load(&file()).get(agent).map_or(String::new(), |p| flags(agent, p))
}

/// The words that start an agent with this pick.
pub fn flags(agent: &str, p: &Last) -> String {
    // It goes through a shell, so only what needs no quotes gets in.
    let plain = |t: &str| t.starts_with(|c: char| c.is_ascii_alphanumeric()) && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/".contains(c));
    let with = |word: &str, t: &str| plain(t).then(|| format!("{word}{t}"));
    let l = match agent {
        "claude" => [with("--effort ", &p.effort), p.ultra.then(ultra).flatten()],
        "codex" => [with("-m ", &p.model), with("-c model_reasoning_effort=", &p.effort)],
        "hermes" => [with("-m ", &p.model), with("--reasoning ", &p.effort)],
        _ => [None, None],
    };
    l.into_iter().flatten().collect::<Vec<_>>().join(" ")
}

/// Ultracode is a setting and has no word of its own. It stands in a file, because each shell treats quotes in its own way.
fn ultra() -> Option<String> {
    let p = config::state().join("ultracode.json");
    if !p.is_file() {
        config::write(&p, "{\"ultracode\": true}\n");
    }
    let t = p.to_str().filter(|t| p.is_file() && !t.contains('\''))?;
    Some(format!("--settings '{t}'"))
}

/// Whether a program was started with Ultracode on.
pub fn is_ultra(args: &[String]) -> bool {
    let on = |t: &str| serde_json::from_str::<serde_json::Value>(t).is_ok_and(|v| v["ultracode"] == true);
    value(args, "--settings").is_some_and(|v| on(&v) || std::fs::read_to_string(&v).is_ok_and(|t| on(&t)))
}

/// What stands behind a word in a command: `--effort max` or `--effort=max`.
pub fn value(args: &[String], word: &str) -> Option<String> {
    args.iter().enumerate().find_map(|(i, a)| match a.strip_prefix(word)? {
        "" => args.get(i + 1).cloned(),
        r => r.strip_prefix('=').map(String::from),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(model: &str, effort: &str, at: &str) -> Last {
        Last { model: model.into(), effort: effort.into(), at: at.into(), ..Default::default() }
    }

    #[test]
    fn the_latest_pick_counts() {
        let mut all = All::new();
        assert!(put(&mut all, "claude", pick("", "max", "2026-12-28T10:00:00.000Z")));
        assert!(!put(&mut all, "claude", pick("", "low", "2026-12-27T10:00:00.000Z")));
        assert!(!put(&mut all, "claude", pick("", "max", "2026-12-28T10:00:00.000Z")));
        assert_eq!(all["claude"].effort, "max");
        assert!(put(&mut all, "claude", pick("", "high", "2026-12-28T11:00:00.000Z")));
        assert!(put(&mut all, "codex", pick("a", "low", "")) && put(&mut all, "codex", pick("b", "low", "")));
        assert_eq!((all["claude"].effort.as_str(), all["codex"].model.as_str()), ("high", "b"));
        let back: All = serde_json::from_str(&serde_json::to_string(&all).unwrap()).unwrap();
        assert_eq!(back, all);
    }

    #[test]
    fn each_agent_has_its_own_words() {
        assert_eq!(flags("claude", &pick("", "max", "")), "--effort max");
        assert_eq!(flags("codex", &pick("gpt-6-luna", "ultra", "")), "-m gpt-6-luna -c model_reasoning_effort=ultra");
        assert_eq!(flags("hermes", &pick("openai/gpt-6-luna:free", "", "")), "-m openai/gpt-6-luna:free");
        assert_eq!(flags("agy", &pick("a", "low", "")), "");
        // Nothing gets into the shell that means something there.
        assert_eq!(flags("codex", &pick("x; rm -rf /", "$(ls)", "")), "");
        assert_eq!(flags("hermes", &pick("--yolo", "a b", "")), "");
    }

    #[test]
    fn reads_what_a_program_was_started_with() {
        let args = |t: &str| t.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(value(&args("claude --effort max --x"), "--effort").as_deref(), Some("max"));
        assert_eq!(value(&args("claude --effort=low"), "--effort").as_deref(), Some("low"));
        assert_eq!(value(&args("claude --effort"), "--effort"), None);
        assert_eq!(value(&args("claude --efforts x"), "--effort"), None);
        assert!(is_ultra(&args("claude --settings {\"ultracode\":true}")));
        assert!(!is_ultra(&args("claude --settings {\"ultracode\":false}")) && !is_ultra(&args("claude --settings /no/such.json")) && !is_ultra(&args("claude")));
    }
}

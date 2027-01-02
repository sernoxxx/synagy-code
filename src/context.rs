//! How full the memory of an agent is: what the conversation takes up, and how much fits before the agent sums it up.

use crate::models;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Full {
    pub used: u64,
    pub of: u64,
}

impl Full {
    pub fn percent(&self) -> u32 {
        (self.used * 100 / self.of.max(1)).min(100) as u32
    }
    /// "248k / 400k", if the agent tells more than a share.
    pub fn tokens(&self) -> Option<String> {
        let short = |n: u64| if n >= 1_000_000 { format!("{}M", (n as f64 / 100_000.0).round() / 10.0) } else { format!("{}k", (n + 500) / 1000) };
        (self.of > 100).then(|| format!("{} / {}", short(self.used), short(self.of)))
    }
}

/// Claude Code writes down how much it used, but not how much fits. That follows from the model and the settings.
pub fn claude(used: u64, model: &str, set: &Value) -> Full {
    let var = |k: &str| set["env"][k].as_str().map(String::from).or_else(|| std::env::var(k).ok()).filter(|v| !v.is_empty());
    let mut words = model.split(' ');
    let from = match words.next().unwrap_or("") {
        "Opus" => 4.7,
        "Sonnet" | "Haiku" => 5.0,
        _ => 0.0,
    };
    let large = words.next().and_then(|v| v.parse::<f32>().ok()).is_none_or(|v| v >= from);
    let held = var("CLAUDE_CODE_DISABLE_1M_CONTEXT").is_some_and(|v| v != "0" && v != "false");
    // Older models reach a million tokens too, if that was asked for.
    let most = if (large && !held) || used > 210_000 { 1_000_000 } else { 200_000 };
    if set["autoCompactEnabled"] == false {
        return Full { used, of: most };
    }
    let own = set["modelSettings"].as_object().and_then(|o| o.iter().rev().find(|(k, _)| models::title(k) == model).and_then(|(_, v)| v["autoCompactWindow"].as_u64()));
    let wish = var("CLAUDE_CODE_AUTO_COMPACT_WINDOW").and_then(|v| tokens(&v)).or(own).or(set["autoCompactWindow"].as_u64());
    Full { used, of: wish.unwrap_or(400_000).clamp(100_000, most) }
}

/// "200000", "400k" or "1M".
fn tokens(t: &str) -> Option<u64> {
    let t = t.trim().to_lowercase();
    let (n, by) = match t.strip_suffix('k') {
        Some(n) => (n, 1000.0),
        None => t.strip_suffix('m').map_or((t.as_str(), 1.0), |n| (n, 1_000_000.0)),
    };
    n.parse::<f64>().ok().filter(|n| *n > 0.0).map(|n| (n * by) as u64)
}

/// What one answer of Claude took up: everything that was read, and what was written.
pub fn of_answer(usage: &Value) -> u64 {
    ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"].iter().filter_map(|k| usage[*k].as_u64()).sum()
}

/// Codex keeps the record of its conversation open, and counts in it.
#[derive(Default)]
pub struct Codex {
    pub file: Option<PathBuf>,
    size: u64,
    last: Option<Full>,
}

impl Codex {
    /// `file` is called when the record is not known yet, or is not there any more.
    pub fn look(&mut self, file: impl FnOnce() -> Option<PathBuf>) -> Option<Full> {
        let size = |p: &Path| std::fs::metadata(p).ok().map(|m| m.len());
        let now = self.file.as_deref().and_then(size);
        // A conversation that stands still may have been left for a new one.
        if now.is_none_or(|n| n == self.size) {
            let new = file();
            if new.is_some() && new != self.file {
                *self = Self { file: new, ..Self::default() };
            }
        }
        let (path, now) = (self.file.as_deref()?, self.file.as_deref().and_then(size)?);
        if now != self.size {
            self.size = now;
            let mut f = std::fs::File::open(path).ok()?;
            f.seek(SeekFrom::Start(now.saturating_sub(1 << 20))).ok()?;
            let mut b = vec![];
            f.take(1 << 20).read_to_end(&mut b).ok()?;
            self.last = counted(&String::from_utf8_lossy(&b)).or(self.last);
        }
        self.last
    }
}

fn counted(t: &str) -> Option<Full> {
    t.lines().rev().filter(|l| l.contains("\"token_count\"")).find_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        let i = &v["payload"]["info"];
        Some(Full { used: i["last_token_usage"]["total_tokens"].as_u64()?, of: i["model_context_window"].as_u64().filter(|n| *n > 0)? })
    })
}

/// The record that one of these processes has open.
#[cfg(target_os = "linux")]
pub fn record(pids: &[i32]) -> Option<PathBuf> {
    let is = |p: &Path| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("rollout-")) && p.extension().is_some_and(|e| e == "jsonl");
    pids.iter().filter_map(|p| std::fs::read_dir(format!("/proc/{p}/fd")).ok()).flat_map(|d| d.flatten()).filter_map(|e| std::fs::read_link(e.path()).ok()).find(|p| is(p))
}
#[cfg(not(target_os = "linux"))]
pub fn record(_: &[i32]) -> Option<PathBuf> {
    None
}

/// Grok has it in the line at the top: "~/app      27k / 256k │ [Dashboard]".
pub fn grok(t: &str) -> Option<Full> {
    let line = t.lines().find(|l| !l.trim().is_empty())?;
    line.split('│').find_map(|p| {
        let (a, of) = p.trim_end().rsplit_once(" / ")?;
        let used = a.rsplit(' ').next().filter(|u| *u != "0")?;
        Some(Full { used: tokens(used)?, of: tokens(of)? })
    })
}

/// Some agents say at the foot of their screen how much is left: "73% context left".
pub fn on_screen(t: &str) -> Option<Full> {
    let rows: Vec<&str> = t.lines().filter(|l| !l.trim().is_empty()).collect();
    rows.iter().rev().take(6).find_map(|l| {
        let l = l.to_lowercase();
        let (at, left) = [("% context left", true), ("% of context left", true), ("% context used", false), ("% context", false)].iter().find_map(|(w, left)| Some((l.find(w)?, *left)))?;
        let n: String = l[..at].chars().rev().take_while(char::is_ascii_digit).collect();
        let n = n.chars().rev().collect::<String>().parse::<u64>().ok().filter(|n| *n <= 100)?;
        Some(Full { used: if left { 100 - n } else { n }, of: 100 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn grok_counts_at_the_top() {
        let full = |t: &str| grok(&format!("\n  ~/app          {t} │ [Dashboard]\n\n  ❯ 1 / 2\n"));
        assert_eq!(full("27k / 256k"), Some(Full { used: 27_000, of: 256_000 }));
        assert_eq!(full("1.2M / 2.0M"), Some(Full { used: 1_200_000, of: 2_000_000 }));
        // Before the first answer there is nothing to tell, and a folder is no number.
        assert_eq!((full("0 / 256k"), grok("  ~/a / b\n  27k / 256k"), grok("")), (None, None, None));
    }

    #[test]
    fn claude_sums_up_where_its_settings_say() {
        let none = json!({});
        assert_eq!(claude(248_000, "Opus 5.6", &none), Full { used: 248_000, of: 400_000 });
        assert_eq!(claude(50_000, "Sonnet 4.6", &none).of, 200_000);
        assert_eq!(claude(50_000, "Haiku 4.5", &none).of, 200_000);
        assert_eq!(claude(50_000, "Haiku 5.5", &none).of, 400_000);
        assert_eq!(claude(300_000, "Opus 4.6", &none).of, 400_000);
        assert_eq!(claude(1, "Fable 5.2", &json!({"autoCompactEnabled": false})).of, 1_000_000);
        let set = json!({"autoCompactWindow": 200000, "modelSettings": {"claude-opus-5-6": {"autoCompactWindow": 600000}}});
        assert_eq!((claude(1, "Opus 5.6", &set).of, claude(1, "Sonnet 5.6", &set).of), (600_000, 200_000));
        assert_eq!(claude(1, "Opus 5.6", &json!({"env": {"CLAUDE_CODE_DISABLE_1M_CONTEXT": "1"}})).of, 200_000);
        assert_eq!(claude(1, "Opus 5.6", &json!({"env": {"CLAUDE_CODE_AUTO_COMPACT_WINDOW": "1M"}})).of, 1_000_000);
    }

    #[test]
    fn says_it_in_short() {
        let f = Full { used: 247_600, of: 400_000 };
        assert_eq!((f.percent(), f.tokens().as_deref()), (61, Some("248k / 400k")));
        assert_eq!(Full { used: 1_200_000, of: 1_000_000 }.percent(), 100);
        assert_eq!(Full { used: 27, of: 100 }.tokens(), None);
        assert_eq!(of_answer(&json!({"input_tokens": 2, "cache_read_input_tokens": 100, "cache_creation_input_tokens": null, "output_tokens": 5})), 107);
    }

    #[test]
    fn codex_counts_itself() {
        let line = |n: u64| json!({"type": "event_msg", "payload": {"type": "token_count", "info": {"last_token_usage": {"total_tokens": n}, "model_context_window": 258400}}}).to_string();
        let t = format!("half a line}}\n{}\n{}\n{}", line(5), line(26133), r#"{"payload":{"type":"token_count","info":null}}"#);
        assert_eq!(counted(&t), Some(Full { used: 26133, of: 258400 }));
        assert_eq!(on_screen("text\n\n  gpt high · 73% context left\n"), Some(Full { used: 27, of: 100 }));
        assert_eq!(on_screen("100% done\n> "), None);
    }
}

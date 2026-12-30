//! Which agent runs in a session, and whether it works, waits for an answer or is idle. What the screens of the agents
//! look like stands in `assets/agents`, one file for each. Those files come from herdr (Apache 2.0, see the licence
//! beside them).

use crate::host::Status;
use regex::Regex;
use serde::Deserialize;
use std::sync::OnceLock;

/// Every agent: its name, the words its program goes by, and what is known about its screen.
const KNOWN: [(&str, &[&str], &str); 34] = [
    ("claude", &["claude", "claude-code"], include_str!("../assets/agents/claude.toml")),
    ("codex", &["codex"], include_str!("../assets/agents/codex.toml")),
    ("agy", &["agy", "antigravity", "antigravity-cli"], include_str!("../assets/agents/antigravity.toml")),
    ("gemini", &["gemini", "gemini-cli"], include_str!("../assets/agents/gemini.toml")),
    ("opencode", &["opencode", "opencode2", "open-code"], include_str!("../assets/agents/opencode.toml")),
    ("cursor", &["cursor-agent"], include_str!("../assets/agents/cursor.toml")),
    ("copilot", &["copilot", "github-copilot", "ghcs"], include_str!("../assets/agents/github-copilot.toml")),
    ("amp", &["amp", "amp-local"], include_str!("../assets/agents/amp.toml")),
    ("cline", &["cline", ".cline"], include_str!("../assets/agents/cline.toml")),
    ("devin", &["devin", "devin-cli"], include_str!("../assets/agents/devin.toml")),
    ("droid", &["droid"], include_str!("../assets/agents/droid.toml")),
    ("grok", &["grok", "grok-build"], include_str!("../assets/agents/grok.toml")),
    ("hermes", &["hermes", "hermes-agent"], include_str!("../assets/agents/hermes.toml")),
    ("kilo", &["kilo", "kilo-code"], include_str!("../assets/agents/kilo.toml")),
    ("kimi", &["kimi", "kimi-code"], include_str!("../assets/agents/kimi.toml")),
    ("kiro", &["kiro", "kiro-cli"], include_str!("../assets/agents/kiro.toml")),
    ("letta", &["letta", "letta-code"], include_str!("../assets/agents/letta.toml")),
    ("maki", &["maki"], include_str!("../assets/agents/maki.toml")),
    ("mastracode", &["mastracode", "mastra-code"], ""),
    ("muse", &["muse", "muse-code", "muse-cli"], include_str!("../assets/agents/muse.toml")),
    ("omp", &["omp"], ""),
    ("pi", &["pi"], include_str!("../assets/agents/pi.toml")),
    ("qodercli", &["qodercli", "qoderclicn", "qoder"], include_str!("../assets/agents/qodercli.toml")),
    ("qwen", &["qwen", "qwen-code"], include_str!("../assets/agents/qwen.toml")),
    // Of these nobody has written down the screen yet: they work as long as it changes.
    ("aider", &["aider"], ""),
    ("auggie", &["auggie"], ""),
    ("codebuddy", &["codebuddy", "cbc", "codebuddy-code"], ""),
    ("command-code", &["command-code", "commandcode", "cmdc"], ""),
    ("continue", &["cn"], ""),
    ("crush", &["crush"], ""),
    ("goose", &["goose"], ""),
    ("junie", &["junie"], ""),
    ("openhands", &["openhands"], ""),
    ("vibe", &["vibe"], ""),
];

/// Programs that run others: what counts is the file they were given.
const RUNNERS: [&str; 9] = ["node", "bun", "deno", "sh", "bash", "zsh", "fish", "cmd", "powershell"];
/// Agents whose file has a name that says nothing, by the package they lie in.
const PACKAGES: [(&str, &str); 10] = [
    ("@oh-my-pi/pi-coding-agent/", "omp"),
    ("/pi-coding-agent/", "pi"),
    ("@moonshot-ai/kimi-code/", "kimi"),
    ("@qwen-code/qwen-code/", "qwen"),
    ("/mastracode/", "mastracode"),
    ("@letta-ai/letta-code/", "letta"),
    ("@google/gemini-cli/", "gemini"),
    ("@augmentcode/auggie/", "auggie"),
    ("@jetbrains/junie", "junie"),
    ("/command-code/", "command-code"),
];

fn plain(word: &str) -> String {
    let w = word.trim_matches(['"', '\'']).rsplit(['/', '\\']).next().unwrap_or(word).trim_start_matches('-').to_lowercase();
    [".exe", ".cmd", ".bat", ".ps1", ".mjs", ".js"].iter().find_map(|e| w.strip_suffix(e)).unwrap_or(&w).to_string()
}
fn by_word(word: &str) -> Option<&'static str> {
    let w = plain(word);
    // Muse starts a file with its version in the name.
    let muse = || w.strip_prefix("muse-bin-").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())).then_some("muse");
    KNOWN.iter().find(|k| k.1.contains(&w.as_str())).map(|k| k.0).or_else(muse)
}
fn by_path(word: &str) -> Option<&'static str> {
    if let Some(a) = by_word(word) {
        return Some(a);
    }
    let p = word.replace('\\', "/");
    if let Some(a) = PACKAGES.iter().find(|k| p.contains(k.0)) {
        return Some(a.1);
    }
    // A link in PATH may have another name than the file behind it.
    if !p.contains('/') {
        return None;
    }
    std::fs::canonicalize(word).ok().and_then(|f| by_word(f.file_name()?.to_str()?))
}

/// The agent that was started with these words.
pub fn named(args: &[String]) -> Option<&'static str> {
    let first = args.first()?;
    let name = plain(first);
    let python = name.strip_prefix("python").is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.'));
    if !python && !RUNNERS.contains(&name.as_str()) && name != "pwsh" {
        return by_path(first);
    }
    let mut rest = args[1..].iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            // The program itself follows, not a file. Windows hands over whole lines that way.
            "-e" | "--eval" | "-p" | "--print" => return None,
            // Hermes brings its start along as a program text.
            "-c" if python && rest.next().is_some_and(|t| t.contains("from hermes_cli.main import main")) => return Some("hermes"),
            "-c" if name != "cmd" && name != "pwsh" && name != "powershell" => return None,
            "-m" if python => return rest.next().and_then(|m| by_word(m)),
            _ if a.starts_with('-') || name == "cmd" && a.starts_with('/') => {}
            _ => return by_path(a.split_whitespace().next()?),
        }
    }
    None
}

// ── What the screen says ──

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
enum State {
    Idle,
    Working,
    Blocked,
    Unknown,
}

/// What has to be there. All of it, except for `any`, where one is enough, and `not`, where none may be.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Gate {
    all: Vec<Gate>,
    any: Vec<Gate>,
    not: Vec<Gate>,
    contains: Vec<String>,
    regex: Vec<String>,
    line_regex: Vec<String>,
}

#[derive(Deserialize)]
struct Rule {
    state: Option<State>,
    #[serde(default)]
    priority: i32,
    #[serde(default)]
    region: String,
    #[serde(default)]
    visible_idle: bool,
    /// The agent shows something else for a moment, so what was known still counts.
    #[serde(default)]
    skip_state_update: bool,
    #[serde(flatten)]
    gate: Gate,
}
#[derive(Deserialize)]
struct File {
    #[serde(default)]
    rules: Vec<Rule>,
}

struct Ready {
    all: Vec<Ready>,
    any: Vec<Ready>,
    not: Vec<Ready>,
    contains: Vec<String>,
    regex: Vec<Regex>,
    lines: Vec<Regex>,
}
struct Known {
    agent: &'static str,
    /// The weightiest first.
    rules: Vec<(Rule, Ready)>,
}

fn ready(g: &Gate) -> Result<Ready, regex::Error> {
    let list = |l: &[Gate]| l.iter().map(ready).collect::<Result<Vec<_>, _>>();
    let regex = |l: &[String]| l.iter().map(|r| Regex::new(r)).collect::<Result<Vec<_>, _>>();
    Ok(Ready { all: list(&g.all)?, any: list(&g.any)?, not: list(&g.not)?, contains: g.contains.iter().map(|c| c.to_lowercase()).collect(), regex: regex(&g.regex)?, lines: regex(&g.line_regex)? })
}
fn read(text: &str) -> Result<Vec<(Rule, Ready)>, String> {
    let f: File = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut l = f.rules.into_iter().map(|r| ready(&r.gate).map(|g| (r, g))).collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    l.sort_by_key(|r| -r.0.priority);
    Ok(l)
}
fn known() -> &'static [Known] {
    static K: OnceLock<Vec<Known>> = OnceLock::new();
    K.get_or_init(|| KNOWN.iter().map(|k| Known { agent: k.0, rules: read(k.2).unwrap_or_default() }).collect())
}

impl Ready {
    fn fits(&self, t: &str, low: &str) -> bool {
        self.contains.iter().all(|c| low.contains(c.as_str()))
            && self.regex.iter().all(|r| r.is_match(t))
            && self.lines.iter().all(|r| t.lines().any(|l| r.is_match(l)))
            && self.all.iter().all(|g| g.fits(t, low))
            && (self.any.is_empty() || self.any.iter().any(|g| g.fits(t, low)))
            && !self.not.iter().any(|g| g.fits(t, low))
    }
}

/// What an agent shows: the text of its screen, the title it gave its terminal, and the progress it reported there.
pub struct Shown<'a> {
    pub screen: &'a str,
    pub title: &'a str,
    pub progress: &'a str,
}

/// What an agent does. The second value says that it shows this clearly, instead of only showing nothing else.
/// None if its screen tells nothing right now, or if nobody has written down what it looks like.
pub fn state(agent: &str, s: &Shown) -> Option<(Status, bool)> {
    let k = known().iter().find(|k| k.agent == agent && !k.rules.is_empty())?;
    let hit = k.rules.iter().find(|(r, g)| {
        let t = part(s, &r.region);
        g.fits(t, &t.to_lowercase())
    });
    let Some((r, _)) = hit else { return Some((Status::Idle, false)) };
    match r.state {
        _ if r.skip_state_update => None,
        Some(State::Working) => Some((Status::Working, true)),
        Some(State::Blocked) => Some((Status::Blocked, true)),
        Some(State::Idle) => Some((Status::Idle, r.visible_idle)),
        Some(State::Unknown) | None => None,
    }
}

/// Whether somebody has written down what the screen of this agent looks like.
pub fn read_from_screen(agent: &str) -> bool {
    known().iter().any(|k| k.agent == agent && !k.rules.is_empty())
}

/// The part of the screen that a rule looks at.
fn part<'a>(s: &Shown<'a>, name: &str) -> &'a str {
    let t = s.screen;
    // Where each line begins, and its text.
    let lines: Vec<(usize, &str)> = t.split('\n').map(|l| (l.as_ptr() as usize - t.as_ptr() as usize, l)).collect();
    let from = |i: usize| lines.get(i).map_or("", |l| &t[l.0..]);
    let to = |i: usize| lines.get(i).map_or(t, |l| &t[..l.0]);
    let full = |l: &&(usize, &str)| !l.1.trim().is_empty();
    let count = |what: &str| name.strip_prefix(what)?.strip_prefix('(')?.strip_suffix(')')?.parse::<usize>().ok();
    // Codex: its prompt, unless an answer stands below it already.
    let prompt = || lines.iter().rposition(|l| l.1 == "›" || l.1.starts_with("› "));
    let current = || prompt().filter(|i| !lines[i + 1..].iter().any(|l| l.1.starts_with(['•', '■', '✗', '✓'])));
    // Claude Code: the upper one of the two lines around its text field.
    let boxed = || lines.iter().enumerate().rev().filter(|l| rule(l.1 .1)).nth(1).map(|l| l.0);
    match name {
        "osc_title" => s.title,
        "osc_progress" => s.progress,
        "after_last_prompt_marker" => prompt().map_or(t, |i| from(i + 1)),
        "before_current_prompt_marker" => current().map_or(t, to),
        "whole_recent_without_current_prompt_marker" => if current().is_some() { "" } else { t },
        "prompt_box_body" => boxed().map_or("", |a| {
            let b = lines[a + 1..].iter().position(|l| rule(l.1)).map_or(t.len(), |b| lines[a + 1 + b].0);
            &t[lines[a + 1].0..b]
        }),
        "last_non_empty_above_prompt_box" => {
            let end = boxed().unwrap_or(lines.len());
            lines[..end].iter().rev().find(full).map_or("", |l| l.1)
        }
        "after_last_horizontal_rule" => lines.iter().rposition(|l| rule(l.1)).map_or(t, |i| from(i + 1)),
        _ => {
            if let Some(n) = count("bottom_non_empty_lines") {
                return lines.iter().rev().filter(full).take(n).last().map_or("", |l| &t[l.0..]);
            }
            if let Some(n) = count("top_non_empty_lines") {
                return lines.iter().filter(full).take(n).last().map_or("", |l| &t[..l.0 + l.1.len()]);
            }
            t
        }
    }
}

/// A line across the screen, maybe with some words at its end.
fn rule(l: &str) -> bool {
    let l = l.trim();
    let n = l.chars().take_while(|c| *c == '─').count();
    n >= 3 || n > 0 && l.chars().count() == n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(agent: &str, screen: &str) -> Option<Status> {
        state(agent, &Shown { screen, title: "", progress: "" }).map(|s| s.0)
    }
    fn args(l: &str) -> Vec<String> {
        l.split(' ').map(String::from).collect()
    }

    #[test]
    fn every_file_can_be_read() {
        for (name, _, text) in KNOWN {
            let rules = read(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(text.is_empty() || !rules.is_empty(), "{name}");
            // An unknown part would mean the whole screen, and that rule would be wrong without anybody noticing.
            for (r, _) in rules {
                let known = ["", "whole_recent", "osc_title", "osc_progress", "after_last_prompt_marker", "before_current_prompt_marker", "whole_recent_without_current_prompt_marker", "prompt_box_body", "last_non_empty_above_prompt_box", "after_last_horizontal_rule"];
                assert!(known.contains(&r.region.as_str()) || r.region.starts_with("bottom_non_empty_lines(") || r.region.starts_with("top_non_empty_lines("), "{name}: {}", r.region);
            }
        }
        for a in crate::app::AGENTS {
            assert!(KNOWN.iter().any(|k| k.0 == a.0), "{}", a.0);
            assert_eq!(by_word(a.1), Some(a.0));
        }
    }

    #[test]
    fn knows_an_agent_by_how_it_was_started() {
        assert_eq!(named(&args("claude --resume 1")), Some("claude"));
        assert_eq!(named(&args("/home/me/.local/bin/claude")), Some("claude"));
        let text = |t: &str| named(&["/x/bin/python3", "-I", "-c", t, "--reasoning", "low"].map(String::from));
        assert_eq!((text("import sys\nfrom hermes_cli.main import main\nsys.exit(main())"), text("print('hermes')")), (Some("hermes"), None));
        assert_eq!(named(&args("node --no-warnings /usr/lib/node_modules/@openai/codex/bin/codex.js -m x")), Some("codex"));
        assert_eq!(named(&args(r"C:\nodejs\node.exe C:\npm\node_modules\@google\gemini-cli\bundle\index.js")), Some("gemini"));
        assert_eq!(named(&args("python3 -m hermes")), Some("hermes"));
        assert_eq!(named(&args("python3.12 /usr/bin/hermes chat")), Some("hermes"));
        assert_eq!(named(&args(r"cmd.exe /d /c codex.cmd")), Some("codex"));
        for other in ["-bash", "bash -c claude", "vim claude.md", "node server.js", "python3 -c codex", "cat /tmp/codex"] {
            assert_eq!(named(&args(other)), None, "{other}");
        }
    }

    #[test]
    fn agents_without_a_written_screen() {
        // Their state comes from whether the screen changes, so nothing may claim that they rest.
        for a in ["aider", "goose", "crush", "junie", "vibe", "mastracode", "omp"] {
            assert!(!read_from_screen(a) && says(a, "Thinking") == None, "{a}");
        }
        assert!(read_from_screen("claude") && read_from_screen("cursor") && read_from_screen("pi"));
        assert_eq!(named(&args("/usr/bin/python3 /home/me/.local/bin/aider --model x")), Some("aider"));
        assert_eq!(named(&args("node /usr/lib/node_modules/@augmentcode/auggie/auggie-v2.mjs")), Some("auggie"));
        assert_eq!(named(&args("node /usr/lib/node_modules/@jetbrains/junie/bin/index.js")), Some("junie"));
        assert_eq!(named(&args("node /usr/lib/node_modules/command-code/dist/index.mjs")), Some("command-code"));
        assert_eq!(named(&args("node /usr/lib/node_modules/@continuedev/cli/dist/cn.js")), Some("continue"));
    }

    #[test]
    fn claude_works_asks_and_rests() {
        let line = "─".repeat(40);
        let field = format!("{line}\n❯ \n{line}\n");
        assert_eq!(says("claude", &format!("● Done\n\n{field}  ? for shortcuts")), Some(Status::Idle));
        assert_eq!(says("claude", &format!("✻ Thinking… (12s · 3k tokens)\n\n{field}  ⏵⏵ accept edits on")), Some(Status::Working));
        assert_eq!(says("claude", &format!("● Bash(ls)\n{line}\nBash command\n\n  ls\n\nDo you want to proceed?\n❯ 1. Yes\n  2. No\n\nEsc to cancel · Tab to amend")), Some(Status::Blocked));
        let title = |title| state("claude", &Shown { screen: &field, title, progress: "" });
        assert_eq!(title("⠂ Fix the build").map(|s| s.0), Some(Status::Working));
        assert_eq!(title("✳ Fix the build"), Some((Status::Idle, true)));
        assert_eq!(says("claude", "Showing detailed transcript · ctrl+o to toggle"), None);
    }

    #[test]
    fn codex_works_asks_and_rests() {
        assert_eq!(says("codex", "• Ran ls\n\n• Working (12s • esc to interrupt)\n\n› \n\n  gpt-6 high"), Some(Status::Working));
        assert_eq!(says("codex", "• All done.\n\n› \n\n  gpt-6 high"), Some(Status::Idle));
        assert_eq!(says("codex", "Allow command?\n\n› 1. Yes\n  2. No\n\nPress enter to confirm or esc to cancel"), Some(Status::Blocked));
    }

    #[test]
    fn parts_of_a_screen() {
        let t = "one\n\n────\n❯ two\n────\nthree\n\n";
        let p = |name| part(&Shown { screen: t, title: "title", progress: "4;0" }, name);
        assert_eq!((p("osc_title"), p("osc_progress"), p("prompt_box_body")), ("title", "4;0", "❯ two\n"));
        assert_eq!((p("after_last_horizontal_rule"), p("last_non_empty_above_prompt_box")), ("three\n\n", "one"));
        assert_eq!((p("bottom_non_empty_lines(1)"), p("top_non_empty_lines(1)"), p("whole_recent")), ("three\n\n", "one", t));
        assert_eq!(part(&Shown { screen: "────", title: "", progress: "" }, "after_last_horizontal_rule"), "");
    }
}

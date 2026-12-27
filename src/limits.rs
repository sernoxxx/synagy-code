//! Usage limits. A command of the user's choice prints one line per service:
//!
//!   Claude 5h 17% (3h02) · Week 16% (Sat 01:00)
//!   OpenRouter $18.82
//!
//! The first word is the name, every percentage a bar, an amount of money stands for itself.

use crate::herdr::{Msg, Send};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub name: String,
    /// Label, percent used, when it starts again.
    pub bars: Vec<(String, u32, String)>,
    pub money: Option<String>,
}

impl Limit {
    pub fn tightest(&self) -> u32 {
        self.bars.iter().map(|b| b.1).max().unwrap_or(0)
    }
    pub fn logo(&self) -> Option<&'static str> {
        crate::icons::logo(&self.name.to_lowercase())
    }
}

pub fn parse(text: &str) -> Vec<Limit> {
    let mut out = vec![];
    for l in text.lines() {
        let Some((name, rest)) = l.trim().split_once(' ') else { continue };
        let mut lim = Limit { name: name.trim_end_matches(':').into(), bars: vec![], money: None };
        for part in rest.split(['·', '|']) {
            let part = part.trim();
            if let Some((before, after)) = part.split_once('%') {
                let mut w: Vec<&str> = before.split_whitespace().collect();
                let Some(p) = w.pop().and_then(|n| n.replace(',', ".").parse::<f32>().ok()) else { continue };
                let when = after.trim().trim_matches(['(', ')']).to_string();
                lim.bars.push((w.join(" "), p.round() as u32, when));
            } else if lim.money.is_none() && part.contains(['$', '€']) {
                lim.money = part.split_whitespace().find(|w| w.contains(['$', '€'])).map(String::from);
            }
        }
        if !lim.bars.is_empty() || lim.money.is_some() {
            out.push(lim);
        }
    }
    out
}

pub fn watch(command: String, send: Send) {
    if command.trim().is_empty() {
        return;
    }
    std::thread::spawn(move || {
        let mut last = vec![];
        loop {
            let out = Command::new("sh").args(["-c", &command]).stdin(Stdio::null()).stderr(Stdio::null()).output();
            let now = out.map(|o| parse(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
            if now != last && !now.is_empty() {
                send(Msg::Limits(now.clone()));
                last = now;
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines() {
        let l = super::parse("Claude 5h 17% (3h02) · Woche 16% (Sa 01:00)\nOpenRouter $18.82 · heute $0.10\nnothing here");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].bars, [("5h".into(), 17, "3h02".into()), ("Woche".into(), 16, "Sa 01:00".into())]);
        assert_eq!(l[1].money.as_deref(), Some("$18.82"));
    }
}

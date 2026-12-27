//! Notifications of the desktop: an agent asks something, or it is done. A click brings its session to the front.

use crate::herdr::{Msg, Send};

pub struct Notice {
    pub id: String,
    pub title: String,
    pub text: String,
    /// What the button says, on desktops that show one.
    #[cfg_attr(windows, allow(dead_code))]
    pub open: &'static str,
}

/// Shows it, and waits in the background for a click.
pub fn show(n: Notice, send: Send) {
    std::thread::spawn(move || {
        if let Some(token) = sys::show(&n) {
            send(Msg::Open(n.id, token));
        }
    });
}

#[cfg(unix)]
mod sys {
    use super::Notice;
    use crate::os;
    use std::process::Stdio;
    use std::sync::OnceLock;

    /// Whether this notify-send can wait for a click, and whether it passes on what brings a window to the front.
    fn can() -> (bool, bool) {
        static CAN: OnceLock<(bool, bool)> = OnceLock::new();
        *CAN.get_or_init(|| {
            let help = os::command("notify-send").arg("--help").output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
            (help.contains("--action"), help.contains("--activation-token-fd"))
        })
    }

    /// Returns the token of the click, or nothing if there was none.
    pub fn show(n: &Notice) -> Option<String> {
        let (action, token) = can();
        let mut c = os::command("notify-send");
        c.args(["--app-name=Synagy Code", "--icon=synagy-code", "--category=im.received", "--hint=string:desktop-entry:synagy-code"]);
        if action {
            c.arg(format!("--action=default={}", n.open));
        }
        if token {
            c.arg("--activation-token-fd=2");
        }
        // The text may hold what looks like markup.
        let text = n.text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let o = c.arg("--").arg(&n.title).arg(text).stdin(Stdio::null()).output().ok()?;
        (action && String::from_utf8_lossy(&o.stdout).trim() == "default").then(|| if token { String::from_utf8_lossy(&o.stderr).trim().to_string() } else { String::new() })
    }
}

#[cfg(windows)]
mod sys {
    use super::Notice;
    use crate::os;
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use tauri_winrt_notification::Toast;

    /// Windows shows the name of a program only if it knows it.
    const ME: &str = "SynagyCode.App";

    pub fn show(n: &Notice) -> Option<String> {
        let key = format!(r"HKCU\Software\Classes\AppUserModelId\{ME}");
        let icon = crate::config::cache().join("icon.png");
        if !icon.is_file() {
            let _ = std::fs::create_dir_all(crate::config::cache());
            let _ = std::fs::write(&icon, os::ICON);
        }
        for (name, value) in [("DisplayName", "Synagy Code".to_string()), ("IconUri", icon.display().to_string())] {
            let _ = os::command("reg").args(["add", &key, "/v", name, "/d", &value, "/f"]).output();
        }
        let (tx, rx) = channel();
        let gone = tx.clone();
        let t = Toast::new(ME).title(&n.title).text1(&n.text).sound(None);
        let t = t.on_activated(move |_| {
            let _ = tx.send(true);
            Ok(())
        });
        let t = t.on_dismissed(move |_| {
            let _ = gone.send(false);
            Ok(())
        });
        t.show().ok()?;
        // One that went into the list of notifications can still be clicked later.
        rx.recv_timeout(Duration::from_secs(1800)).ok()?.then(String::new)
    }
}

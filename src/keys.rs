//! Keys as a terminal sends them.

use winit::keyboard::{Key, ModifiersState, NamedKey};

pub fn bytes(key: &Key, text: Option<&str>, m: ModifiersState) -> Option<Vec<u8>> {
    let (shift, alt, ctrl) = (m.shift_key(), m.alt_key(), m.control_key());
    let code = 1 + shift as u8 + 2 * alt as u8 + 4 * ctrl as u8;
    let arrow = |c: char| if code > 1 { format!("\x1b[1;{code}{c}") } else { format!("\x1b[{c}") };
    let tilde = |n: u8| if code > 1 { format!("\x1b[{n};{code}~") } else { format!("\x1b[{n}~") };
    let esc = |s: &str| if alt { format!("\x1b{s}") } else { s.to_string() };
    let out = match key {
        Key::Named(n) => match n {
            NamedKey::Enter if shift || ctrl => "\x1b\r".into(),
            NamedKey::Enter => esc("\r"),
            NamedKey::Tab if shift => "\x1b[Z".into(),
            NamedKey::Tab => esc("\t"),
            NamedKey::Escape => esc("\x1b"),
            NamedKey::Backspace => esc(if ctrl { "\x08" } else { "\x7f" }),
            NamedKey::Space if ctrl => "\0".into(),
            NamedKey::Space => esc(" "),
            NamedKey::ArrowUp => arrow('A'),
            NamedKey::ArrowDown => arrow('B'),
            NamedKey::ArrowRight => arrow('C'),
            NamedKey::ArrowLeft => arrow('D'),
            NamedKey::Home => arrow('H'),
            NamedKey::End => arrow('F'),
            NamedKey::Insert => tilde(2),
            NamedKey::Delete => tilde(3),
            NamedKey::PageUp => tilde(5),
            NamedKey::PageDown => tilde(6),
            NamedKey::F1 => "\x1bOP".into(),
            NamedKey::F2 => "\x1bOQ".into(),
            NamedKey::F3 => "\x1bOR".into(),
            NamedKey::F4 => "\x1bOS".into(),
            NamedKey::F5 => tilde(15),
            NamedKey::F6 => tilde(17),
            NamedKey::F7 => tilde(18),
            NamedKey::F8 => tilde(19),
            NamedKey::F9 => tilde(20),
            NamedKey::F10 => tilde(21),
            NamedKey::F11 => tilde(23),
            NamedKey::F12 => tilde(24),
            _ => return None,
        },
        Key::Character(c) if ctrl => {
            let c = c.chars().next()?.to_ascii_lowercase();
            let b = match c {
                'a'..='z' => c as u8 - b'a' + 1,
                '[' | '3' => 27,
                '\\' | '4' => 28,
                ']' | '5' => 29,
                '^' | '6' => 30,
                '_' | '-' | '7' => 31,
                '@' | '2' => 0,
                _ => return None,
            };
            esc(&(b as char).to_string())
        }
        // On a Mac this key is needed to write @ and the like.
        _ if cfg!(target_os = "macos") => text?.into(),
        _ => esc(text?),
    };
    Some(out.into_bytes())
}

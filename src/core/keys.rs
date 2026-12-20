//! Keys from the terminal the TUI runs in, named the way Cosmo's terminal
//! emulator encodes them for the agent ("a" with text "A", "enter",
//! "f5" …).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub name: String,
    pub text: Option<String>,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl Key {
    /// `None` for releases and keys the agent cannot get.
    pub fn from_event(ev: &KeyEvent) -> Option<Key> {
        if ev.kind == KeyEventKind::Release {
            return None;
        }
        let m = ev.modifiers;
        let mut k = Key {
            name: String::new(),
            text: None,
            shift: m.contains(KeyModifiers::SHIFT),
            ctrl: m.contains(KeyModifiers::CONTROL),
            alt: m.contains(KeyModifiers::ALT),
            super_key: m.contains(KeyModifiers::SUPER),
        };
        k.name = match ev.code {
            KeyCode::Char(c) => {
                // The key is named by its unshifted character; what it typed
                // goes along as text (none with Ctrl: the encoder makes the
                // control byte from the key).
                let lower: String = c.to_lowercase().collect();
                if c.is_uppercase() {
                    k.shift = true;
                }
                if !k.ctrl {
                    k.text = Some(c.to_string());
                } else {
                    k.text = Some(lower.clone());
                }
                if c == ' ' { "space".into() } else { lower }
            }
            KeyCode::Enter => "enter".into(),
            KeyCode::Tab => "tab".into(),
            KeyCode::BackTab => {
                k.shift = true;
                "tab".into()
            }
            KeyCode::Backspace => "backspace".into(),
            KeyCode::Esc => "escape".into(),
            KeyCode::Up => "up".into(),
            KeyCode::Down => "down".into(),
            KeyCode::Left => "left".into(),
            KeyCode::Right => "right".into(),
            KeyCode::Home => "home".into(),
            KeyCode::End => "end".into(),
            KeyCode::PageUp => "pageup".into(),
            KeyCode::PageDown => "pagedown".into(),
            KeyCode::Insert => "insert".into(),
            KeyCode::Delete => "delete".into(),
            KeyCode::F(n) if (1..=24).contains(&n) => format!("f{n}"),
            _ => return None,
        };
        Some(k)
    }

    /// A short label ("ctrl+c", "shift+tab", "f5").
    pub fn label(&self) -> String {
        let mut s = String::new();
        for (on, m) in [(self.ctrl, "ctrl+"), (self.alt, "alt+"), (self.super_key, "super+"), (self.shift && self.name.chars().count() > 1, "shift+")] {
            if on {
                s.push_str(m);
            }
        }
        s.push_str(&self.name);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(code: KeyCode, m: KeyModifiers) -> Key {
        Key::from_event(&KeyEvent::new(code, m)).unwrap()
    }

    #[test]
    fn keys_carry_name_text_and_modifiers() {
        let a = ev(KeyCode::Char('A'), KeyModifiers::SHIFT);
        assert_eq!((a.name.as_str(), a.text.as_deref(), a.shift), ("a", Some("A"), true));
        let c = ev(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!((c.name.as_str(), c.ctrl, c.label().as_str()), ("c", true, "ctrl+c"));
        let bt = ev(KeyCode::BackTab, KeyModifiers::SHIFT);
        assert_eq!((bt.name.as_str(), bt.shift, bt.label().as_str()), ("tab", true, "shift+tab"));
        assert_eq!(ev(KeyCode::F(5), KeyModifiers::NONE).name, "f5");
        assert_eq!(ev(KeyCode::Char(' '), KeyModifiers::NONE).name, "space");
        assert_eq!(ev(KeyCode::Char('ş'), KeyModifiers::NONE).text.as_deref(), Some("ş"));
    }
}

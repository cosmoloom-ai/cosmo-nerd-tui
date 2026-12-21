//! The terminal cursor's shape: the `cursor` setting. Block by default;
//! "program" lets the pane's program choose (Neovim's bar while you type).
//!
//! A blinking cursor is blinked by Cosmo, not by the terminal: a terminal
//! starts its blink over each time the cursor is placed, and the screen is
//! drawn many times a second (sixty while a pane has the keys), so its own
//! blink never got to the dark half. The terminal gets the steady shape;
//! Cosmo shows and hides it ([`lit`]).

use ratatui::crossterm::cursor::SetCursorStyle;
use std::time::Duration;

/// How long a blinking cursor is shown, then hidden (as xterm's).
pub const BLINK: Duration = Duration::from_millis(530);

/// Whether a blinking cursor shows, `since` it last moved or a key was
/// pressed: it starts shown, so it is there while you type.
pub fn lit(since: Duration) -> bool {
    (since.as_millis() / BLINK.as_millis()).is_multiple_of(2)
}

/// How long until a blinking cursor turns on or off.
pub fn until_toggle(since: Duration) -> Duration {
    let ms = BLINK.as_millis() as u64;
    Duration::from_millis(ms - (since.as_millis() as u64 % ms))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Block,
    Bar,
    Underline,
}

/// What the setting can be, in the order the settings go through them.
pub const VALUES: &[&str] = &["block", "bar", "underline", "block-blink", "bar-blink", "underline-blink", "program"];

/// The shape and whether it blinks; None: the program's.
pub fn parse(s: &str) -> Option<Option<(Shape, bool)>> {
    let (shape, blink) = match s.strip_suffix("-blink") {
        Some(base) => (base, true),
        None => (s, false),
    };
    Some(Some((
        match shape {
            "block" => Shape::Block,
            "bar" => Shape::Bar,
            "underline" => Shape::Underline,
            "program" if !blink => return Some(None),
            _ => return None,
        },
        blink,
    )))
}

/// The cursor this frame: the setting's, or with "program" the focused
/// pane's program's (block where Cosmo draws its own box).
pub fn want(setting: &str, program: Option<(Shape, bool)>) -> (Shape, bool) {
    match parse(setting) {
        Some(Some(s)) => s,
        Some(None) => program.unwrap_or((Shape::Block, false)),
        None => (Shape::Block, false),
    }
}

/// The shape the terminal is told: always steady (see [`lit`]).
pub fn style(shape: Shape) -> SetCursorStyle {
    match shape {
        Shape::Block => SetCursorStyle::SteadyBlock,
        Shape::Bar => SetCursorStyle::SteadyBar,
        Shape::Underline => SetCursorStyle::SteadyUnderScore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings() {
        assert_eq!(parse("block"), Some(Some((Shape::Block, false))));
        assert_eq!(parse("bar-blink"), Some(Some((Shape::Bar, true))));
        assert_eq!(parse("program"), Some(None));
        assert_eq!(parse("program-blink"), None);
        assert_eq!(parse("wide"), None);
        assert_eq!(want("program", Some((Shape::Bar, true))), (Shape::Bar, true));
        assert_eq!(want("program", None), (Shape::Block, false));
        assert_eq!(want("underline", Some((Shape::Bar, true))), (Shape::Underline, false));
        assert_eq!(want("nonsense", None), (Shape::Block, false));
        assert!(VALUES.iter().all(|v| parse(v).is_some()));
    }

    #[test]
    fn a_blink_starts_shown_and_turns_every_half() {
        let ms = Duration::from_millis;
        assert!(lit(ms(0)) && lit(ms(529)));
        assert!(!lit(ms(530)) && !lit(ms(1059)));
        assert!(lit(ms(1060)));
        assert_eq!(until_toggle(ms(0)), ms(530));
        assert_eq!(until_toggle(ms(500)), ms(30));
        assert_eq!(until_toggle(ms(530)), ms(530));
    }
}

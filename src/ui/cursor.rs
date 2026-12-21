//! The terminal cursor's shape: the `cursor` setting. Block by default;
//! "program" lets the pane's program choose (Neovim's bar while you type).

use ratatui::crossterm::cursor::SetCursorStyle;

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

pub fn style((shape, blink): (Shape, bool)) -> SetCursorStyle {
    match (shape, blink) {
        (Shape::Block, false) => SetCursorStyle::SteadyBlock,
        (Shape::Block, true) => SetCursorStyle::BlinkingBlock,
        (Shape::Bar, false) => SetCursorStyle::SteadyBar,
        (Shape::Bar, true) => SetCursorStyle::BlinkingBar,
        (Shape::Underline, false) => SetCursorStyle::SteadyUnderScore,
        (Shape::Underline, true) => SetCursorStyle::BlinkingUnderScore,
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
}

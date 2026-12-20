//! Colours as themes write them: `#rrggbb`, `#rgb`, a palette name
//! (`accent`, `ok` …) or `transparent`.

use ratatui::style::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn color(self) -> Color {
        Color::Rgb(self.0, self.1, self.2)
    }

    /// `self` moved toward `other` by `t` (0 = self, 1 = other).
    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0., 1.);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }

    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Relative luminance (sRGB, WCAG).
    pub fn luminance(self) -> f32 {
        let c = |v: u8| {
            let v = v as f32 / 255.;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * c(self.0) + 0.7152 * c(self.1) + 0.0722 * c(self.2)
    }
}

/// `#rrggbb` or `#rgb` (the `#` may be left out).
pub fn parse_hex(s: &str) -> Option<Rgb> {
    let h = s.trim().trim_start_matches('#');
    let digit = |i: usize, n: usize| u8::from_str_radix(h.get(i..i + n)?, 16).ok();
    match h.len() {
        6 => Some(Rgb(digit(0, 2)?, digit(2, 2)?, digit(4, 2)?)),
        3 => {
            let one = |i| digit(i, 1).map(|v| v * 17);
            Some(Rgb(one(0)?, one(1)?, one(2)?))
        }
        _ => None,
    }
}

/// A colour reference: a fixed colour, a palette entry, or nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Paint {
    Fixed(Rgb),
    Named(String),
    Transparent,
}

impl Paint {
    pub fn parse(s: &str) -> Paint {
        let s = s.trim();
        if s.eq_ignore_ascii_case("transparent") || s.eq_ignore_ascii_case("none") || s.is_empty() {
            Paint::Transparent
        } else if let Some(c) = parse_hex(s).filter(|_| s.starts_with('#')) {
            Paint::Fixed(c)
        } else {
            Paint::Named(s.to_ascii_lowercase())
        }
    }

    /// The colour, looking names up with `lookup`; `None` for transparent
    /// or an unknown name.
    pub fn resolve(&self, lookup: impl Fn(&str) -> Option<Rgb>) -> Option<Rgb> {
        match self {
            Paint::Fixed(c) => Some(*c),
            Paint::Named(n) => lookup(n),
            Paint::Transparent => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_and_names_parse() {
        assert_eq!(parse_hex("#ff8a3d"), Some(Rgb(255, 138, 61)));
        assert_eq!(parse_hex("f0a"), Some(Rgb(255, 0, 170)));
        assert_eq!(parse_hex("#12"), None);
        assert_eq!(Paint::parse("#fff"), Paint::Fixed(Rgb(255, 255, 255)));
        assert_eq!(Paint::parse("Accent"), Paint::Named("accent".into()));
        assert_eq!(Paint::parse("transparent"), Paint::Transparent);
        assert_eq!(Rgb(0, 0, 0).mix(Rgb(200, 100, 50), 0.5), Rgb(100, 50, 25));
    }
}

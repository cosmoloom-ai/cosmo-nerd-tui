//! Making and checking your own themes: `theme new` writes a file that
//! starts from another theme with every setting there to uncomment,
//! `theme copy` writes out a built-in one whole, and the checks name keys
//! that do nothing (a typo, usually) with what was probably meant.

use super::{ANSI, BUILTIN, COLORS, GLYPHS, LAYOUTS, Theme};
use crate::paths;
use anyhow::{Result, anyhow, bail};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use unicode_width::UnicodeWidthStr;

/// The art slots the layouts draw.
pub const SLOTS: &[&str] = &["mascot", "banner", "badge", "splash"];

const TOP: &[&str] = &["meta", "palette", "style", "glyphs", "art", "ansi", "tabs", "layout", "panels", "text"];
const TABS: &[&str] = &["position", "align", "style", "icons", "numbers", "order", "labels"];
const META: &[&str] = &["name", "author", "description", "inherits"];
const STYLE: &[&str] = &["layout", "border", "icons", "spinner", "spinner_fps", "bar", "titles", "banner"];
const ART: &[&str] = &["pixels", "frames", "legend", "image", "text", "text_file", "color", "fps", "fit", "anchor", "enabled"];

/// A theme id people can type and every file system can hold.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') && !id.starts_with('-')
}

/// Writes `<themes>/<id>/theme.toml`, starting from `from`: every colour
/// and style setting is there with `from`'s value, commented out.
pub fn scaffold(id: &str, from: &str) -> Result<PathBuf> {
    if !valid_id(id) {
        bail!("\"{id}\": a theme id is lower-case letters, digits, - and _");
    }
    let parent = Theme::load(from)?;
    let file = paths::themes_dir().join(id).join("theme.toml");
    if super::user_file(id).is_some() || file.exists() {
        bail!("there is already a theme named {id}: {}", super::user_file(id).unwrap_or(file).display());
    }
    let mut s = String::new();
    let push = |s: &mut String, line: &str| {
        s.push_str(line);
        s.push('\n');
    };
    push(&mut s, &format!("# {id}: a cosmo-nerd-tui theme."));
    push(&mut s, "#");
    push(&mut s, &format!("# It starts as \"{from}\" and changes only what is set here: take the # off"));
    push(&mut s, "# a line and change it. Save, and a running cosmo-nerd-tui redraws with it.");
    push(&mut s, &format!("# `cosmo-nerd-tui theme check {id}` names anything it cannot use."));
    push(&mut s, "# Every setting is in docs/themes.md. Pictures go in this folder.");
    push(&mut s, "");
    push(&mut s, "[meta]");
    push(&mut s, &format!("name = \"{}\"", title_case(id)));
    push(&mut s, "author = \"\"");
    push(&mut s, "description = \"\"");
    push(&mut s, &format!("inherits = \"{from}\""));
    push(&mut s, "");
    push(&mut s, "[palette]");
    push(&mut s, &format!("# The colours every layout uses, as \"{from}\" has them:"));
    for c in COLORS {
        push(&mut s, &format!("# {c:<13}= \"{}\"", parent.c(c).hex()));
    }
    push(&mut s, "# A value can also name another colour: border_focus = \"accent\".");
    push(&mut s, "# Names of your own work too, for pixel art: hair = \"#f6a5c0\"");
    push(&mut s, "");
    push(&mut s, "[style]");
    let spinner = format!("[{}]", parent.spinner.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(", "));
    let bar = format!("[\"{}\", \"{}\"]", parent.bar.0, parent.bar.1);
    for (k, v, note) in [
        ("layout", format!("\"{}\"", parent.layout), format!("{}, a layout of yours, or a file here (\"mine.layout\")", LAYOUTS.join(", "))),
        ("border", format!("\"{}\"", border_name(parent.border)), "plain, rounded, double, thick, ascii, pixel, block, none".into()),
        ("icons", format!("\"{}\"", icons_name(parent.icons)), "nerd (needs a Nerd Font), unicode, ascii".into()),
        ("spinner", spinner, "or a name: orbit, braille, dots, line, blocks, moon, star, pacman".into()),
        ("spinner_fps", parent.spinner_fps.to_string(), "its frames a second".into()),
        ("bar", bar, "a meter's full and empty part".into()),
        ("titles", format!("\"{}\"", if parent.upper_titles { "upper" } else { "normal" }), "\"normal\" or \"upper\"".into()),
        ("banner", format!("\"{}\"", parent.banner.clone().unwrap_or_else(|| "COSMO".into())), "block letters in the cockpit and arcade header".into()),
    ] {
        let line = format!("# {k} = {v}");
        push(&mut s, &format!("{line}{}# {note}", pad(line.width(), 34)));
    }
    push(&mut s, "");
    push(&mut s, "[tabs]");
    push(&mut s, "# Where the tabs (Sessions, Code, Diagrams, Screens) go and how they look.");
    for (k, v, note) in [
        ("position", "\"layout\"", "layout (where the layout puts them), top, bottom, left, right, hidden"),
        ("align", "\"center\"", "start, center, end: where on their bar"),
        ("style", "\"block\"", "block, underline, brackets: how the open one stands out"),
        ("icons", "true", "an icon before each name"),
        ("numbers", "false", "1: 2: … (the keys that open them)"),
        ("order", "[\"sessions\", \"code\", \"diagrams\", \"screens\"]", "leave one out to hide it"),
    ] {
        let line = format!("# {k} = {v}");
        push(&mut s, &format!("{line}{}# {note}", pad(line.width(), 34)));
    }
    push(&mut s, "# labels = { sessions = \"Crew\", code = \"Source\" }   # other names");
    push(&mut s, "");
    push(&mut s, "[glyphs]");
    push(&mut s, "# Any icon, by name (all the names: docs/themes.md):");
    push(&mut s, &format!("# working = \"{}\"", parent.glyph("working")));
    push(&mut s, &format!("# agent = \"{}\"", parent.glyph("agent")));
    push(&mut s, "");
    push(&mut s, "[ansi]");
    push(&mut s, "# The 16 colours agents and Neovim print in. Made from the palette");
    push(&mut s, "# unless named here:");
    for (i, n) in ANSI.iter().enumerate().take(8) {
        push(&mut s, &format!("# {n:<8}= \"{}\"", parent.ansi[i].hex()));
    }
    push(&mut s, "");
    push(&mut s, "# Art for a slot: mascot (orbit's sidebar, cockpit, arcade), banner,");
    push(&mut s, "# badge, splash. A picture in this folder (PNG, JPEG, GIF; a GIF plays),");
    push(&mut s, "# a pixel map, or text art. Each pixel is half a cell.");
    push(&mut s, "#");
    push(&mut s, "# [art.mascot]");
    push(&mut s, "# image = \"mascot.gif\"");
    push(&mut s, "# fit = \"contain\"          # contain, native, stretch");
    push(&mut s, "# anchor = \"center\"        # center, top, bottom, left, right");
    push(&mut s, "#");
    push(&mut s, "# [art.badge]");
    push(&mut s, "# legend = { r = \"accent\", y = \"accent2\" }");
    push(&mut s, "# pixels = \"\"\"");
    push(&mut s, "# ..r..");
    push(&mut s, "# .rrr.");
    push(&mut s, "# rryrr");
    push(&mut s, "# .r.r.");
    push(&mut s, "# \"\"\"");
    write_new(&file, &s)?;
    Ok(file)
}

/// Writes built-in theme `id` out whole as your theme `new_id` (the same
/// id makes your copy replace the built-in one).
pub fn copy_builtin(id: &str, new_id: &str) -> Result<PathBuf> {
    let src = BUILTIN.iter().find(|(b, _)| *b == id).map(|(_, s)| *s).ok_or_else(|| anyhow!("no built-in theme {id}: {}", BUILTIN.iter().map(|b| b.0).collect::<Vec<_>>().join(", ")))?;
    if !valid_id(new_id) {
        bail!("\"{new_id}\": a theme id is lower-case letters, digits, - and _");
    }
    let file = paths::themes_dir().join(new_id).join("theme.toml");
    if super::user_file(new_id).is_some() || file.exists() {
        bail!("there is already a theme named {new_id}: {}", super::user_file(new_id).unwrap_or(file).display());
    }
    let head = if id == new_id { format!("# Your copy of the built-in \"{id}\": it is used instead of it.\n\n") } else { format!("# Copied from the built-in \"{id}\".\n\n") };
    write_new(&file, &(head + src))?;
    Ok(file)
}

fn write_new(file: &Path, text: &str) -> Result<()> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(file, text)?;
    Ok(())
}

/// Keys of a theme file that do nothing, each with what it probably meant.
pub fn lint(id: &str, text: &str) -> Vec<String> {
    let Ok(doc) = text.parse::<toml::Table>() else { return vec![] };
    let mut out = vec![];
    let mut check = |at: &str, key: &str, known: &[&str]| {
        if !known.contains(&key) {
            let near = nearest(key, known).map(|n| format!(" (did you mean {n}?)")).unwrap_or_default();
            out.push(format!("{id}: {at}{key} does nothing{near}"));
        }
    };
    for (k, v) in &doc {
        check("", k, TOP);
        let Some(table) = v.as_table() else { continue };
        match k.as_str() {
            "meta" => table.keys().for_each(|k| check("meta.", k, META)),
            "style" => table.keys().for_each(|k| check("style.", k, STYLE)),
            "tabs" => table.keys().for_each(|k| check("tabs.", k, TABS)),
            "layout" => table.keys().for_each(|k| check("layout.", k, &["tree"])),
            "glyphs" => table.keys().for_each(|k| check("glyphs.", &k.to_ascii_lowercase(), GLYPHS)),
            "art" => {
                for (slot, a) in table {
                    check("art.", slot, SLOTS);
                    if let Some(a) = a.as_table() {
                        a.keys().for_each(|k| check(&format!("art.{slot}."), k, ART));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The known word closest to `word`, if one is close.
pub fn nearest<'a>(word: &str, known: &[&'a str]) -> Option<&'a str> {
    known.iter().map(|k| (distance(word, k), *k)).filter(|(d, k)| *d <= (k.len() / 3).max(1)).min_by_key(|(d, _)| *d).map(|(_, k)| k)
}

/// Edits between `a` and `b`, a swap of two neighbours counting as one.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}

/// When each file a theme was read from last changed: a different answer
/// means it should be read again.
pub fn stamp(t: &Theme) -> Vec<(PathBuf, Option<SystemTime>)> {
    t.sources.iter().map(|p| (p.clone(), std::fs::metadata(p).and_then(|m| m.modified()).ok())).collect()
}

/// A path with the home folder as `~`.
pub fn pretty(p: &Path) -> String {
    match dirs::home_dir().and_then(|h| p.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => p.display().to_string(),
    }
}

/// `text` with the home folder written as `~`.
pub fn pretty_text(text: &str) -> String {
    match dirs::home_dir() {
        Some(h) => text.replace(&h.display().to_string(), "~"),
        None => text.to_string(),
    }
}

fn title_case(id: &str) -> String {
    id.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn pad(used: usize, to: usize) -> String {
    " ".repeat(to.saturating_sub(used).max(1))
}

fn border_name(b: super::Border) -> &'static str {
    use super::Border::*;
    match b {
        Plain => "plain",
        Rounded => "rounded",
        Double => "double",
        Thick => "thick",
        Ascii => "ascii",
        Pixel => "pixel",
        Block => "block",
        None => "none",
    }
}

fn icons_name(i: super::Icons) -> &'static str {
    match i {
        super::Icons::Nerd => "nerd",
        super::Icons::Unicode => "unicode",
        super::Icons::Ascii => "ascii",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lint_names_typos_with_a_guess() {
        let w = lint("mine", "[palette]\nbg = \"#000\"\n[stlye]\nicons = \"ascii\"\n[style]\nborde = \"double\"\n[glyphs]\nworkng = \"*\"\n[art.mascott]\nimage = \"a.png\"\n");
        assert!(w.iter().any(|w| w.contains("stlye") && w.contains("did you mean style?")), "{w:?}");
        assert!(w.iter().any(|w| w.contains("style.borde") && w.contains("border?")), "{w:?}");
        assert!(w.iter().any(|w| w.contains("glyphs.workng") && w.contains("working?")), "{w:?}");
        assert!(w.iter().any(|w| w.contains("art.mascott") && w.contains("mascot?")), "{w:?}");
        assert_eq!(w.len(), 4, "{w:?}");
    }

    #[test]
    fn a_new_theme_loads_and_matches_its_parent_until_edited() {
        let _g = paths::TEST_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("cnt-new-{}", std::process::id()));
        // SAFETY: tests that change the config folder hold paths::TEST_LOCK.
        unsafe { std::env::set_var(paths::ENV, &dir) };
        let file = scaffold("my-sakura", "kosmos").unwrap();
        let t = Theme::load("my-sakura").unwrap();
        assert!(t.warnings.is_empty(), "{:?}", t.warnings);
        assert_eq!(t.name, "My Sakura");
        let k = Theme::builtin("kosmos").unwrap();
        assert_eq!(t.c("accent"), k.c("accent"));
        assert_eq!(t.layout, k.layout);
        assert!(scaffold("my-sakura", "orbit").is_err(), "it does not overwrite");
        assert!(scaffold("Bad Name", "orbit").is_err());
        // Uncommenting a line takes effect.
        let text = std::fs::read_to_string(&file).unwrap().replacen("# accent       = ", "accent = ", 1).replace(&format!("\"{}\"", k.c("accent").hex()), "\"#ff69b4\"");
        std::fs::write(&file, text).unwrap();
        let t = Theme::load("my-sakura").unwrap();
        assert_eq!(t.c("accent").hex(), "#ff69b4");
        assert!(t.sources.contains(&file));
        let copy = copy_builtin("arcade", "arcade").unwrap();
        assert_eq!(Theme::load("arcade").unwrap().file.as_deref(), Some(copy.as_path()), "your copy replaces the built-in one");
        assert!(Theme::load("arcade").unwrap().warnings.is_empty());
        unsafe { std::env::remove_var(paths::ENV) };
        let _ = std::fs::remove_dir_all(&dir);
    }
}

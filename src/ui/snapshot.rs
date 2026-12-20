//! A drawn screen as data a web page can show again: rows of runs
//! `[text, fg, bg, flags]`. Each character outside ASCII is a run of its
//! own, so the page can give it exactly one cell (Nerd Font icons, block
//! pixels).

use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use serde_json::{Value, json};
use unicode_width::UnicodeWidthStr;

const BOLD: u8 = 1;
const ITALIC: u8 = 2;
const DIM: u8 = 4;
const UNDERLINE: u8 = 8;

fn hex(c: Color, default: &str) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => default.to_string(),
    }
}

/// `buf` as rows of runs.
pub fn capture(buf: &Buffer, t: &Theme) -> Value {
    let (dfg, dbg) = (t.c("fg").hex(), t.c("bg").hex());
    let area = buf.area;
    let mut rows = vec![];
    for y in area.top()..area.bottom() {
        let mut runs: Vec<(String, String, String, u8)> = vec![];
        let mut x = area.left();
        while x < area.right() {
            let Some(cell) = buf.cell((x, y)) else { break };
            let sym = cell.symbol();
            let w = sym.width().max(1) as u16;
            let mut flags = 0;
            let m = cell.modifier;
            for (bit, f) in [(Modifier::BOLD, BOLD), (Modifier::ITALIC, ITALIC), (Modifier::DIM, DIM), (Modifier::UNDERLINED, UNDERLINE)] {
                if m.contains(bit) {
                    flags |= f;
                }
            }
            let (mut f, mut b) = (hex(cell.fg, &dfg), hex(cell.bg, &dbg));
            if m.contains(Modifier::REVERSED) {
                std::mem::swap(&mut f, &mut b);
            }
            let text = if sym.is_empty() { " ".to_string() } else { sym.to_string() };
            let plain = text.is_ascii();
            match runs.last_mut() {
                Some(last) if plain && last.0.is_ascii() && last.1 == f && last.2 == b && last.3 == flags => last.0.push_str(&text),
                _ => runs.push((text, f, b, flags)),
            }
            x += w;
        }
        rows.push(Value::Array(runs.into_iter().map(|(s, f, b, fl)| json!([s, f, b, fl])).collect()));
    }
    json!({ "cols": area.width, "rows": rows })
}

/// Every character drawn (for subsetting a font).
pub fn chars(v: &Value, out: &mut std::collections::BTreeSet<char>) {
    match v {
        Value::String(s) => out.extend(s.chars()),
        Value::Array(a) => a.iter().for_each(|x| chars(x, out)),
        Value::Object(o) => o.values().for_each(|x| chars(x, out)),
        _ => {}
    }
}

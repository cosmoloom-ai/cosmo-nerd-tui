//! Pixel art and text art for themes.
//!
//! A theme fills named slots (`mascot`, `banner`, `splash`, …) with art from
//! any of these sources:
//!
//! - a **pixel map** written in the theme file: rows of characters and a
//!   legend that names each character's colour (palette names work, so the
//!   art follows the theme's colours); several maps make an animation;
//! - a **PNG** or an animated **GIF** next to the theme file;
//! - **text art** (ASCII / Unicode), inline or from a file, in one colour.
//!
//! Pixels are drawn two to a cell with half blocks (`▀` / `▄`): the top
//! pixel is the cell's foreground, the bottom one its background.
//! Transparent pixels leave what is under them.

use super::color::{Paint, Rgb};
use anyhow::{Context, Result, bail};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::collections::HashMap;
use std::path::Path;
use unicode_width::UnicodeWidthStr;

/// Largest side of a loaded picture; bigger ones are scaled down on load.
pub const MAX_SIDE: u32 = 400;
/// Most frames kept of an animated GIF.
pub const MAX_FRAMES: usize = 64;

/// One picture: `w × h` pixels, `None` where transparent.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<Option<Rgb>>,
}

impl Image {
    pub fn new(w: u32, h: u32) -> Image {
        Image { w, h, px: vec![None; (w * h) as usize] }
    }

    pub fn get(&self, x: u32, y: u32) -> Option<Rgb> {
        if x < self.w && y < self.h { self.px[(y * self.w + x) as usize] } else { None }
    }

    pub fn set(&mut self, x: u32, y: u32, c: Option<Rgb>) {
        if x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = c;
        }
    }

    /// Nearest-neighbour scale to `w × h`.
    pub fn scaled(&self, w: u32, h: u32) -> Image {
        let (w, h) = (w.max(1), h.max(1));
        let mut out = Image::new(w, h);
        for y in 0..h {
            for x in 0..w {
                out.set(x, y, self.get(x * self.w / w, y * self.h / h));
            }
        }
        out
    }

    /// The smallest box holding every opaque pixel (the whole image when
    /// it has none).
    pub fn trimmed(&self) -> Image {
        let (mut x0, mut y0, mut x1, mut y1) = (self.w, self.h, 0, 0);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.get(x, y).is_some() {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
            }
        }
        if x0 > x1 {
            return self.clone();
        }
        let mut out = Image::new(x1 - x0 + 1, y1 - y0 + 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                out.set(x - x0, y - y0, self.get(x, y));
            }
        }
        out
    }

    fn from_rgba(img: &image::RgbaImage) -> Image {
        let img = shrink(img);
        let (w, h) = img.dimensions();
        let px = img.pixels().map(|p| (p[3] >= 128).then_some(Rgb(p[0], p[1], p[2]))).collect();
        Image { w, h, px }
    }
}

fn shrink(img: &image::RgbaImage) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    if w.max(h) <= MAX_SIDE {
        return img.clone();
    }
    let k = MAX_SIDE as f32 / w.max(h) as f32;
    image::imageops::resize(img, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), image::imageops::FilterType::Nearest)
}

/// How art fills its slot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    /// As large as fits, keeping its shape, whole pixels when it can.
    #[default]
    Contain,
    /// Its own size (one pixel per half cell), cut where it does not fit.
    Native,
    /// Fills the slot, shape or not.
    Stretch,
}

impl Fit {
    pub fn parse(s: &str) -> Fit {
        match s.trim().to_ascii_lowercase().as_str() {
            "native" | "none" | "original" => Fit::Native,
            "stretch" | "fill" => Fit::Stretch,
            _ => Fit::Contain,
        }
    }
}

/// Where in its slot art sits when it is smaller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    Center,
    Top,
    Bottom,
    Left,
    Right,
}

impl Anchor {
    pub fn parse(s: &str) -> Anchor {
        match s.trim().to_ascii_lowercase().as_str() {
            "top" => Anchor::Top,
            "bottom" => Anchor::Bottom,
            "left" => Anchor::Left,
            "right" => Anchor::Right,
            _ => Anchor::Center,
        }
    }
}

/// A slot's art.
#[derive(Clone, Debug, PartialEq)]
pub enum Art {
    Pixels(Sprite),
    Text(TextArt),
}

/// Pixel frames shown one after another.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub frames: Vec<Image>,
    /// Frames per second (0: the first frame only).
    pub fps: f32,
    pub fit: Fit,
    pub anchor: Anchor,
}

/// Text art in one colour.
#[derive(Clone, Debug, PartialEq)]
pub struct TextArt {
    pub frames: Vec<Vec<String>>,
    pub fps: f32,
    pub color: Option<Rgb>,
    pub anchor: Anchor,
}

impl Art {
    /// Size in cells it would like (pixel art: one pixel per column and
    /// half a row).
    pub fn natural_size(&self) -> (u16, u16) {
        match self {
            Art::Pixels(s) => s.frames.first().map(|f| (f.w as u16, f.h.div_ceil(2) as u16)).unwrap_or((0, 0)),
            Art::Text(t) => {
                let lines = t.frames.first().map(Vec::as_slice).unwrap_or(&[]);
                (lines.iter().map(|l| l.width()).max().unwrap_or(0) as u16, lines.len() as u16)
            }
        }
    }

    pub fn frame_count(&self) -> usize {
        match self {
            Art::Pixels(s) => s.frames.len(),
            Art::Text(t) => t.frames.len(),
        }
    }

    fn frame_at(fps: f32, count: usize, secs: f64) -> usize {
        if fps <= 0. || count <= 1 { 0 } else { ((secs * fps as f64) as usize) % count }
    }

    /// Draw into `area` at time `secs` (for animations).
    pub fn draw(&self, area: Rect, buf: &mut Buffer, secs: f64, fallback_bg: Rgb) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        match self {
            Art::Pixels(s) => {
                let Some(frame) = s.frames.get(Self::frame_at(s.fps, s.frames.len(), secs)) else { return };
                draw_pixels(frame, s.fit, s.anchor, area, buf, fallback_bg);
            }
            Art::Text(t) => {
                let Some(lines) = t.frames.get(Self::frame_at(t.fps, t.frames.len(), secs)) else { return };
                draw_text(lines, t.color, t.anchor, area, buf);
            }
        }
    }
}

/// The size `img` is drawn at in a slot of `cols × rows` cells (in pixels:
/// two per row).
pub fn fitted(img: &Image, fit: Fit, cols: u16, rows: u16) -> (u32, u32) {
    let (aw, ah) = (cols as u32, rows as u32 * 2);
    match fit {
        Fit::Native => (img.w, img.h),
        Fit::Stretch => (aw, ah),
        Fit::Contain => {
            if img.w == 0 || img.h == 0 {
                return (0, 0);
            }
            // Whole multiples keep pixel art crisp when there is room.
            let k = (aw / img.w).min(ah / img.h);
            if k >= 1 {
                return (img.w * k, img.h * k);
            }
            let s = (aw as f32 / img.w as f32).min(ah as f32 / img.h as f32);
            (((img.w as f32 * s) as u32).max(1), ((img.h as f32 * s) as u32).max(1))
        }
    }
}

fn place(anchor: Anchor, area: Rect, w: u16, h: u16) -> (u16, u16) {
    let cx = area.x + area.width.saturating_sub(w) / 2;
    let cy = area.y + area.height.saturating_sub(h) / 2;
    match anchor {
        Anchor::Center => (cx, cy),
        Anchor::Top => (cx, area.y),
        Anchor::Bottom => (cx, area.y + area.height.saturating_sub(h)),
        Anchor::Left => (area.x, cy),
        Anchor::Right => (area.x + area.width.saturating_sub(w), cy),
    }
}

fn cell_bg(buf: &Buffer, x: u16, y: u16, fallback: Rgb) -> Color {
    match buf.cell((x, y)).map(|c| c.bg) {
        Some(Color::Reset) | None => fallback.color(),
        Some(c) => c,
    }
}

/// Pixels as half blocks.
pub fn draw_pixels(img: &Image, fit: Fit, anchor: Anchor, area: Rect, buf: &mut Buffer, fallback_bg: Rgb) {
    let (pw, ph) = fitted(img, fit, area.width, area.height);
    if pw == 0 || ph == 0 {
        return;
    }
    let img = if (pw, ph) == (img.w, img.h) { img.clone() } else { img.scaled(pw, ph) };
    let (cw, ch) = ((pw as u16).min(area.width), (ph.div_ceil(2) as u16).min(area.height));
    let (x0, y0) = place(anchor, area, cw, ch);
    for row in 0..ch {
        for col in 0..cw {
            let (x, y) = (x0 + col, y0 + row);
            let top = img.get(col as u32, row as u32 * 2);
            let bottom = img.get(col as u32, row as u32 * 2 + 1);
            let under = cell_bg(buf, x, y, fallback_bg);
            let Some(cell) = buf.cell_mut((x, y)) else { continue };
            match (top, bottom) {
                (None, None) => {}
                (Some(t), None) => {
                    cell.set_symbol("▀").set_fg(t.color()).set_bg(under);
                }
                (None, Some(b)) => {
                    cell.set_symbol("▄").set_fg(b.color()).set_bg(under);
                }
                (Some(t), Some(b)) if t == b => {
                    cell.set_symbol("█").set_fg(t.color()).set_bg(under);
                }
                (Some(t), Some(b)) => {
                    cell.set_symbol("▀").set_fg(t.color()).set_bg(b.color());
                }
            }
        }
    }
}

fn draw_text(lines: &[String], color: Option<Rgb>, anchor: Anchor, area: Rect, buf: &mut Buffer) {
    let w = lines.iter().map(|l| l.width()).max().unwrap_or(0) as u16;
    let h = lines.len() as u16;
    let (x0, y0) = place(anchor, area, w.min(area.width), h.min(area.height));
    for (i, line) in lines.iter().enumerate().take(area.height as usize) {
        let y = y0 + i as u16;
        let mut x = x0;
        for g in line.chars() {
            let gw = UnicodeWidthStr::width(g.encode_utf8(&mut [0; 4]) as &str) as u16;
            if x + gw > area.x + area.width {
                break;
            }
            if g != ' '
                && let Some(cell) = buf.cell_mut((x, y))
            {
                cell.set_char(g);
                if let Some(c) = color {
                    cell.set_fg(c.color());
                }
            }
            x += gw.max(1);
        }
    }
}

// ---- reading -----------------------------------------------------------------

/// Characters that are transparent in a pixel map unless the legend says
/// otherwise.
const CLEAR: &[char] = &['.', ' ', '_'];

/// A pixel map: `rows` of characters, each looked up in `legend`
/// (character → colour). Rows may differ in length (short ones are padded
/// with transparency).
pub fn pixel_map(rows: &str, legend: &HashMap<char, Paint>, lookup: &dyn Fn(&str) -> Option<Rgb>) -> Result<Image> {
    let lines: Vec<&str> = rows.lines().map(|l| l.trim_end()).skip_while(|l| l.trim().is_empty()).collect();
    let lines: Vec<&str> = {
        let mut v = lines;
        while v.last().is_some_and(|l| l.trim().is_empty()) {
            v.pop();
        }
        v
    };
    let w = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as u32;
    let h = lines.len() as u32;
    if w == 0 {
        bail!("the pixel map is empty");
    }
    let mut img = Image::new(w, h);
    for (y, line) in lines.iter().enumerate() {
        for (x, ch) in line.chars().enumerate() {
            let color = match legend.get(&ch) {
                Some(p) => p.resolve(lookup),
                None if CLEAR.contains(&ch) => None,
                None => bail!("pixel map: no colour for '{ch}' (row {}, add it to the legend)", y + 1),
            };
            img.set(x as u32, y as u32, color);
        }
    }
    Ok(img)
}

/// A PNG (or any still image the build reads), or every frame of a GIF.
pub fn load_picture(path: &Path) -> Result<Vec<Image>> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "gif" {
        use image::AnimationDecoder;
        let file = std::io::BufReader::new(std::fs::File::open(path).with_context(|| format!("open {}", path.display()))?);
        let decoder = image::codecs::gif::GifDecoder::new(file).with_context(|| format!("read {}", path.display()))?;
        let frames: Vec<Image> = decoder
            .into_frames()
            .take(MAX_FRAMES)
            .filter_map(|f| f.ok())
            .map(|f| Image::from_rgba(f.buffer()))
            .collect();
        if frames.is_empty() {
            bail!("{} has no frames", path.display());
        }
        return Ok(frames);
    }
    let img = image::open(path).with_context(|| format!("read {}", path.display()))?;
    Ok(vec![Image::from_rgba(&img.to_rgba8())])
}

/// Text art from a file: frames are separated by a line holding only `---`.
pub fn text_frames(text: &str) -> Vec<Vec<String>> {
    let mut frames = vec![vec![]];
    for line in text.lines() {
        if line.trim() == "---" {
            frames.push(vec![]);
        } else if let Some(f) = frames.last_mut() {
            f.push(line.trim_end().replace('\t', "    "));
        }
    }
    frames.retain(|f| f.iter().any(|l| !l.trim().is_empty()));
    frames
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legend() -> HashMap<char, Paint> {
        HashMap::from([('o', Paint::parse("accent")), ('y', Paint::parse("#ffff00"))])
    }

    #[test]
    fn pixel_maps_follow_the_palette() {
        let lookup = |n: &str| (n == "accent").then_some(Rgb(255, 0, 0));
        let img = pixel_map("\n.o.\noyo\n", &legend(), &lookup).unwrap();
        assert_eq!((img.w, img.h), (3, 2));
        assert_eq!(img.get(0, 0), None);
        assert_eq!(img.get(1, 0), Some(Rgb(255, 0, 0)));
        assert_eq!(img.get(1, 1), Some(Rgb(255, 255, 0)));
        assert!(pixel_map("oz", &legend(), &lookup).unwrap_err().to_string().contains("'z'"));
    }

    #[test]
    fn half_blocks_carry_two_pixels() {
        let lookup = |_: &str| Some(Rgb(1, 2, 3));
        let img = pixel_map("oy\no.", &legend(), &lookup).unwrap();
        let area = Rect::new(0, 0, 2, 1);
        let mut buf = Buffer::empty(area);
        draw_pixels(&img, Fit::Native, Anchor::Center, area, &mut buf, Rgb(9, 9, 9));
        let a = &buf[(0, 0)];
        assert_eq!((a.symbol(), a.fg), ("█", Color::Rgb(1, 2, 3)));
        let b = &buf[(1, 0)];
        assert_eq!((b.symbol(), b.fg, b.bg), ("▀", Color::Rgb(255, 255, 0), Color::Rgb(9, 9, 9)));
    }

    #[test]
    fn contain_scales_by_whole_pixels() {
        let img = Image::new(10, 8);
        assert_eq!(fitted(&img, Fit::Contain, 30, 12), (30, 24));
        assert_eq!(fitted(&img, Fit::Contain, 5, 2), (5, 4));
        assert_eq!(fitted(&img, Fit::Native, 5, 2), (10, 8));
    }

    #[test]
    fn text_art_frames_split_on_dashes() {
        let f = text_frames(" /\\\n/__\\\n---\n \\/\n");
        assert_eq!(f.len(), 2);
        assert_eq!(f[0], vec![" /\\", "/__\\"]);
    }
}

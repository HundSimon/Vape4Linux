//! Helpers shared by the entity render modules (NameTags, ItemESP, Tracers, Arrows, Indicators):
//! colour values from RGB, `§` formatted text, world labels projected onto the HUD, and the
//! number formats of the Java.

use mod_api::client::hud_layout::PoseOp;
use mod_api::{Camera, ClientHost, DrawContext, GuiDraw, Text};

use crate::core::value::ColorValue;
use crate::render::screen;

/// `java.awt.Color.RGBtoHSB`.
pub fn rgb_to_hsb(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let sat = if max == 0.0 { 0.0 } else { d / max };
    let hue = if d == 0.0 {
        0.0
    } else {
        let h = if max == r {
            (g - b) / d
        } else if max == g {
            2.0 + (b - r) / d
        } else {
            4.0 + (r - g) / d
        };
        (h / 6.0).rem_euclid(1.0)
    };
    (hue, sat, max)
}

/// A colour value defaulting to `Color(r, g, b, a)`.
pub fn rgba(id: &'static str, name: &'static str, rgb: [u8; 3], a: u8) -> ColorValue {
    let (h, s, b) = rgb_to_hsb(rgb[0], rgb[1], rgb[2]);
    ColorValue::new(id, name, h, s, b, f32::from(a) / 255.0)
}

/// `java.awt.Color.HSBtoRGB` as opaque ARGB; the hue wraps (floor), so a negative hue is fine.
pub fn hsb_argb(hue: f32, sat: f32, bri: f32) -> u32 {
    crate::render::hsb(hue - hue.floor(), sat, bri)
}

/// The Java's `NumberFormat(1)`: one decimal, a trailing `.0` dropped.
pub fn fmt1(x: f32) -> String {
    let s = format!("{x:.1}");
    s.strip_suffix(".0").map_or(s.clone(), str::to_owned)
}

/// Rounds to the nearest half (`floor((x + 0.25) / 0.5) * 0.5`).
pub fn half_round(x: f32) -> f32 {
    ((x + 0.25) / 0.5).floor() * 0.5
}

/// Colour of a `§` code (`0-9a-f`).
fn code_color(c: char) -> Option<u32> {
    const TABLE: [u32; 16] = [
        0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA, 0x555555, 0x5555FF, 0x55FF55,
        0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
    ];
    c.to_digit(16).map(|i| 0xFF00_0000 | TABLE[i as usize])
}

/// Splits text with `§` codes into coloured runs; other style codes are dropped.
pub fn segments(text: &str, base: u32) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut color = base;
    let mut cur = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '§' {
            cur.push(c);
            continue;
        }
        let Some(code) = chars.next() else { break };
        let code = code.to_ascii_lowercase();
        let next = if code == 'r' { Some(base) } else { code_color(code) };
        if let Some(next) = next {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), color));
            }
            color = next;
        }
    }
    if !cur.is_empty() {
        out.push((cur, color));
    }
    out
}

/// Width of `text` at scale 1, without its codes.
pub fn plain_width(draw: &dyn DrawContext, text: &str) -> f32 {
    segments(text, 0).iter().map(|(s, _)| draw.text_width(s)).sum()
}

/// `text` (plain, no codes) with its top-left at `at`, scaled by `k`.
pub fn scaled_text(draw: &mut dyn DrawContext, text: &str, at: [f32; 2], k: f32, color: u32, shadow: bool) {
    let ops = [
        GuiDraw::Push(vec![PoseOp::Translate(at[0], at[1]), PoseOp::Scale(k, k)]),
        GuiDraw::Text { text: Text::literal(text.to_owned()), x: 0, y: 0, color, shadow },
        GuiDraw::Pop,
    ];
    let _ = draw.gui_paint(&ops);
}

/// Text with `§` codes, scaled by `k`; `base` is the colour before any code.
pub fn rich_text(draw: &mut dyn DrawContext, text: &str, at: [f32; 2], k: f32, base: u32, shadow: bool) {
    let mut x = at[0];
    for (seg, color) in segments(text, base) {
        let w = draw.text_width(&seg) * k;
        // Colour codes carry no alpha: keep the base alpha.
        let color = (color & 0x00FF_FFFF) | (base & 0xFF00_0000);
        scaled_text(draw, &seg, [x, at[1]], k, color, shadow);
        x += w;
    }
}

/// GUI pixels per text pixel of a world label `dist` blocks away (`_shared.md` section 4).
pub fn label_scale(cam: &Camera, gui_height: f32, dist: f64, auto: bool, user: f64) -> f32 {
    let tag = if auto { 0.016_666_668 * (dist / 5.0).max(2.0) * user } else { 0.033_333_35 * user };
    let half_fov = f64::from(cam.fov_degrees).to_radians() / 2.0;
    let per_unit = f64::from(gui_height) / (2.0 * dist.max(0.1) * half_fov.tan().max(0.01));
    (tag * per_unit) as f32
}

/// Where a world point lands on the HUD and how far it is from the camera.
pub fn anchor(host: &dyn ClientHost, cam: &Camera, at: [f64; 3], size: [f32; 2]) -> Option<([f32; 2], f64)> {
    let p = screen::to_gui(host, at, size)?;
    let d = ((at[0] - cam.position[0]).powi(2) + (at[1] - cam.position[1]).powi(2) + (at[2] - cam.position[2]).powi(2))
        .sqrt();
    Some((p, d))
}

/// A backed world label (`RenderUtil.U`): lines centred on `at` (the bottom centre of the box), `k` GUI pixels
/// per text pixel. `fill`/`border` are ARGB, a zero alpha draws nothing.
pub struct Label<'a> {
    pub lines: &'a [String],
    pub fill: u32,
    pub border: Option<u32>,
    pub color: u32,
}

pub const FONT_HEIGHT: f32 = 9.0;

impl Label<'_> {
    pub fn draw(&self, draw: &mut dyn DrawContext, at: [f32; 2], k: f32) {
        if self.lines.is_empty() {
            return;
        }
        let half = self.lines.iter().map(|l| plain_width(draw, l)).fold(0.0, f32::max) / 2.0;
        let n = self.lines.len() as f32;
        let top = -(FONT_HEIGHT * n - 1.0);
        let rect = [at[0] + (-half - 2.0) * k, at[1] + top * k, (half * 2.0 + 4.0) * k, (2.0 - top) * k];
        if self.fill >> 24 != 0 {
            draw.fill(rect, self.fill);
        }
        if let Some(border) = self.border {
            crate::render::gui::outline(draw, rect, k.max(1.0), border);
        }
        for (i, line) in self.lines.iter().enumerate() {
            let w = plain_width(draw, line);
            let y = top + 2.0 + FONT_HEIGHT * i as f32;
            rich_text(draw, line, [at[0] - w / 2.0 * k, at[1] + y * k], k, self.color, false);
        }
    }
}

/// Roman numeral for an effect level (1..=10 handled, else the number).
pub fn roman(n: i32) -> String {
    const T: [&str; 11] = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
    usize::try_from(n).ok().and_then(|i| T.get(i)).map_or_else(|| n.to_string(), |s| (*s).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsb_round_trip() {
        let (h, s, b) = rgb_to_hsb(36, 191, 100);
        assert!((h - 0.402_150_5).abs() < 1e-4 && (s - 0.811_518_3).abs() < 1e-4 && (b - 0.749_019_6).abs() < 1e-4);
        assert_eq!(hsb_argb(-0.2, 1.0, 1.0), hsb_argb(0.8, 1.0, 1.0));
    }

    #[test]
    fn formats() {
        assert_eq!(fmt1(5.0), "5");
        assert_eq!(fmt1(4.5), "4.5");
        assert_eq!(half_round(9.9), 10.0);
        assert_eq!(half_round(9.6), 9.5);
    }

    #[test]
    fn codes() {
        let s = segments("§a[§f12§a]§r x", 0xFF00_0001);
        assert_eq!(s.len(), 4);
        assert_eq!(s[0], ("[".to_owned(), 0xFF55_FF55));
        assert_eq!(s[3], (" x".to_owned(), 0xFF00_0001));
        assert_eq!(roman(2), "II");
    }
}

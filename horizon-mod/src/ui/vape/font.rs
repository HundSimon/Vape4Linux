//! Vape's GUI fonts and icons, baked by `tools/fontbake` into atlases drawn 1:1 in physical pixels
//! (see `paint`). Every glyph is stored at four horizontal sub-pixel phases.

use super::font_data;

/// One phase of a glyph: its atlas rectangle and its offset from the pen's whole pixel (x) and
/// the text's top (y).
#[derive(Clone, Copy)]
pub struct Quad {
    pub u: u16,
    pub v: u16,
    pub w: u8,
    pub h: u8,
    pub x: i8,
    pub y: i8,
}

#[derive(Clone, Copy)]
pub struct Glyph {
    /// Pen advance in physical pixels.
    pub advance: f32,
    pub quads: [Quad; 4],
}

#[allow(dead_code)]
pub struct FontData {
    pub texture: &'static str,
    pub size: [i32; 2],
    /// Vape's `getHeight`: the size times 0.6, in physical pixels.
    pub height: f32,
    pub ascent: f32,
    /// Code points 32 to 126.
    pub glyphs: [Glyph; 95],
}

impl FontData {
    pub fn glyph(&self, c: char) -> &Glyph {
        let i = (c as u32).wrapping_sub(32) as usize;
        self.glyphs.get(i).unwrap_or(&self.glyphs[0])
    }

    /// Width in physical pixels (`SmoothFontRenderer.getStringWidth`).
    pub fn width(&self, text: &str) -> f32 {
        text.chars().map(|c| self.glyph(c).advance).sum()
    }
}

/// A pre-scaled icon in `icons.png`.
#[derive(Clone, Copy)]
pub struct Icon {
    pub u: i32,
    pub v: i32,
    pub w: i32,
    pub h: i32,
}

pub const ICON_TEXTURE: &str = "openvape:gui/font/icons";

/// Proxima Nova regular by size, then bold.
pub fn regular(size: u32) -> &'static FontData {
    match size {
        0..=16 => &font_data::R16,
        17..=18 => &font_data::R18,
        19..=20 => &font_data::R20,
        21..=22 => &font_data::R22,
        23..=24 => &font_data::R24,
        25..=26 => &font_data::R26,
        _ => &font_data::R28,
    }
}

pub fn bold(size: u32) -> &'static FontData {
    match size {
        0..=18 => &font_data::B18,
        19..=20 => &font_data::B20,
        21..=22 => &font_data::B22,
        23..=24 => &font_data::B24,
        _ => &font_data::B26,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths() {
        // "AimAssist" in the 26 font is about 60 px wide, as the reference client draws it.
        let w = regular(26).width("AimAssist");
        assert!((w - 59.8).abs() < 0.5, "{w}");
        assert_eq!(regular(26).glyph('\u{e9}').advance, regular(26).glyph(' ').advance);
    }
}

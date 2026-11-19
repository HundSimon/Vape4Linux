//! Drawing in physical pixels of a GUI-scale-2 window ("design pixels"): everything is queued as
//! `GuiDraw`s under a pose that halves it, so a design pixel lands on one physical pixel at GUI
//! scale 2 (the scale the layout was measured at) and scales with the GUI otherwise.

use mod_api::client::hud_layout::{Blend, GuiDraw, PoseOp};
use mod_api::DrawContext;

use super::font::{FontData, Icon, ICON_TEXTURE};

enum Op {
    Draw(GuiDraw),
    Clip([i32; 4]),
    Unclip,
}

/// Design pixels per GUI pixel.
pub const DESIGN: f32 = 2.0;

#[derive(Default)]
pub struct Painter {
    ops: Vec<Op>,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

pub fn alpha(argb: u32, a: f32) -> u32 {
    let base = (argb >> 24) as f32 / 255.0;
    let a = (base * a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (argb & 0x00FF_FFFF) | a << 24
}

/// Coverage of pixel `(px, py)` (its top left corner) by a disc of radius `r` at `(cx, cy)`,
/// 4x4 samples.
fn coverage(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let mut n = 0;
    for i in 0..4 {
        for j in 0..4 {
            let dx = px + (i as f32 + 0.5) / 4.0 - cx;
            let dy = py + (j as f32 + 0.5) / 4.0 - cy;
            if dx * dx + dy * dy <= r * r {
                n += 1;
            }
        }
    }
    n as f32 / 16.0
}

impl Painter {
    fn push(&mut self, d: GuiDraw) {
        self.ops.push(Op::Draw(d));
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, argb: u32) {
        if w > 0 && h > 0 && argb >> 24 != 0 {
            self.push(GuiDraw::Fill { x0: x, y0: y, x1: x + w, y1: y + h, color: argb });
        }
    }

    /// A rectangle with anti-aliased corners of radius `r`; `corners` bits: 1 top left, 2 top
    /// right, 4 bottom right, 8 bottom left.
    pub fn rrect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, argb: u32, corners: u8) {
        let r = r.min(w / 2).min(h / 2).max(0);
        if r == 0 || corners == 0 {
            self.fill(x, y, w, h, argb);
            return;
        }
        let (tl, tr, br, bl) = (corners & 1 != 0, corners & 2 != 0, corners & 4 != 0, corners & 8 != 0);
        // Rows of the top band, middle, bottom band, each cut where a rounded corner is.
        self.fill(x, y + r, w, h - 2 * r, argb);
        let top_l = if tl { r } else { 0 };
        let top_r = if tr { r } else { 0 };
        self.fill(x + top_l, y, w - top_l - top_r, r, argb);
        if !tl {
            // square corner pixels are in the band already
        }
        let bot_l = if bl { r } else { 0 };
        let bot_r = if br { r } else { 0 };
        self.fill(x + bot_l, y + h - r, w - bot_l - bot_r, r, argb);
        let rf = r as f32;
        let mut corner = |ox: i32, oy: i32, cx: f32, cy: f32| {
            for j in 0..r {
                for i in 0..r {
                    let (px, py) = (ox + i, oy + j);
                    let c = coverage(px as f32, py as f32, cx, cy, rf);
                    if c > 0.0 {
                        self.fill(px, py, 1, 1, alpha(argb, c));
                    }
                }
            }
        };
        if tl {
            corner(x, y, (x + r) as f32, (y + r) as f32);
        }
        if tr {
            corner(x + w - r, y, (x + w - r) as f32, (y + r) as f32);
        }
        if br {
            corner(x + w - r, y + h - r, (x + w - r) as f32, (y + h - r) as f32);
        }
        if bl {
            corner(x, y + h - r, (x + r) as f32, (y + h - r) as f32);
        }
    }

    /// Vape's frame shadow: about 10 px on the top and sides, a trace below.
    pub fn shadow(&mut self, x: i32, y: i32, w: i32, h: i32) {
        for d in 1..=10 {
            let a = (0.21 - 0.022 * (d - 1) as f32).max(0.0);
            let c = alpha(0xFF00_0000, a);
            self.fill(x - d, y - d, w + 2 * d, 1, c);
            self.fill(x - d, y - d + 1, 1, h + d - 1, c);
            self.fill(x + w + d - 1, y - d + 1, 1, h + d - 1, c);
        }
        self.fill(x, y + h, w, 1, alpha(0xFF00_0000, 0.05));
    }

    pub fn icon(&mut self, icon: &Icon, x: i32, y: i32, argb: u32) {
        let [tw, th] = super::icon_data::ATLAS;
        self.push(GuiDraw::Blit {
            texture: ICON_TEXTURE.into(),
            blend: Blend::Textured,
            x,
            y,
            w: icon.w,
            h: icon.h,
            uv: [icon.u as f32, icon.v as f32],
            src: [icon.w, icon.h],
            tex: [tw, th],
            color: argb,
        });
    }

    /// Text with its top at `y` and pen starting at `x`; returns the pen's end.
    pub fn text(&mut self, font: &'static FontData, text: &str, x: f32, y: i32, argb: u32) -> f32 {
        let mut pen = x;
        for c in text.chars() {
            let g = font.glyph(c);
            let mut base = pen.floor();
            let mut phase = ((pen - base) * 4.0).round() as i32;
            if phase == 4 {
                base += 1.0;
                phase = 0;
            }
            let q = g.quads[phase as usize];
            if q.w > 0 {
                self.push(GuiDraw::Blit {
                    texture: font.texture.into(),
                    blend: Blend::Textured,
                    x: base as i32 + i32::from(q.x),
                    y: y + i32::from(q.y),
                    w: i32::from(q.w),
                    h: i32::from(q.h),
                    uv: [f32::from(q.u), f32::from(q.v)],
                    src: [i32::from(q.w), i32::from(q.h)],
                    tex: font.size,
                    color: argb,
                });
            }
            pen += g.advance;
        }
        pen
    }

    /// Text cut with "..." to fit `max` pixels.
    pub fn text_fit(&mut self, font: &'static FontData, text: &str, x: f32, y: i32, max: f32, argb: u32) {
        if font.width(text) <= max {
            self.text(font, text, x, y, argb);
            return;
        }
        let dots = font.width("...");
        let mut s = String::new();
        let mut w = 0.0;
        for c in text.chars() {
            let a = font.glyph(c).advance;
            if w + a + dots > max {
                break;
            }
            w += a;
            s.push(c);
        }
        s.push_str("...");
        self.text(font, &s, x, y, argb);
    }

    pub fn clip(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.ops.push(Op::Clip([x, y, w, h]));
    }

    pub fn unclip(&mut self) {
        self.ops.push(Op::Unclip);
    }

    /// Hands everything to the draw context, in order.
    pub fn flush(&mut self, draw: &mut dyn DrawContext) {
        let scale = 1.0 / DESIGN;
        let mut batch = vec![GuiDraw::Push(vec![PoseOp::Scale(scale, scale)])];
        let send = |draw: &mut dyn DrawContext, batch: &mut Vec<GuiDraw>| {
            if batch.len() > 1 {
                batch.push(GuiDraw::Pop);
                let _ = draw.gui_paint(batch);
            }
            batch.truncate(0);
            batch.push(GuiDraw::Push(vec![PoseOp::Scale(scale, scale)]));
        };
        for op in self.ops.drain(..) {
            match op {
                Op::Draw(d) => batch.push(d),
                Op::Clip([x, y, w, h]) => {
                    send(draw, &mut batch);
                    let _ = draw.push_clip([x as f32 * scale, y as f32 * scale, w as f32 * scale, h as f32 * scale]);
                }
                Op::Unclip => {
                    send(draw, &mut batch);
                    let _ = draw.pop_clip();
                }
            }
        }
        send(draw, &mut batch);
    }
}

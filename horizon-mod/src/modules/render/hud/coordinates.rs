//! Coords (`module/render/hud/CoordinatesHudModule.java`, spec `render/hud/Coordinates.md`): the
//! rounded XYZ position, direction arrows and the biome, laid out horizontally or vertically.

use mod_api::{ClientHost, DrawContext, Host};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ModeValue, ValueRef};
use crate::render::with_alpha;
use crate::ui::frame::{self, Frames, FOREGROUND, GREEN, RED};

const FRAME: &str = "CoordinateFrame";
/// Theme `J.Y`.
const BIOME: u32 = 0xFFFF_A054;
const FAINT: u32 = 0x33FF_FFFF;
/// Theme `J.i` at alpha 145.
const ARROW_BOX: u32 = 0x911A_191A;

static INFO: ModuleInfo = ModuleInfo {
    name: "Coords",
    category: Category::Render,
    description: "Shows your current XYZ coordinates",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct CoordinatesHud {
    display: ModeValue,
    background: BoolValue,
    /// `content_width` of the previous frame (horizontal layout).
    content_width: f32,
}

impl Default for CoordinatesHud {
    fn default() -> Self {
        Self {
            display: ModeValue::new("Display Type", "Display Type", &["Horizontal", "Vertical"], 0),
            background: BoolValue::new("Render background", "Render background", true),
            content_width: 100.0,
        }
    }
}

/// `+X` and `+Z` flags from the compass heading (0..360).
pub fn directions(heading: f32) -> (bool, bool) {
    (heading > 0.0 && heading < 180.0, heading > 90.0 && heading < 270.0)
}

/// Compass heading of a yaw, as the Compass module computes it.
fn heading(yaw: f32) -> f32 {
    (yaw + 180.0).rem_euclid(360.0)
}

struct Painter<'a> {
    frames: &'a Frames,
    background: bool,
}

impl Painter<'_> {
    fn text(&self, draw: &mut dyn DrawContext, s: &str, at: [f32; 2], scale: f32, color: u32) {
        let c = self.frames.alpha(color);
        let at = [at[0].trunc(), at[1]];
        if !self.background {
            frame::text(draw, s, [at[0] + 0.5, at[1] + 0.5], scale, self.frames.alpha(0x8000_0000), false);
        }
        frame::text(draw, s, at, scale, c, false);
    }

    fn arrow(&self, draw: &mut dyn DrawContext, cx: f32, cy: f32, positive: bool) {
        let (ox, oy) = (cx - 4.0, cy - 4.0);
        draw.fill([ox, oy, 8.0, 8.0], self.frames.alpha(ARROW_BOX));
        let (pts, color) = if positive {
            ([(1.8, 4.5), (4.0, 2.5), (5.7, 4.5)], GREEN)
        } else {
            ([(1.8, 3.0), (5.7, 3.0), (4.0, 5.0)], RED)
        };
        let q = |i: usize| [ox + pts[i].0, oy + pts[i].1];
        draw.quad([q(0), q(1), q(2), q(2)], self.frames.alpha(color));
    }

    fn divider(&self, draw: &mut dyn DrawContext, rect: [f32; 4]) {
        draw.fill(rect, self.frames.alpha(FAINT));
    }
}

impl Module for CoordinatesHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Mode(&mut self.display), ValueRef::Bool(&mut self.background)]
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        let block = [me.pos[0].floor() as i32, me.pos[1].floor() as i32, me.pos[2].floor() as i32];
        let biome = me.level.client_biome(h, block).unwrap_or_default();
        let biome = biome.rsplit(':').next().unwrap_or("").replace('_', " ");
        let vals = [me.pos[0].round() as i64, me.pos[1].round() as i64, me.pos[2].round() as i64].map(|v| v.to_string());
        let (px, pz) = directions(heading(me.rotation.0));
        let vertical = self.display.is("Vertical");
        let size = if vertical { [70.0, 90.0] } else { [self.content_width + 12.0, 35.0] };
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [4.0, 60.0], size, screen);
        let bg = self.background.get();
        cx.frames.background(draw, [p[0], p[1], size[0], size[1]], bg);
        let fg = FOREGROUND;
        let (x, y) = (p[0], p[1]);
        let paint = Painter { frames: &cx.frames, background: bg };
        if vertical {
            let rh = 22.5;
            let (lab, val) = (0.7, 1.1);
            let rows = [("X", 0.5, Some(px)), ("Y", 1.5, None), ("Z", 2.5, Some(pz))];
            for (i, (name, k, arrow)) in rows.iter().enumerate() {
                let ry = y + rh * k;
                paint.text(draw, name, [x + 8.0, ry], lab, fg);
                let w = frame::text_width(draw, name, lab);
                paint.text(draw, &vals[i], [x + 8.0 + w + 2.5, ry - 2.5], val, fg);
                if let Some(pos) = arrow {
                    paint.arrow(draw, x + if i == 0 { 58.0 } else { 58.0 }, ry + 1.5, *pos);
                }
            }
            for r in 1..3 {
                paint.divider(draw, [x + 8.0, y + rh * r as f32 + 1.5, 55.0, 1.0]);
            }
            let by = y + rh * 3.5 - 2.5;
            paint.text(draw, "BIOME:", [x + 8.0, by], lab, fg);
            let w = frame::text_width(draw, "BIOME:", lab);
            paint.text(draw, &biome, [x + 8.0 + w + 4.0, by], lab, BIOME);
        } else {
            let (lab, val) = (0.75, 1.2);
            let hh = size[1] / 2.0;
            let zero = frame::text_width(draw, "0", val);
            let mut off = 10.0;
            for (i, name) in ["X", "Y", "Z"].iter().enumerate() {
                paint.text(draw, name, [x + off, y + hh / 2.0 + 2.5], lab, fg);
                off += frame::text_width(draw, name, lab) + 2.5;
                paint.text(draw, &vals[i], [x + off, y + hh / 2.0], val, fg);
                off += (5.0 + zero * vals[i].chars().count() as f32).max(22.0);
                match i {
                    0 | 1 => {
                        if i == 0 {
                            paint.arrow(draw, x + off, y + hh / 2.0 + 4.0, px);
                            off += 10.0;
                        }
                        paint.divider(draw, [(x + off).trunc(), (y + hh / 2.0).trunc(), 8.0, 1.2]);
                        off += 10.0;
                    }
                    _ => paint.arrow(draw, x + off, y + hh / 2.0 + 4.0, pz),
                }
            }
            self.content_width = off;
            let by = y + hh * 1.5 - 2.5;
            paint.text(draw, "BIOME:", [x + 10.0, by], lab, fg);
            let w = frame::text_width(draw, "BIOME: ", lab);
            paint.text(draw, &biome, [x + 10.0 + w, by], lab, BIOME);
        }
        let _ = with_alpha;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_flags() {
        assert_eq!(directions(180.0), (false, true));
        assert_eq!(directions(179.0), (true, true));
        assert_eq!(directions(0.0), (false, false));
        assert_eq!(directions(90.0), (true, false));
        assert_eq!(directions(270.0), (false, false));
        assert_eq!(directions(300.0), (false, false));
        assert_eq!(directions(120.0), (true, true));
    }

    #[test]
    fn heading_of_yaw() {
        assert_eq!(heading(0.0), 180.0);
        assert_eq!(heading(90.0), 270.0);
    }
}

//! Compass (`module/render/hud/CompassHudModule.java`, spec `render/hud/Compass.md`): a strip of
//! degree ticks around the player's heading. The sprites `compassbigpoint`, `compasssmallpoint` and
//! `compassarrow` are drawn as rectangles and a triangle: the mod ships no such textures.

use mod_api::{ClientHost, DrawContext};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};
use crate::ui::frame::{self, FOREGROUND, GREY};

const FRAME: &str = "CompassFrame";
const SIZE: [f32; 2] = [308.0, 30.0];
/// Half the visible range, degrees.
const SPAN: f32 = 70.0;
const CARDINAL: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

static INFO: ModuleInfo = ModuleInfo {
    name: "Compass",
    category: Category::Render,
    description: "Shows a compass indicating your direction",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct CompassHud {
    background: BoolValue,
}

impl Default for CompassHud {
    fn default() -> Self {
        Self { background: BoolValue::new("Render background", "Render background", true) }
    }
}

/// `heading = wrap(yaw) + 180`, 0..360: yaw 0 (south) is 180.
pub fn heading(yaw: f32) -> f32 {
    (yaw + 180.0).rem_euclid(360.0)
}

/// What a whole degree `a` (0..360) shows: a big point with a cardinal name, a small point with a
/// number every 15 degrees, a bare small point, or nothing.
#[derive(Debug, PartialEq)]
pub enum Tick {
    Big(&'static str),
    Small(Option<u32>),
}

pub fn tick(a: u32) -> Option<Tick> {
    if a % 45 == 0 {
        Some(Tick::Big(CARDINAL[(a / 45 % 8) as usize]))
    } else if a % 5 == 0 {
        Some(Tick::Small((a % 15 == 0).then_some(a)))
    } else {
        None
    }
}

impl Module for CompassHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.background)]
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [(screen[0] - SIZE[0]) / 2.0, 24.0], SIZE, screen);
        let bg = self.background.get();
        cx.frames.background(draw, [p[0], p[1], SIZE[0], SIZE[1]], bg);
        let head = heading(me.rotation.0);
        let per_degree = (SIZE[0] + 4.0) / (SPAN * 2.0);
        let ty = p[1] + SIZE[1] / 2.0;
        let fg = cx.frames.alpha(FOREGROUND);
        let grey = cx.frames.alpha(GREY);
        let label_bright = cx.frames.alpha(0xFFE6_E6E6);
        let clipped = draw.push_clip([p[0], p[1] - 10.0, SIZE[0], 40.0]).is_ok();
        let (start, end) = (head - SPAN, head + SPAN);
        let mut d = start.ceil() as i32;
        while d as f32 <= end {
            let a = d.rem_euclid(360) as u32;
            if let Some(t) = tick(a) {
                let tx = p[0] + (d as f32 - start) * per_degree;
                match t {
                    Tick::Big(name) => {
                        if !bg {
                            draw.fill([tx + 0.5, ty - 5.5, 1.5, 10.0], cx.frames.alpha(0x6400_0000));
                        }
                        draw.fill([tx, ty - 6.0, 1.5, 10.0], fg);
                        let w = frame::text_width(draw, name, 0.7);
                        frame::text(draw, name, [tx - w / 2.0, ty + 5.0], 0.7, if bg { fg } else { label_bright }, !bg);
                    }
                    Tick::Small(label) => {
                        draw.fill([tx, ty - 6.0, 1.0, 6.0], fg);
                        if let Some(n) = label {
                            let s = n.to_string();
                            let w = frame::text_width(draw, &s, 0.7);
                            frame::text(draw, &s, [tx - w / 2.0, ty + 5.0], 0.7, if bg { grey } else { label_bright }, !bg);
                        }
                    }
                }
            }
            d += 1;
        }
        if clipped {
            let _ = draw.pop_clip();
        }
        let centre = p[0] + SIZE[0] / 2.0 + 2.3;
        // Centre arrow, pointing down at the strip.
        let ay = p[1] - 2.5;
        draw.quad([[centre - 3.0, ay], [centre + 3.0, ay], [centre, ay + 5.0], [centre, ay + 5.0]], fg);
        let n = format!("{}", head as i32);
        let w = frame::text_width(draw, &n, 0.8);
        frame::text(draw, &n, [centre - w / 2.0, p[1] - 8.0 - 5.0], 0.8, label_bright, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings() {
        assert_eq!(heading(0.0), 180.0);
        assert_eq!(heading(179.0), 359.0);
        assert_eq!(heading(-180.0), 0.0);
        assert_eq!(heading(180.0), 0.0);
        assert_eq!(heading(540.0 + 90.0), 90.0);
        assert_eq!(heading(-90.0), 90.0);
    }

    #[test]
    fn ticks() {
        assert_eq!(tick(0), Some(Tick::Big("N")));
        assert_eq!(tick(135), Some(Tick::Big("SE")));
        assert_eq!(tick(15), Some(Tick::Small(Some(15))));
        assert_eq!(tick(20), Some(Tick::Small(None)));
        assert_eq!(tick(7), None);
    }
}

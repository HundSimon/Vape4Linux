//! Arrows (`module/render/Arrows.java`; spec `render/Arrows.md`): arrows at the edge of the
//! screen pointing at players outside your field of view.

use mod_api::{Camera, ClientHost, DrawContext};

use super::entity_kit::{rgba, scaled_text};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Kind};
use crate::core::value::{BoolValue, ColorValue, NumberValue, ValueRef};
use crate::render::{screen, with_alpha};

static INFO: ModuleInfo = ModuleInfo {
    name: "Arrows",
    category: Category::Render,
    description: "Draws arrows on screen when entities\nare out of your field of view.",
    default_key: None,
    visible_by_default: true,
    // (int) 6320396365828000318L
    color: 0xFFD9_0A3E,
};

pub struct Arrows {
    color: ColorValue,
    radius_scale: NumberValue,
    show_distance: BoolValue,
    scale_opacity: BoolValue,
}

impl Default for Arrows {
    fn default() -> Self {
        Self {
            color: rgba("Color", "Color", [255, 0, 0], 255),
            radius_scale: NumberValue::new("Radius Scale", "Radius Scale", 0.5, 0.0, 1.0, 0.05),
            show_distance: BoolValue::new("Show Distance", "Show Distance", false),
            scale_opacity: BoolValue::new("Scale Opacity", "Scale Opacity", false),
        }
    }
}

/// Degrees folded into -180..180.
pub fn wrap180(a: f32) -> f32 {
    let a = a.rem_euclid(360.0);
    if a > 180.0 { a - 360.0 } else { a }
}

/// The direction on the screen (degrees, 0 = right, 90 = down) from the crosshair to a world point:
/// the yaw and pitch the camera would have to turn by. Works behind the camera too.
pub fn screen_angle(cam: &Camera, at: [f64; 3]) -> f32 {
    let d = [at[0] - cam.position[0], at[1] - cam.position[1], at[2] - cam.position[2]];
    let yaw = (-d[0]).atan2(d[2]).to_degrees() as f32;
    let pitch = (-d[1]).atan2(d[0].hypot(d[2])).to_degrees() as f32;
    let right = wrap180(yaw - cam.yaw);
    let down = pitch - cam.pitch;
    down.atan2(right).to_degrees()
}

/// The point of the ellipse with radii `rx`, `ry` in direction `angle` (degrees).
pub fn ellipse_point(angle: f32, rx: f32, ry: f32) -> [f32; 2] {
    let (s, c) = angle.to_radians().sin_cos();
    let r = 1.0 / ((c / rx.max(0.01)).powi(2) + (s / ry.max(0.01)).powi(2)).sqrt();
    [c * r, s * r]
}

/// Corners of the arrow sprite at `at`, pointing along `angle` degrees.
pub fn arrow_quad(at: [f32; 2], angle: f32) -> [[f32; 2]; 4] {
    let (s, c) = angle.to_radians().sin_cos();
    let p = |x: f32, y: f32| [at[0] + x * c - y * s, at[1] + x * s + y * c];
    [p(8.0, 0.0), p(-6.0, -7.0), p(-2.0, 0.0), p(-6.0, 7.0)]
}

impl Module for Arrows {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Color(&mut self.color),
            ValueRef::Number(&mut self.radius_scale),
            ValueRef::Bool(&mut self.show_distance),
            ValueRef::Bool(&mut self.scale_opacity),
        ]
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let Some(cam) = host.camera() else { return };
        let size = draw.size();
        let (centre, base) = ([size[0] / 2.0, size[1] / 2.0], self.color.argb(cx.now));
        let radius = self.radius_scale.get() as f32;
        for t in &cx.positions.living {
            if t.kind != Kind::Player || targets::is_bot(t) || targets::is_teammate(host, t) || cx.social.is_friend(&t.name)
            {
                continue;
            }
            let at = cx.positions.lerp(t.entity, t.pos, cam.partial_tick);
            if let Some([x, y]) = screen::to_gui(host, at, size) {
                if x > 0.0 && x < size[0] && y > 0.0 && y < size[1] {
                    continue;
                }
            }
            let angle = screen_angle(&cam, at);
            let [ox, oy] = ellipse_point(angle, centre[0] * radius, centre[1] * radius);
            let pos = [centre[0] + ox, centre[1] + oy];
            let dist = t.distance;
            let step = ((dist * 1.5) as i32).min(255) as u8;
            let fade = if self.scale_opacity.get() { step } else { 0 };
            if self.show_distance.get() && step < 255 {
                let text = format!("{}m", dist as i32);
                let w = draw.text_width(&text) * 0.9;
                scaled_text(draw, &text, [pos[0] - w / 2.0, pos[1] + 9.0], 0.9, with_alpha(0xFFFF_FFFF, 255 - fade), true);
            }
            let alpha = if self.scale_opacity.get() { 255 - step } else { (base >> 24) as u8 };
            let shadow = arrow_quad([pos[0] + 1.0, pos[1] + 1.0], angle);
            draw.quad(shadow, with_alpha(0, alpha / 2));
            draw.quad(arrow_quad(pos, angle), with_alpha(base, alpha));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam() -> Camera {
        Camera {
            position: [0.0; 3],
            eye_height: 1.62,
            partial_tick: 1.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 70.0,
            near: 0.05,
            far: 256.0,
            view: [0.0; 16],
            projection: [0.0; 16],
            dimension: String::new(),
        }
    }

    #[test]
    fn angle_toward_targets() {
        let c = cam();
        // Yaw 0 looks along +z; -x is clockwise, to the right.
        assert!((screen_angle(&c, [-10.0, 0.0, 10.0]) - 0.0).abs() < 50.0);
        assert!(screen_angle(&c, [-10.0, 0.0, 0.0]).abs() < 1.0);
        assert!((screen_angle(&c, [10.0, 0.0, 0.0]).abs() - 180.0).abs() < 1.0);
        assert!((screen_angle(&c, [0.0, -10.0, 1.0]) - 90.0).abs() < 10.0);
    }

    #[test]
    fn ellipse() {
        let [x, y] = ellipse_point(0.0, 100.0, 50.0);
        assert!((x - 100.0).abs() < 1e-3 && y.abs() < 1e-3);
        let [x, y] = ellipse_point(90.0, 100.0, 50.0);
        assert!(x.abs() < 1e-3 && (y - 50.0).abs() < 1e-3);
    }
}

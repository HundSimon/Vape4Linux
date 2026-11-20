//! Tracers (`module/render/Tracers.java`; spec `render/Tracers.md`): lines from the crosshair to
//! players, animals and mobs.

use mod_api::{ClientHost, Host, RenderLevelStage, WorldDepth, WorldDrawContext, WorldLine, WorldRenderView};

use super::entity_kit::{hsb_argb, rgba};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Kind, Me, Target};
use crate::core::value::{BoolValue, ColorValue, RangeValue, ValueRef};
use crate::render::with_alpha;

static INFO: ModuleInfo = ModuleInfo {
    name: "Tracers",
    category: Category::Render,
    description: "",
    default_key: None,
    visible_by_default: true,
    // (int) 6957373267435107050L
    color: 0xFF44_B2EA,
};

pub struct Tracers {
    invisibles: BoolValue,
    color_by_distance: BoolValue,
    highlight_focusing: BoolValue,
    render_players: BoolValue,
    enemy_only: BoolValue,
    player_distance_check: BoolValue,
    player_distance: RangeValue,
    player_color: ColorValue,
    render_animals: BoolValue,
    animal_distance_check: BoolValue,
    animal_distance: RangeValue,
    animal_color: ColorValue,
    render_mobs: BoolValue,
    mob_distance_check: BoolValue,
    mob_distance: RangeValue,
    mob_color: ColorValue,
}

impl Default for Tracers {
    fn default() -> Self {
        Self {
            invisibles: BoolValue::new("Invisibles", "Invisibles", false),
            color_by_distance: BoolValue::new("Color by distance", "Color by distance", false),
            highlight_focusing: BoolValue::new("Highlight if focusing", "Highlight if focusing", false),
            render_players: BoolValue::new("Render Players", "Render Players", true),
            enemy_only: BoolValue::new("Render Players-Enemy Only", "Enemy Only", false),
            player_distance_check: BoolValue::new("Render Players-Distance Check", "Distance Check", false),
            player_distance: RangeValue::new(
                "Render Players-Distance Check-Player Distance",
                "Player Distance",
                (32.0, 256.0),
                0.0,
                256.0,
                1.0,
            ),
            player_color: rgba("Render Players-Player Color", "Player Color", [0, 150, 255], 255),
            render_animals: BoolValue::new("Render Animals", "Render Animals", false),
            animal_distance_check: BoolValue::new("Render Animals-Distance Check", "Distance Check", false),
            animal_distance: RangeValue::new(
                "Render Animals-Distance Check-Animal Distance",
                "Animal Distance",
                (32.0, 256.0),
                0.0,
                256.0,
                1.0,
            ),
            animal_color: rgba("Render Animals-Animal Color", "Animal Color", [255, 255, 255], 255),
            render_mobs: BoolValue::new("Render Mobs", "Render Mobs", false),
            mob_distance_check: BoolValue::new("Render Mobs-Distance Check", "Distance Check", false),
            mob_distance: RangeValue::new(
                "Render Mobs-Distance Check-Mob Distance",
                "Mob Distance",
                (32.0, 256.0),
                0.0,
                256.0,
                1.0,
            ),
            mob_color: rgba("Render Mobs-Mob Color", "Mob Color", [255, 154, 0], 255),
        }
    }
}

/// One tracer to draw.
struct Entry<'a> {
    t: &'a Target,
    color: u32,
    scale: f32,
    focused: bool,
}

/// `applyDistanceColors`: the colour of an entity `dist` blocks away, `median` being the middle
/// distance of all entries. Hue runs red to green up to the median; farther ones fade.
pub fn distance_color(dist: f32, median: f32) -> u32 {
    let median = median.max(0.001);
    let offset = ((dist / 3.0).round() * 3.0 - median / 3.0).trunc();
    let hue = if dist > median { 0.35 } else { 0.35 * (offset / median) };
    let alpha = if dist > median { ((255.0 / (dist / median)) as i32).max(150) } else { 255 };
    with_alpha(hsb_argb(hue, 1.0, 1.0), alpha.clamp(0, 255) as u8)
}

/// `RotationUtil.M(a, b)`: how far `b` is from where `a` looks (blocks): the point `a` yaw-aims at
/// at the distance of `b`, against `b`.
pub fn gaze_miss(a_yaw: f32, a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let rad = f64::from(a_yaw + 90.0).to_radians();
    let p = [a[0] + rad.cos() * d, a[2] + rad.sin() * d];
    ((p[0] - b[0]).powi(2) + (p[1] - b[2]).powi(2)).sqrt()
}

/// The camera's look direction as a unit vector.
pub fn look_dir(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

impl Tracers {
    fn entry<'a>(&self, t: &'a Target, host: &dyn ClientHost, cx: &Cx) -> Option<Entry<'a>> {
        if !self.invisibles.get() && t.invisible_without_equipment() {
            return None;
        }
        if targets::is_bot(t) {
            return None;
        }
        if self.enemy_only.get() && !targets::is_valid_default(t, host, cx.social, false) {
            return None;
        }
        let d = t.distance;
        let outside = |on: bool, r: &RangeValue| on && (d < r.low || d > r.high);
        let color = match t.kind {
            Kind::Player => {
                if !self.render_players.get() || outside(self.player_distance_check.get(), &self.player_distance) {
                    return None;
                }
                cx.social.color_for(&t.name).unwrap_or_else(|| self.player_color.argb(cx.now))
            }
            Kind::Mob => {
                if !self.render_mobs.get() || outside(self.mob_distance_check.get(), &self.mob_distance) {
                    return None;
                }
                self.mob_color.argb(cx.now)
            }
            _ => {
                if !self.render_animals.get() || outside(self.animal_distance_check.get(), &self.animal_distance) {
                    return None;
                }
                self.animal_color.argb(cx.now)
            }
        };
        Some(Entry { t, color, scale: 1.0, focused: false })
    }
}

impl Module for Tracers {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.invisibles),
            ValueRef::Bool(&mut self.color_by_distance),
            ValueRef::Bool(&mut self.highlight_focusing),
            ValueRef::Bool(&mut self.render_players),
            ValueRef::Bool(&mut self.enemy_only),
            ValueRef::Bool(&mut self.player_distance_check),
            ValueRef::Range(&mut self.player_distance),
            ValueRef::Color(&mut self.player_color),
            ValueRef::Bool(&mut self.render_animals),
            ValueRef::Bool(&mut self.animal_distance_check),
            ValueRef::Range(&mut self.animal_distance),
            ValueRef::Color(&mut self.animal_color),
            ValueRef::Bool(&mut self.render_mobs),
            ValueRef::Bool(&mut self.mob_distance_check),
            ValueRef::Range(&mut self.mob_distance),
            ValueRef::Color(&mut self.mob_color),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            "Render Players-Enemy Only" | "Render Players-Distance Check" | "Render Players-Player Color" => {
                self.render_players.get()
            }
            "Render Players-Distance Check-Player Distance" => {
                self.render_players.get() && self.player_distance_check.get()
            }
            "Render Animals-Distance Check" | "Render Animals-Animal Color" => self.render_animals.get(),
            "Render Animals-Distance Check-Animal Distance" => {
                self.render_animals.get() && self.animal_distance_check.get()
            }
            "Render Mobs-Distance Check" | "Render Mobs-Mob Color" => self.render_mobs.get(),
            "Render Mobs-Distance Check-Mob Distance" => self.render_mobs.get() && self.mob_distance_check.get(),
            _ => true,
        }
    }

    fn world(
        &mut self,
        host: &dyn ClientHost,
        stage: RenderLevelStage,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel {
            return;
        }
        let mut entries: Vec<Entry> = cx.positions.living.iter().filter_map(|t| self.entry(t, host, cx)).collect();
        if entries.is_empty() {
            return;
        }
        let h: &dyn Host = host;
        entries.sort_by(|a, b| a.t.distance.total_cmp(&b.t.distance));
        if self.color_by_distance.get() {
            let median = entries[entries.len() / 2].t.distance as f32;
            for e in &mut entries {
                e.color = distance_color(e.t.distance as f32, median);
            }
        }
        if self.highlight_focusing.get() {
            let me = Me::read(host);
            let focused: Vec<usize> = entries
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    let (Some(me), Some([yaw, _])) = (&me, e.t.entity.rotation(h)) else { return false };
                    gaze_miss(yaw, e.t.pos, me.pos) < 5.0
                })
                .map(|(i, _)| i)
                .collect();
            if !focused.is_empty() {
                for (i, e) in entries.iter_mut().enumerate() {
                    let visible = me.as_ref().is_some_and(|m| crate::core::targets::can_see(host, m, &e.t));
                    if !visible {
                        continue;
                    }
                    if focused.contains(&i) {
                        e.scale = 3.0;
                        e.focused = true;
                    } else {
                        e.scale = 0.75;
                    }
                }
            }
        }
        // TargetFilter's "Recolor visuals": a player's team colour wins over every other colour.
        for e in &mut entries {
            if e.t.kind == crate::core::targets::Kind::Player
                && let Some(rgb) = crate::core::teams::visual_color(&e.t.name)
            {
                e.color = 0xFF00_0000 | rgb;
            }
        }
        entries.reverse();

        let Some(cam) = host.camera() else { return };
        let dir = look_dir(cam.yaw, cam.pitch);
        let start = [view.camera[0] + dir[0], view.camera[1] + dir[1], view.camera[2] + dir[2]];
        let mut lines = Vec::new();
        for e in &entries {
            let at = cx.positions.lerp(e.t.entity, e.t.pos, view.partial_tick);
            let eye = e.t.entity.eye_height(h).unwrap_or(f64::from(e.t.bbox[1][1] - e.t.bbox[0][1]) * 0.85);
            let to = [at[0], at[1] + eye, at[2]];
            if e.focused {
                lines.push(WorldLine::new(start, to, 0xFF00_0000, e.scale * 1.5, WorldDepth::ThroughWalls));
            }
            lines.push(WorldLine::new(start, to, e.color, e.scale, WorldDepth::ThroughWalls));
        }
        crate::render::world::flush(draw, &lines, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_by_distance() {
        // Close entities are green-ish at full alpha, far ones fade but keep alpha >= 150.
        assert_eq!(distance_color(30.0, 30.0) >> 24, 255);
        assert_eq!(distance_color(300.0, 30.0) >> 24, 150);
        assert_eq!(distance_color(60.0, 30.0) >> 24, 150.max(255 / 2));
    }

    #[test]
    fn gaze() {
        // Looking along +z (yaw 0) misses a point on +z by 0... the formula as written walks along (cos(yaw+90), sin(yaw+90)).
        let m = gaze_miss(0.0, [0.0, 0.0, 0.0], [0.0, 0.0, 10.0]);
        assert!(m < 1e-9);
        assert!(gaze_miss(0.0, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]) > 5.0);
    }

    #[test]
    fn look() {
        let d = look_dir(0.0, 0.0);
        assert!((d[2] - 1.0).abs() < 1e-9);
        assert!((look_dir(0.0, 90.0)[1] + 1.0).abs() < 1e-9);
    }
}

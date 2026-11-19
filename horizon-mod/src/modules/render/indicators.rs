//! Indicators (`module/render/Indicators.java`, `module/render/proj/`; spec `render/Indicators.md`):
//! arrows at the edge of the screen toward projectiles that will pass near or hit you.

use mod_api::{
    ClientHost, ClipBlock, ClipFluid, DrawContext, EntityRef, Host, Identifier, ItemKey, LevelRef,
};

use super::arrows::{arrow_quad, ellipse_point, screen_angle};
use super::entity_kit::{rgba, scaled_text};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ColorValue, ModeValue, NumberValue, ValueRef};
use crate::render::world::Aabb;
use crate::render::{screen, with_alpha};

static INFO: ModuleInfo = ModuleInfo {
    name: "Indicators",
    category: Category::Render,
    description: "Draws arrows on screen when projectiles\nare nearby/hitting you.",
    default_key: None,
    visible_by_default: true,
    // (int) 68822152240924204L
    color: 0xFFFF_862C,
};

/// Projectiles are looked for this far from the player.
const RADIUS: f64 = 128.0;
const MAX_STEPS: usize = 200;
const ARROW_STEPS: usize = 100;
/// More projectiles than this are not simulated in one tick.
const MAX_TRACKED: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Proj {
    Arrow,
    Pearl,
    Potion,
    Egg,
    Snowball,
    Fireball,
}

impl Proj {
    pub fn from_type(id: &str) -> Option<Proj> {
        Some(match id.strip_prefix("minecraft:").unwrap_or(id) {
            "arrow" | "spectral_arrow" => Proj::Arrow,
            "ender_pearl" => Proj::Pearl,
            "potion" | "splash_potion" | "lingering_potion" => Proj::Potion,
            "egg" => Proj::Egg,
            "snowball" => Proj::Snowball,
            "fireball" | "small_fireball" | "dragon_fireball" => Proj::Fireball,
            _ => return None,
        })
    }

    fn color(self) -> u32 {
        match self {
            Proj::Arrow | Proj::Fireball => 0xFFFF_0000,
            Proj::Potion => 0xFFFF_42F9,
            Proj::Pearl => 0xFFAD_0CFF,
            Proj::Egg => 0xFFFF_EE9A,
            Proj::Snowball => 0xFFFF_FFFF,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Proj::Arrow => "minecraft:arrow",
            Proj::Pearl => "minecraft:ender_pearl",
            Proj::Potion => "minecraft:splash_potion",
            Proj::Egg => "minecraft:egg",
            Proj::Snowball => "minecraft:snowball",
            Proj::Fireball => "minecraft:fire_charge",
        }
    }
}

/// Where the segment `start..end` first enters `aabb`, as a fraction of the segment.
pub fn segment_box(start: [f64; 3], end: [f64; 3], aabb: Aabb) -> Option<f64> {
    let (mut near, mut far) = (0.0_f64, 1.0_f64);
    for i in 0..3 {
        let d = end[i] - start[i];
        if d.abs() < 1e-12 {
            if start[i] < aabb[0][i] || start[i] > aabb[1][i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((aabb[0][i] - start[i]) / d, (aabb[1][i] - start[i]) / d);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// `simulateThrownProjectile` / `simulateArrow`: steps the projectile and returns the closest it
/// gets to `player` (0 when it hits the player's box). `clip(from, to)` answers where the segment
/// meets a block.
pub fn simulate(
    mut pos: [f64; 3],
    mut motion: [f64; 3],
    steps: usize,
    player: [f64; 3],
    player_box: Aabb,
    mut clip: impl FnMut([f64; 3], [f64; 3]) -> Option<[f64; 3]>,
) -> f64 {
    let grown = crate::render::world::expand(player_box, 0.3);
    let mut closest = 1000.0_f64;
    for _ in 0..steps {
        let start = pos;
        let mut end = [pos[0] + motion[0], pos[1] + motion[1], pos[2] + motion[2]];
        let mut block_hit = false;
        if let Some(at) = clip(start, end) {
            end = at;
            block_hit = true;
        }
        if segment_box(start, end, grown).is_some() {
            return 0.0;
        }
        let next = if block_hit { end } else { [pos[0] + motion[0], pos[1] + motion[1], pos[2] + motion[2]] };
        let d = ((player[0] - next[0]).powi(2) + (player[1] - next[1]).powi(2) + (player[2] - next[2]).powi(2)).sqrt();
        closest = closest.min(d);
        if block_hit || next[1] < -128.0 {
            break;
        }
        pos = next;
        motion = [motion[0] * 0.99, motion[1] * 0.99 - 0.05, motion[2] * 0.99];
    }
    closest
}

struct Tracked {
    entity: EntityRef,
    kind: Proj,
    pos: [f64; 3],
    closest: f64,
}

pub struct Indicators {
    alert: ModeValue,
    uncommon: ColorValue,
    arrows: BoolValue,
    pearls: BoolValue,
    potions: BoolValue,
    eggs: BoolValue,
    snowballs: BoolValue,
    fireballs: BoolValue,
    radius_scale: NumberValue,
    show_distance: BoolValue,
    tracked: Vec<Tracked>,
    viewer: [f64; 3],
    icons: std::collections::HashMap<&'static str, Option<ItemKey>>,
}

impl Default for Indicators {
    fn default() -> Self {
        Self {
            alert: ModeValue::new("Alert Type", "Alert Type", &["Always", "Threat", "Hit Only"], 1),
            uncommon: rgba("Uncommon Projectile Color", "Uncommon Projectile Color", [255, 0, 0], 255),
            arrows: BoolValue::new("Show Arrows", "Show Arrows", true),
            pearls: BoolValue::new("Show Pearls", "Show Pearls", false),
            potions: BoolValue::new("Show Potions", "Show Potions", false),
            eggs: BoolValue::new("Show Eggs", "Show Eggs", true),
            snowballs: BoolValue::new("Show Snowballs", "Show Snowballs", true),
            fireballs: BoolValue::new("Show Fireballs", "Show Fireballs", true),
            radius_scale: NumberValue::new("Radius Scale", "Radius Scale", 0.15, 0.0, 1.0, 0.05),
            show_distance: BoolValue::new("Show Distance", "Show Distance", false),
            tracked: Vec::new(),
            viewer: [0.0; 3],
            icons: std::collections::HashMap::new(),
        }
    }
}

impl Indicators {
    fn enabled(&self, kind: Proj) -> bool {
        match kind {
            Proj::Arrow => self.arrows.get(),
            Proj::Pearl => self.pearls.get(),
            Proj::Potion => self.potions.get(),
            Proj::Egg => self.eggs.get(),
            Proj::Snowball => self.snowballs.get(),
            Proj::Fireball => self.fireballs.get(),
        }
    }

    fn collect(&mut self, host: &dyn ClientHost, cx: &Cx) {
        self.tracked.clear();
        let Some(me) = Me::read(host) else { return };
        self.viewer = me.pos;
        let h: &dyn Host = host;
        let Some(pbox) = me.entity.bounding_box(h) else { return };
        let [x, y, z] = me.pos;
        let found = me
            .level
            .entities_in(h, [x - RADIUS, y - RADIUS, z - RADIUS], [x + RADIUS, y + RADIUS, z + RADIUS])
            .unwrap_or_default();
        for e in found {
            if self.tracked.len() >= MAX_TRACKED {
                break;
            }
            let Some(kind) = e.kind(h).and_then(|k| Proj::from_type(&k.id(h))) else { continue };
            if !self.enabled(kind) {
                continue;
            }
            let (Some(pos), Some(motion)) = (e.position(h), e.velocity(h)) else { continue };
            // Stuck in the ground, or not moving sideways (fireballs excepted).
            if kind != Proj::Fireball {
                if e.on_ground(h).or_else(|| crate::core::local::seen(e.id()).map(|s| s.on_ground)) == Some(true) || motion[0].abs() + motion[2].abs() < 1e-4 {
                    continue;
                }
                if cx.positions.pair(e).is_some_and(|(old, cur)| old[0] == cur[0] && old[2] == cur[2]) {
                    continue;
                }
            }
            if kind == Proj::Fireball && ((pos[0] - x).powi(2) + (pos[2] - z).powi(2)).sqrt() > 1000.0 {
                continue;
            }
            let steps = if matches!(kind, Proj::Fireball | Proj::Arrow) { ARROW_STEPS } else { MAX_STEPS };
            let closest = simulate(pos, motion, steps, me.pos, pbox, |from, to| clip(me.level, h, from, to));
            if self.alert.is("Hit Only") && closest != 0.0 {
                continue;
            }
            self.tracked.push(Tracked { entity: e, kind, pos, closest });
        }
    }

    fn icon(&mut self, host: &dyn ClientHost, kind: Proj) -> Option<ItemKey> {
        let name = kind.icon();
        *self.icons.entry(name).or_insert_with(|| host.item_key(&Identifier::parse_namespaced(name)?))
    }
}

fn clip(level: LevelRef, h: &dyn Host, from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]> {
    level.clip(h, from, to, ClipBlock::Collider, ClipFluid::None).filter(|hit| !hit.miss).map(|hit| hit.location)
}

impl Module for Indicators {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.alert),
            ValueRef::Color(&mut self.uncommon),
            ValueRef::Bool(&mut self.arrows),
            ValueRef::Bool(&mut self.pearls),
            ValueRef::Bool(&mut self.potions),
            ValueRef::Bool(&mut self.eggs),
            ValueRef::Bool(&mut self.snowballs),
            ValueRef::Bool(&mut self.fireballs),
            ValueRef::Number(&mut self.radius_scale),
            ValueRef::Bool(&mut self.show_distance),
        ]
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.tracked.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.tracked.clear();
    }

    fn tick_post(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        self.collect(host, cx);
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let Some(cam) = host.camera() else { return };
        let size = draw.size();
        let centre = [size[0] / 2.0, size[1] / 2.0];
        let radius = self.radius_scale.get() as f32;
        let threat_mode = self.alert.is("Threat");
        let hit_only = self.alert.is("Hit Only");
        for i in 0..self.tracked.len() {
            let (entity, kind, last, closest) = {
                let t = &self.tracked[i];
                (t.entity, t.kind, t.pos, t.closest)
            };
            let (direct, threat) = if hit_only {
                (true, 0.0)
            } else if kind == Proj::Fireball {
                (closest < 3.0, 12.0)
            } else {
                (closest == 0.0, 5.0)
            };
            if threat_mode && !direct && closest > threat {
                continue;
            }
            let at = cx.positions.lerp(entity, last, cam.partial_tick);
            if let Some([x, y]) = screen::to_gui(host, at, size) {
                if x > 0.0 && x < size[0] && y > 0.0 && y < size[1] {
                    continue;
                }
            }
            let dist = ((at[0] - self.viewer[0]).powi(2) + (at[1] - self.viewer[1]).powi(2) + (at[2] - self.viewer[2]).powi(2))
                .sqrt();
            let fade = if !direct && threat_mode { ((dist * 2.0) as i32).min(200) as u8 } else { 0 };
            let angle = screen_angle(&cam, at);
            let [ox, oy] = ellipse_point(angle, centre[0] * radius, centre[1] * radius);
            let pos = [centre[0] + ox, centre[1] + oy];
            let grow = if direct { 1.5 } else { 1.0 };
            let quad = arrow_quad(pos, angle).map(|p| [pos[0] + (p[0] - pos[0]) * grow, pos[1] + (p[1] - pos[1]) * grow]);
            draw.quad(quad, with_alpha(kind.color(), 255 - fade));
            // The item icon sits on the inner side of the arrow.
            let (s, c) = angle.to_radians().sin_cos();
            let icon_at = [pos[0] - c * 18.0 * grow - 8.0, pos[1] - s * 18.0 * grow - 8.0];
            if let Some(item) = self.icon(host, kind) {
                draw.item(item, icon_at, 16.0);
            }
            if self.show_distance.get() && fade < 200 {
                let text = format!("{}m", dist as i32);
                let w = draw.text_width(&text) * 0.9;
                let color = if direct { 0xFFFF_0000 } else { with_alpha(0xFFFF_FFFF, 255 - fade) };
                scaled_text(draw, &text, [pos[0] - w / 2.0, pos[1] + 10.0 * grow], 0.9, color, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(Proj::from_type("minecraft:ender_pearl"), Some(Proj::Pearl));
        assert_eq!(Proj::from_type("minecraft:small_fireball"), Some(Proj::Fireball));
        assert_eq!(Proj::from_type("minecraft:zombie"), None);
    }

    #[test]
    fn segment_vs_box() {
        let b = [[-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]];
        assert_eq!(segment_box([-3.0, 0.0, 0.0], [3.0, 0.0, 0.0], b), Some(1.0 / 3.0));
        assert_eq!(segment_box([-3.0, 5.0, 0.0], [3.0, 5.0, 0.0], b), None);
        assert_eq!(segment_box([-3.0, 0.0, 0.0], [-2.0, 0.0, 0.0], b), None);
    }

    #[test]
    fn simulation_hits_and_misses() {
        let b = [[-0.3, 0.0, -0.3], [0.3, 1.8, 0.3]];
        // Flying straight at the player from 10 blocks: a hit.
        let hit = simulate([10.0, 1.0, 0.0], [-3.0, 0.0, 0.0], 100, [0.0; 3], b, |_, _| None);
        assert_eq!(hit, 0.0);
        // Passing 5 blocks to the side.
        let miss = simulate([10.0, 1.0, 5.0], [-1.0, 0.0, 0.0], 100, [0.0; 3], b, |_, _| None);
        assert!(miss > 4.0 && miss < 6.0, "{miss}");
        // A wall at x = 5 stops it.
        let blocked = simulate([10.0, 1.0, 0.0], [-1.0, 0.0, 0.0], 100, [0.0; 3], b, |from, to| {
            (from[0] > 5.0 && to[0] <= 5.0).then_some([5.0, from[1], from[2]])
        });
        assert!(blocked > 4.0);
    }
}

//! Projectiles (`module/render/proj/Projectiles.java`; spec `render/Projectiles.md`): the flight
//! path of arrows, pearls, potions, eggs and snowballs that are in the air, drawn as a line.

use mod_api::{
    BlockKey, ClientHost, ClipBlock, ClipFluid, EntityRef, Host, LevelRef, RenderLevelStage, WorldDepth,
    WorldDrawContext, WorldLine, WorldRenderView,
};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};
use crate::render::world;

static INFO: ModuleInfo = ModuleInfo {
    name: "Projectiles",
    category: Category::Render,
    description: "Shows projectile trajectories while in air",
    default_key: None,
    visible_by_default: true,
    color: 0xFF03_AF93,
};

/// Loop guard: the Java has none beyond `y < -128` and a collision.
const MAX_STEPS: usize = 300;
/// Projectiles this far from the player are simulated.
const RADIUS: f64 = 128.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Arrow,
    Potion,
    Pearl,
    Egg,
    Snowball,
}

impl Kind {
    pub fn of(type_id: &str) -> Option<Kind> {
        Some(match type_id {
            "minecraft:arrow" | "minecraft:spectral_arrow" => Kind::Arrow,
            "minecraft:splash_potion" | "minecraft:lingering_potion" => Kind::Potion,
            "minecraft:ender_pearl" => Kind::Pearl,
            "minecraft:egg" => Kind::Egg,
            "minecraft:snowball" => Kind::Snowball,
            _ => return None,
        })
    }

    pub fn color(self) -> u32 {
        match self {
            Kind::Arrow => 0xFFFF_0000,
            Kind::Potion => 0xFFFF_42F9,
            Kind::Pearl => 0xFFAD_0CFF,
            Kind::Egg => 0xFFFF_EE9A,
            Kind::Snowball => 0xFFFF_FFFF,
        }
    }
}

/// One tick of the Java's flight model: drag, then gravity.
pub fn step_motion(motion: [f64; 3], in_water: bool) -> [f64; 3] {
    let drag = if in_water { 0.8 } else { 0.99 };
    [motion[0] * drag, motion[1] * drag - 0.05, motion[2] * drag]
}

pub struct Projectiles {
    arrows: BoolValue,
    pearls: BoolValue,
    potions: BoolValue,
    eggs: BoolValue,
    snowballs: BoolValue,
    /// Polylines in world coordinates with their colour, rebuilt every tick.
    paths: Vec<(u32, Vec<[f64; 3]>)>,
}

impl Default for Projectiles {
    fn default() -> Self {
        Self {
            arrows: BoolValue::new("Show Arrows", "Show Arrows", true),
            pearls: BoolValue::new("Show Pearls", "Show Pearls", true),
            potions: BoolValue::new("Show Potions", "Show Potions", false),
            eggs: BoolValue::new("Show Eggs", "Show Eggs", false),
            snowballs: BoolValue::new("Show Snowballs", "Show Snowballs", false),
            paths: Vec::new(),
        }
    }
}

impl Projectiles {
    fn enabled(&self, kind: Kind) -> bool {
        match kind {
            Kind::Arrow => self.arrows.get(),
            Kind::Potion => self.potions.get(),
            Kind::Pearl => self.pearls.get(),
            Kind::Egg => self.eggs.get(),
            Kind::Snowball => self.snowballs.get(),
        }
    }
}

/// Every entity within `radius` of the player with its type id (`minecraft:arrow`).
pub fn nearby_entities(host: &dyn ClientHost, me: &Me, radius: f64) -> Vec<(EntityRef, String)> {
    let h: &dyn Host = host;
    let [x, y, z] = me.pos;
    let Some(all) = me.level.entities_in(h, [x - radius, y - radius, z - radius], [x + radius, y + radius, z + radius])
    else {
        return Vec::new();
    };
    all.into_iter()
        .filter(|e| *e != me.entity)
        .filter_map(|e| Some((e, e.kind(h)?.id(h))))
        .collect()
}

/// The polyline of a projectile from `pos` with `motion`: the Java's loop, including the extra
/// look-ahead vertex after each step.
fn simulate(host: &dyn ClientHost, level: LevelRef, me: &Me, water: Option<BlockKey>, start: [f64; 3], velocity: [f64; 3]) -> Vec<[f64; 3]> {
    let h: &dyn Host = host;
    let (mut pos, mut motion) = (start, velocity);
    let mut points = vec![pos];
    for _ in 0..MAX_STEPS {
        let next = [pos[0] + motion[0], pos[1] + motion[1], pos[2] + motion[2]];
        let mut end = next;
        let mut hit = false;
        if let Some(clip) = level.clip(h, pos, next, ClipBlock::Collider, ClipFluid::None) {
            if !clip.miss {
                end = clip.location;
                hit = true;
            }
        }
        if !hit {
            let reach = level.ray_trace_entities(h, pos, next, 0.3, Some(me.entity)).unwrap_or_default();
            if let Some(e) = reach.iter().find(|r| host.living(r.entity).is_some()) {
                end = e.location;
                hit = true;
            }
        }
        if hit {
            points.push(end);
            break;
        }
        pos = next;
        let in_water = water.is_some_and(|w| level.block(h, [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32]) == Some(w));
        motion = step_motion(motion, in_water);
        points.push([pos[0] + motion[0], pos[1] + motion[1], pos[2] + motion[2]]);
        if pos[1] < -128.0 {
            break;
        }
    }
    points
}

impl Module for Projectiles {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.arrows),
            ValueRef::Bool(&mut self.pearls),
            ValueRef::Bool(&mut self.potions),
            ValueRef::Bool(&mut self.eggs),
            ValueRef::Bool(&mut self.snowballs),
        ]
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.paths.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.paths.clear();
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.paths.clear();
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        let water = host.block_key("minecraft:water");
        for (entity, type_id) in nearby_entities(host, &me, RADIUS) {
            let Some(kind) = Kind::of(&type_id).filter(|k| self.enabled(*k)) else { continue };
            let (Some(pos), Some(vel)) = (entity.position(h), entity.velocity(h)) else { continue };
            if vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2] < 1e-6 {
                continue;
            }
            let points = simulate(host, me.level, &me, water, pos, vel);
            if points.len() >= 2 {
                self.paths.push((kind.color(), points));
            }
        }
    }

    fn world(
        &mut self,
        _: &dyn ClientHost,
        stage: RenderLevelStage,
        _: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        _: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel {
            return;
        }
        let mut lines = Vec::new();
        for (color, points) in &self.paths {
            for pair in points.windows(2) {
                lines.push(WorldLine::new(pair[0], pair[1], *color, 1.5, WorldDepth::ThroughWalls));
            }
        }
        world::flush(draw, &lines, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_motion() {
        assert_eq!(Kind::of("minecraft:ender_pearl"), Some(Kind::Pearl));
        assert_eq!(Kind::of("minecraft:zombie"), None);
        let m = step_motion([1.0, 0.0, 0.0], false);
        assert!((m[0] - 0.99).abs() < 1e-12 && (m[1] + 0.05).abs() < 1e-12);
        assert!(step_motion([1.0, 0.0, 0.0], true)[0] < 0.81);
    }
}

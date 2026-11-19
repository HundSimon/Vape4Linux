//! Trajectories (`module/render/Trajectories.java`; spec `render/Trajectories.md`): the path of
//! the bow shot or throwable in hand, with a cross where it lands.

use mod_api::{
    BlockFace, ClientHost, ClipBlock, ClipFluid, Hand, Host, RenderLevelStage, WorldDepth, WorldDrawContext,
    WorldLine, WorldRenderView,
};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ColorValue, ValueRef};
use crate::render::world;

static INFO: ModuleInfo = ModuleInfo {
    name: "Trajectories",
    category: Category::Render,
    description: "Shows a path of where your projectile will land\nTarget Color will only be used on the cross if there is an entity intersecting it",
    default_key: None,
    visible_by_default: true,
    color: 0xFF03_AF93,
};

const MAX_STEPS: usize = 400;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    Bow,
    Crossbow,
    Snowball,
    Pearl,
    Egg,
    Potion,
}

impl Held {
    pub fn of(item_id: &str) -> Option<Held> {
        Some(match item_id {
            "minecraft:bow" => Held::Bow,
            "minecraft:crossbow" => Held::Crossbow,
            "minecraft:snowball" => Held::Snowball,
            "minecraft:ender_pearl" => Held::Pearl,
            "minecraft:egg" => Held::Egg,
            "minecraft:splash_potion" | "minecraft:lingering_potion" => Held::Potion,
            _ => return None,
        })
    }

    fn is_arrow(self) -> bool {
        matches!(self, Held::Bow | Held::Crossbow)
    }
}

/// `power = ((c/20)^2 + 2 c/20) / 3`, capped at 1; None below 0.1 (the Java returns without drawing).
pub fn bow_power(charge_ticks: f64) -> Option<f64> {
    let p = charge_ticks / 20.0;
    let p = (p * p + p * 2.0) / 3.0;
    if p < 0.1 { None } else { Some(p.min(1.0)) }
}

/// The launch velocity for a view direction in degrees.
pub fn launch_velocity(yaw: f32, pitch: f32, held: Held, power: f64) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let dir = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-9);
    let scale = (if held.is_arrow() { power * 2.0 } else { 1.0 }) * 1.5 / len;
    [dir[0] * scale, dir[1] * scale, dir[2] * scale]
}

/// Drag and gravity after a step (`0.05` for arrows and potions, `0.03` for the rest).
pub fn step_motion(m: [f64; 3], held: Held) -> [f64; 3] {
    let g = if held.is_arrow() || held == Held::Potion { 0.05 } else { 0.03 };
    [m[0] * 0.99, m[1] * 0.99 - g, m[2] * 0.99]
}

enum Impact {
    None,
    Face(BlockFace),
    Entity,
}

pub struct Trajectories {
    aiming: ColorValue,
    trajectory: ColorValue,
    target: ColorValue,
    ghost: BoolValue,
    /// Whether last frame's path ended on an entity (picks the line colour).
    entity_hit_last: bool,
}

impl Default for Trajectories {
    fn default() -> Self {
        Self {
            aiming: ColorValue::new("Aiming Color", "Aiming Color", 0.0, 0.0, 1.0, 1.0),
            // (255, 0, 0)
            trajectory: ColorValue::new("Trajectory Color", "Trajectory Color", 0.0, 1.0, 1.0, 1.0),
            // (0, 0, 255)
            target: ColorValue::new("Target Color", "Target Color", 2.0 / 3.0, 1.0, 1.0, 1.0),
            ghost: BoolValue::new("Ghost Bow Charge", "Ghost Bow Charge", false),
            entity_hit_last: false,
        }
    }
}

/// The cross on the hit face: four half-lines of 0.25 in the plane of the face.
fn cross(at: [f64; 3], impact: &Impact, color: u32, out: &mut Vec<WorldLine>) {
    let axes: [[f64; 3]; 2] = match impact {
        Impact::Face(BlockFace::North | BlockFace::South) => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        Impact::Face(BlockFace::West | BlockFace::East) => [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        _ => [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
    };
    for axis in axes {
        for sign in [-1.0, 1.0] {
            let end = [at[0] + axis[0] * 0.25 * sign, at[1] + axis[1] * 0.25 * sign, at[2] + axis[2] * 0.25 * sign];
            out.push(WorldLine::new(at, end, color, 1.0, WorldDepth::ThroughWalls));
        }
    }
}

impl Module for Trajectories {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Color(&mut self.aiming),
            ValueRef::Color(&mut self.trajectory),
            ValueRef::Color(&mut self.target),
            ValueRef::Bool(&mut self.ghost),
        ]
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.entity_hit_last = false;
    }

    fn world(
        &mut self,
        host: &dyn ClientHost,
        stage: RenderLevelStage,
        _: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel {
            return;
        }
        let Some(me) = Me::read(host) else { return };
        let Some(camera) = host.camera() else { return };
        let h: &dyn Host = host;
        let held = [Hand::Main, Hand::Off]
            .into_iter()
            .filter_map(|hand| me.living.hand_item(h, hand))
            .find_map(|stack| Held::of(&stack.item().id(h)));
        let Some(held) = held else { return };

        let use_ticks = host.local_item_use().map(|u| u.ticks_used);
        let power = match held {
            Held::Bow | Held::Crossbow => match use_ticks {
                Some(t) => bow_power(f64::from(t)),
                None if self.ghost.get() => Some(1.0),
                None => None,
            },
            _ => Some(1.0),
        };
        let Some(power) = power else { return };

        let mut pos = [camera.position[0], camera.position[1] - 0.1, camera.position[2]];
        let mut motion = launch_velocity(camera.yaw, camera.pitch, held, power);
        let mut points = vec![pos];
        let mut impact = Impact::None;
        for _ in 0..MAX_STEPS {
            let next = [pos[0] + motion[0], pos[1] + motion[1], pos[2] + motion[2]];
            let mut end = next;
            let mut hit = false;
            if let Some(clip) = me.level.clip(h, pos, next, ClipBlock::Collider, ClipFluid::None) {
                if !clip.miss {
                    end = clip.location;
                    impact = Impact::Face(clip.face);
                    hit = true;
                }
            }
            let reach = me.level.ray_trace_entities(h, pos, end, 0.3, Some(me.entity)).unwrap_or_default();
            if let Some(e) = reach.iter().find(|r| host.living(r.entity).is_some()) {
                end = e.location;
                impact = Impact::Entity;
                hit = true;
            }
            if hit {
                points.push(end);
                break;
            }
            pos = next;
            motion = step_motion(motion, held);
            points.push(pos);
            if pos[1] < -128.0 {
                break;
            }
        }

        let hit_entity = matches!(impact, Impact::Entity);
        let line_color = if self.entity_hit_last { self.trajectory.argb(cx.now) } else { self.aiming.argb(cx.now) };
        let mut lines = Vec::new();
        for pair in points.windows(2) {
            lines.push(WorldLine::new(pair[0], pair[1], line_color, 1.5, WorldDepth::ThroughWalls));
        }
        if !matches!(impact, Impact::None) {
            let marker = if hit_entity { self.target.argb(cx.now) } else { self.aiming.argb(cx.now) };
            if let Some(last) = points.last() {
                cross(*last, &impact, marker, &mut lines);
            }
        }
        self.entity_hit_last = hit_entity;
        world::flush(draw, &lines, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_and_velocity() {
        assert!(bow_power(0.0).is_none());
        assert_eq!(bow_power(40.0), Some(1.0));
        let v = launch_velocity(0.0, 0.0, Held::Snowball, 1.0);
        assert!(v[0].abs() < 1e-9 && v[1].abs() < 1e-9 && (v[2] - 1.5).abs() < 1e-9);
        let bow = launch_velocity(90.0, 0.0, Held::Bow, 1.0);
        assert!((bow[0] + 3.0).abs() < 1e-9);
    }

    #[test]
    fn gravity_by_item() {
        assert!((step_motion([0.0; 3], Held::Bow)[1] + 0.05).abs() < 1e-12);
        assert!((step_motion([0.0; 3], Held::Egg)[1] + 0.03).abs() < 1e-12);
        assert_eq!(Held::of("minecraft:bow"), Some(Held::Bow));
    }
}

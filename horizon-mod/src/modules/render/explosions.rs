//! Explosions (`module/render/Explosions.java`; spec `render/Explosions.md`): the block and entity
//! damage radii of primed TNT as pulsing spheres.

use mod_api::{
    ClientHost, EntityRef, Host, RenderLevelStage, WorldDepth, WorldDrawContext, WorldLine, WorldQuad,
    WorldRenderView,
};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};
use crate::modules::render::projectiles::nearby_entities;
use crate::render::world;

static INFO: ModuleInfo = ModuleInfo {
    name: "Explosions",
    category: Category::Hidden,
    description: "Shows the explosion radius of TNT",
    default_key: None,
    visible_by_default: true,
    // 11534100 in the Java (alpha 0 there; opaque here so the array list shows it).
    color: 0xFFAF_FF14,
};

/// Primed TNT starts with an 80 tick fuse (the host has no fuse accessor: `80 - tick_count`).
const FUSE: i32 = 80;
/// The cheapest sphere meshes that still read as a ball; the Java's 24 and 32 are GLU defaults.
const WIRE_SEGMENTS: usize = 16;
const FILL_SLICES: usize = 16;
const FILL_STACKS: usize = 10;
/// Spheres cost many primitives per TNT; the view's capacity is limited.
const MAX_TNT: usize = 6;

pub struct Explosions {
    blast_ring: BoolValue,
    /// Primed TNT near the player, read once a tick: entity and its fuse in ticks.
    tnt: Vec<(EntityRef, i32)>,
    /// The tick each TNT was first seen on: the client has no age read.
    first_seen: std::collections::HashMap<EntityRef, u64>,
}

impl Explosions {
    fn age(&mut self, entity: EntityRef) -> i32 {
        let now = crate::core::local::now_tick();
        now.saturating_sub(*self.first_seen.entry(entity).or_insert(now)) as i32
    }
}

impl Default for Explosions {
    fn default() -> Self {
        Self { blast_ring: BoolValue::new("Blast ring", "Blast ring", true), tnt: Vec::new(), first_seen: Default::default() }
    }
}

/// The Java's flash: full alpha for 5 ticks, then a quadratic fade, alternating. Returns 0..=255.
pub fn pulse_alpha(fuse: i32, partial: f32) -> u8 {
    let fuse = fuse.max(0);
    let pulse = if (fuse / 5) % 2 == 0 {
        1.0
    } else {
        let p = (((fuse % 5) as f32 - partial + 1.0) / 5.0).clamp(0.0, 1.0);
        p * p
    };
    (255.0 * pulse).clamp(0.0, 255.0) as u8
}

/// A point on a sphere (stacks along Z like GLU: `stack` 0 is the pole).
fn sphere_point(center: [f64; 3], radius: f64, slice: usize, slices: usize, stack: usize, stacks: usize) -> [f64; 3] {
    let phi = std::f64::consts::PI * stack as f64 / stacks as f64;
    let theta = std::f64::consts::TAU * slice as f64 / slices as f64;
    [
        center[0] + radius * phi.sin() * theta.cos(),
        center[1] + radius * phi.cos(),
        center[2] + radius * phi.sin() * theta.sin(),
    ]
}

/// Latitude rings and meridians of a sphere.
pub fn wire_sphere(center: [f64; 3], radius: f64, segments: usize, color: u32, out: &mut Vec<WorldLine>) {
    for stack in 1..segments / 2 {
        for slice in 0..segments {
            let a = sphere_point(center, radius, slice, segments, stack, segments / 2);
            let b = sphere_point(center, radius, slice + 1, segments, stack, segments / 2);
            out.push(WorldLine::new(a, b, color, 1.0, WorldDepth::ThroughWalls));
        }
    }
    for slice in 0..segments {
        for stack in 0..segments / 2 {
            let a = sphere_point(center, radius, slice, segments, stack, segments / 2);
            let b = sphere_point(center, radius, slice, segments, stack + 1, segments / 2);
            out.push(WorldLine::new(a, b, color, 1.0, WorldDepth::ThroughWalls));
        }
    }
}

/// A filled sphere as quads.
pub fn fill_sphere(center: [f64; 3], radius: f64, slices: usize, stacks: usize, color: u32, out: &mut Vec<WorldQuad>) {
    for stack in 0..stacks {
        for slice in 0..slices {
            let p = |s: usize, t: usize| sphere_point(center, radius, s, slices, t, stacks);
            out.push(WorldQuad::new(
                [p(slice, stack), p(slice + 1, stack), p(slice + 1, stack + 1), p(slice, stack + 1)],
                color,
                WorldDepth::ThroughWalls,
            ));
        }
    }
}

fn rgba(r: u32, g: u32, b: u32, a: u32) -> u32 {
    (a.min(255) << 24) | (r << 16) | (g << 8) | b
}

impl Module for Explosions {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.blast_ring)]
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.tnt.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.tnt.clear();
    }

    fn tick_post(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.tnt.clear();
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        for (entity, type_id) in nearby_entities(host, &me, 64.0) {
            if type_id == "minecraft:tnt" {
                let age = entity.tick_count(h).unwrap_or_else(|| self.age(entity));
                self.tnt.push((entity, FUSE - age));
            }
        }
        self.tnt.truncate(MAX_TNT);
        let live: Vec<EntityRef> = self.tnt.iter().map(|(e, _)| *e).collect();
        self.first_seen.retain(|e, _| live.contains(e));
    }

    fn world(
        &mut self,
        host: &dyn ClientHost,
        stage: RenderLevelStage,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel || self.tnt.is_empty() {
            return;
        }
        let h: &dyn Host = host;
        let (mut lines, mut quads) = (Vec::new(), Vec::new());
        for (entity, fuse) in &self.tnt {
            let Some(current) = entity.position(h) else { continue };
            let at = cx.positions.lerp(*entity, current, view.partial_tick);
            let alpha = u32::from(pulse_alpha(*fuse - 1, view.partial_tick));
            if self.blast_ring.get() {
                wire_sphere(at, 4.0, WIRE_SEGMENTS, rgba(255, 255, 0, (alpha as f32 * 0.75) as u32), &mut lines);
            }
            fill_sphere(at, 8.0, FILL_SLICES, FILL_STACKS, rgba(255, 0, 0, (alpha as f32 * 0.4) as u32), &mut quads);
        }
        world::flush(draw, &lines, &quads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse_flashes_and_fades() {
        assert_eq!(pulse_alpha(0, 0.0), 255);
        assert_eq!(pulse_alpha(4, 0.5), 255);
        assert!(pulse_alpha(7, 0.0) > 0 && pulse_alpha(7, 0.0) < 255);
        assert!(pulse_alpha(5, 0.0) < pulse_alpha(9, 0.0));
    }

    #[test]
    fn sphere_mesh_sizes() {
        let (mut l, mut q) = (Vec::new(), Vec::new());
        wire_sphere([0.0; 3], 4.0, 8, 0xFFFF_FFFF, &mut l);
        fill_sphere([0.0; 3], 8.0, 6, 4, 0x80FF_0000, &mut q);
        assert_eq!(l.len(), 3 * 8 + 8 * 4);
        assert_eq!(q.len(), 24);
    }
}

//! PropHunt (`module/render/PropHunt.java`; spec `render/PropHunt.md`, category World): boxes
//! around hidden props. The Java reads block-change packets for positions; Horizon's
//! `client_packet` hook carries only the packet id, so the tracked block list is fed by
//! [`PropHunt::track_block`] (nothing calls it yet) and entity props are drawn from the entity list.

use std::collections::HashMap;

use mod_api::{ClientHost, EntityRef, Host, RenderLevelStage, WorldDepth, WorldDrawContext, WorldRenderView};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::modules::render::projectiles::nearby_entities;
use crate::render::world::{self, Aabb};

static INFO: ModuleInfo = ModuleInfo {
    name: "PropHunt",
    category: Category::World,
    description: "Renders where all the hidden props are.",
    default_key: None,
    visible_by_default: true,
    // 15962879 in the Java (alpha 0 there)
    color: 0xFFF3_92FF,
};

const MAX_TRACKED: usize = 1024;
/// Ticks a tracked block stays (10 s).
const MAX_AGE: u32 = 200;
/// The prop entity type of the Java is `MappedClasses.F2`, unidentified: disguised players show as
/// falling blocks on the servers this targets.
const PROP_ENTITY: &str = "minecraft:falling_block";

#[derive(Default)]
pub struct PropHunt {
    tracked: HashMap<[i32; 3], u32>,
    props: Vec<EntityRef>,
}

/// `x,z in [-30,000,000, 30,000,000)` and `y in [0, 256)`.
pub fn in_tracking_range(pos: [i32; 3]) -> bool {
    (-30_000_000..30_000_000).contains(&pos[0]) && (0..256).contains(&pos[1]) && (-30_000_000..30_000_000).contains(&pos[2])
}

impl PropHunt {
    /// A block-change packet at `pos` (age 0, only new positions, up to 1024). Not called until the
    /// host reports block-change positions to the client.
    #[allow(dead_code)]
    pub fn track_block(&mut self, pos: [i32; 3]) {
        if in_tracking_range(pos) && self.tracked.len() < MAX_TRACKED {
            self.tracked.entry(pos).or_insert(0);
        }
    }

    /// One tick of ageing; positions at `MAX_AGE` go.
    fn age(&mut self) {
        self.tracked.retain(|_, age| {
            *age += 1;
            *age < MAX_AGE
        });
    }
}

impl Module for PropHunt {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.tracked.clear();
        self.props.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.tracked.clear();
        self.props.clear();
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.age();
        self.props.clear();
        let Some(me) = Me::read(host) else { return };
        self.props = nearby_entities(host, &me, 96.0).into_iter().filter(|(_, t)| t == PROP_ENTITY).map(|(e, _)| e).collect();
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
        let h: &dyn Host = host;
        let (mut lines, mut quads) = (Vec::new(), Vec::new());
        for entity in &self.props {
            let Some(bbox) = entity.bounding_box(h) else { continue };
            let bbox: Aabb = cx.positions.lerp_box(*entity, bbox, view.partial_tick);
            world::box_lines(bbox, 0xFFFF_FFFF, 1.5, WorldDepth::ThroughWalls, &mut lines);
            world::box_quads(bbox, 0x23FF_FFFF, WorldDepth::ThroughWalls, &mut quads);
        }
        for pos in self.tracked.keys() {
            let b = world::block_box(*pos);
            world::box_lines(b, 0xFFFF_0000, 1.5, WorldDepth::ThroughWalls, &mut lines);
            world::box_quads(b, 0x23FF_0200, WorldDepth::ThroughWalls, &mut quads);
        }
        world::flush(draw, &lines, &quads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracking_range_age_and_cap() {
        assert!(in_tracking_range([0, 64, 0]));
        assert!(!in_tracking_range([0, 256, 0]));
        assert!(!in_tracking_range([30_000_000, 10, 0]));
        let mut p = PropHunt::default();
        p.track_block([1, 70, 1]);
        p.track_block([1, 70, 1]);
        assert_eq!(p.tracked.len(), 1);
        for _ in 0..199 {
            p.age();
        }
        assert_eq!(p.tracked.len(), 1);
        p.age();
        assert!(p.tracked.is_empty());
        for i in 0..2000 {
            p.track_block([i, 10, 0]);
        }
        assert_eq!(p.tracked.len(), MAX_TRACKED);
    }
}

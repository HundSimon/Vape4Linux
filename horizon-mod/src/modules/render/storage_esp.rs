//! StorageESP (`module/render/StorageESP.java`; spec `render/StorageESP.md`): filled boxes over
//! chests, hoppers, furnaces and other storage blocks.
//!
//! Horizon has no block entity list, so the module finds the blocks itself: a rolling scan of the
//! block states around the player (a slice of the volume every tick) remembers what it found.

use std::collections::HashMap;

use mod_api::{BlockKey, ClientHost, Host, RenderLevelStage, WorldDepth, WorldDrawContext, WorldRenderView};

use super::entity_kit::rgba;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ColorValue, ValueRef};
use crate::render::world;

static INFO: ModuleInfo = ModuleInfo {
    name: "StorageESP",
    category: Category::Render,
    description: "",
    default_key: None,
    visible_by_default: true,
    // (int) -6638498230915768526L
    color: 0xFF34_DF32,
};

/// Horizontal and vertical half extent of the scanned volume.
const RANGE_XZ: i32 = 32;
const RANGE_Y: i32 = 24;
/// Block states read per tick by the scan, and cached blocks re-checked per tick.
const SCAN_PER_TICK: usize = 6000;
const RECHECK_PER_TICK: usize = 48;
/// Most boxes drawn in a frame (the world batch holds 4096 quads).
const MAX_BOXES: usize = 600;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Chest,
    Trapped,
    Ender,
    Hopper,
    Furnace,
    Dispenser,
    Dropper,
    Shulker,
}

/// The kind of storage block with registry id `id`.
pub fn classify(id: &str) -> Option<Kind> {
    let path = id.rsplit_once(':').map_or(id, |(_, p)| p);
    Some(match path {
        "chest" => Kind::Chest,
        "trapped_chest" => Kind::Trapped,
        "ender_chest" => Kind::Ender,
        "hopper" => Kind::Hopper,
        "furnace" | "blast_furnace" | "smoker" => Kind::Furnace,
        "dispenser" => Kind::Dispenser,
        "dropper" => Kind::Dropper,
        p if p == "shulker_box" || p.ends_with("_shulker_box") => Kind::Shulker,
        _ => return None,
    })
}

/// Offset of the `index`th cell of the scanned box (`x` fastest), wrapping around.
pub fn cell(index: usize) -> [i32; 3] {
    let (w, h) = ((RANGE_XZ * 2 + 1) as usize, (RANGE_Y * 2 + 1) as usize);
    let i = index % (w * w * h);
    [(i % w) as i32 - RANGE_XZ, ((i / w) % h) as i32 - RANGE_Y, (i / (w * h)) as i32 - RANGE_XZ]
}

const CELLS: usize = ((RANGE_XZ * 2 + 1) * (RANGE_XZ * 2 + 1) * (RANGE_Y * 2 + 1)) as usize;

pub struct StorageEsp {
    outline_open: BoolValue,
    chests: BoolValue,
    chest_color: ColorValue,
    trapped: BoolValue,
    trapped_color: ColorValue,
    ender: BoolValue,
    ender_color: ColorValue,
    hopper: BoolValue,
    hopper_color: ColorValue,
    furnace: BoolValue,
    furnace_color: ColorValue,
    dispenser: BoolValue,
    dispenser_color: ColorValue,
    dropper: BoolValue,
    dropper_color: ColorValue,
    shulker: BoolValue,
    shulker_color: ColorValue,
    found: HashMap<[i32; 3], Kind>,
    kinds: HashMap<BlockKey, Option<Kind>>,
    cursor: usize,
    recheck: usize,
}

impl Default for StorageEsp {
    fn default() -> Self {
        Self {
            outline_open: BoolValue::new("Outline open", "Outline open", true),
            chests: BoolValue::new("Render Chests", "Render Chests", true),
            chest_color: rgba("Render Chests-Chest Color", "Chest Color", [1, 255, 146], 100),
            trapped: BoolValue::new("Render Trapped Chests", "Render Trapped Chests", true),
            trapped_color: rgba("Render Trapped Chests-Chest Color", "Chest Color", [255, 0, 0], 100),
            ender: BoolValue::new("Render Enderchests", "Render Enderchests", false),
            ender_color: rgba("Render Enderchests-Ender Chest Color", "Ender Chest Color", [126, 21, 156], 100),
            hopper: BoolValue::new("Render Hopper", "Render Hopper", false),
            hopper_color: rgba("Render Hopper-Hopper Color", "Hopper Color", [138, 138, 138], 255),
            furnace: BoolValue::new("Render Furnace", "Render Furnace", false),
            furnace_color: rgba("Render Furnace-Furnace Color", "Furnace Color", [90, 90, 90], 255),
            dispenser: BoolValue::new("Render Dispenser", "Render Dispenser", false),
            dispenser_color: rgba("Render Dispenser-Dispenser Color", "Dispenser Color", [1, 20, 200], 100),
            dropper: BoolValue::new("Render Dropper", "Render Dropper", false),
            dropper_color: rgba("Render Dropper-Dropper Color", "Dropper Color", [70, 200, 200], 100),
            shulker: BoolValue::new("Render Shulker", "Render Shulker", false),
            shulker_color: rgba("Render Shulker-Shulker Color", "Shulker Color", [255, 255, 255], 100),
            found: HashMap::new(),
            kinds: HashMap::new(),
            cursor: 0,
            recheck: 0,
        }
    }
}

impl StorageEsp {
    fn color(&self, kind: Kind, now: u64) -> Option<u32> {
        let (on, color) = match kind {
            Kind::Chest => (&self.chests, &self.chest_color),
            Kind::Trapped => (&self.trapped, &self.trapped_color),
            Kind::Ender => (&self.ender, &self.ender_color),
            Kind::Hopper => (&self.hopper, &self.hopper_color),
            Kind::Furnace => (&self.furnace, &self.furnace_color),
            Kind::Dispenser => (&self.dispenser, &self.dispenser_color),
            Kind::Dropper => (&self.dropper, &self.dropper_color),
            Kind::Shulker => (&self.shulker, &self.shulker_color),
        };
        on.get().then(|| color.argb(now))
    }

    fn kind_at(&mut self, host: &dyn ClientHost, level: mod_api::LevelRef, pos: [i32; 3]) -> Option<Kind> {
        let h: &dyn Host = host;
        let key = level.block_state(h, pos)?.block();
        *self.kinds.entry(key).or_insert_with(|| classify(&key.id(h)))
    }

    fn scan(&mut self, host: &dyn ClientHost) {
        let Some(me) = Me::read(host) else {
            self.found.clear();
            return;
        };
        let origin = [me.pos[0].floor() as i32, me.pos[1].floor() as i32, me.pos[2].floor() as i32];
        self.found.retain(|p, _| {
            (p[0] - origin[0]).abs() <= RANGE_XZ + 4
                && (p[1] - origin[1]).abs() <= RANGE_Y + 4
                && (p[2] - origin[2]).abs() <= RANGE_XZ + 4
        });
        for _ in 0..SCAN_PER_TICK {
            let o = cell(self.cursor);
            self.cursor = (self.cursor + 1) % CELLS;
            let pos = [origin[0] + o[0], origin[1] + o[1], origin[2] + o[2]];
            match self.kind_at(host, me.level, pos) {
                Some(k) => {
                    self.found.insert(pos, k);
                }
                None => {
                    self.found.remove(&pos);
                }
            }
        }
        // Blocks broken since they were found leave on a faster cycle than the full scan.
        let mut keys: Vec<[i32; 3]> = self.found.keys().copied().collect();
        keys.sort_unstable();
        for i in 0..RECHECK_PER_TICK.min(keys.len()) {
            let pos = keys[(self.recheck + i) % keys.len()];
            if self.kind_at(host, me.level, pos).is_none() {
                self.found.remove(&pos);
            }
        }
        self.recheck = self.recheck.wrapping_add(RECHECK_PER_TICK);
    }
}

impl Module for StorageEsp {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.outline_open),
            ValueRef::Bool(&mut self.chests),
            ValueRef::Color(&mut self.chest_color),
            ValueRef::Bool(&mut self.trapped),
            ValueRef::Color(&mut self.trapped_color),
            ValueRef::Bool(&mut self.ender),
            ValueRef::Color(&mut self.ender_color),
            ValueRef::Bool(&mut self.hopper),
            ValueRef::Color(&mut self.hopper_color),
            ValueRef::Bool(&mut self.furnace),
            ValueRef::Color(&mut self.furnace_color),
            ValueRef::Bool(&mut self.dispenser),
            ValueRef::Color(&mut self.dispenser_color),
            ValueRef::Bool(&mut self.dropper),
            ValueRef::Color(&mut self.dropper_color),
            ValueRef::Bool(&mut self.shulker),
            ValueRef::Color(&mut self.shulker_color),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            "Render Chests-Chest Color" => self.chests.get(),
            "Render Trapped Chests-Chest Color" => self.trapped.get(),
            "Render Enderchests-Ender Chest Color" => self.ender.get(),
            "Render Hopper-Hopper Color" => self.hopper.get(),
            "Render Furnace-Furnace Color" => self.furnace.get(),
            "Render Dispenser-Dispenser Color" => self.dispenser.get(),
            "Render Dropper-Dropper Color" => self.dropper.get(),
            "Render Shulker-Shulker Color" => self.shulker.get(),
            _ => true,
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.found.clear();
        self.cursor = 0;
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.found.clear();
    }

    fn tick_post(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.scan(host);
    }

    fn world(
        &mut self,
        _host: &dyn ClientHost,
        stage: RenderLevelStage,
        _view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel {
            return;
        }
        let mut quads = Vec::new();
        for (pos, kind) in self.found.iter().take(MAX_BOXES) {
            let Some(color) = self.color(*kind, cx.now) else { continue };
            world::box_quads(world::block_box(*pos), color, WorldDepth::ThroughWalls, &mut quads);
        }
        world::flush(draw, &[], &quads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_blocks() {
        assert_eq!(classify("minecraft:chest"), Some(Kind::Chest));
        assert_eq!(classify("minecraft:trapped_chest"), Some(Kind::Trapped));
        assert_eq!(classify("minecraft:blue_shulker_box"), Some(Kind::Shulker));
        assert_eq!(classify("minecraft:shulker_box"), Some(Kind::Shulker));
        assert_eq!(classify("minecraft:stone"), None);
    }

    #[test]
    fn cells_cover_the_box_once() {
        assert_eq!(cell(0), [-RANGE_XZ, -RANGE_Y, -RANGE_XZ]);
        assert_eq!(cell(CELLS - 1), [RANGE_XZ, RANGE_Y, RANGE_XZ]);
        assert_eq!(cell(CELLS), cell(0));
    }
}

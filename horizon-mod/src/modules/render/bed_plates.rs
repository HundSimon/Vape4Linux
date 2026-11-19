//! BedPlates (`module/render/BedPlates.java`; spec `render/BedPlates.md`): a plate above each bed
//! listing the block types that surround it, layer by layer. Beds are found by a time-sliced
//! block scan; plates are drawn as 2D panels at the projected position.

use std::collections::{HashMap, HashSet};

use mod_api::{BlockKey, ClientHost, DrawContext, Host, ItemKey, LevelRef};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};
use crate::modules::render::scan::Sweep;
use crate::render::{gui, screen};

static INFO: ModuleInfo = ModuleInfo {
    name: "BedPlates",
    category: Category::Render,
    description: "Shows block types around beds",
    default_key: None,
    visible_by_default: true,
    // new Color(245, 0, 37)
    color: 0xFFF5_0025,
};

const BUDGET: usize = 24_000;
const REACH: [i32; 3] = [100, 20, 100];
/// Counts are refreshed every 10 ticks (the Java's 500 ms).
const COUNT_EVERY_MS: u64 = 500;
const COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple",
    "blue", "brown", "green", "red", "black",
];

/// The horizontal direction a bed's head lies in from its foot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Facing {
    North,
    South,
    West,
    East,
}

impl Facing {
    pub fn parse(s: &str) -> Option<Facing> {
        Some(match s {
            "north" => Facing::North,
            "south" => Facing::South,
            "west" => Facing::West,
            "east" => Facing::East,
            _ => return None,
        })
    }

    /// Offset from the head to the foot half (`bx`, `bz` in the Java).
    fn foot(self) -> (i32, i32) {
        match self {
            Facing::North => (0, 1),
            Facing::South => (0, -1),
            Facing::West => (1, 0),
            Facing::East => (-1, 0),
        }
    }
}

/// The cells of the shell of radius `r` around a bed head with the layer they count in:
/// `(dx, dy, dz, layer)` with layer 1..=3 (`r + 1` for cells farther from both halves than `r`).
pub fn shell_cells(r: i32, facing: Facing) -> Vec<(i32, i32, i32, i32)> {
    let (mut min_x, mut max_x, mut min_z, mut max_z) = (-r, r, -r, r);
    let (bx, bz) = facing.foot();
    match facing {
        Facing::North => max_z += 1,
        Facing::South => min_z -= 1,
        Facing::West => max_x += 1,
        Facing::East => min_x -= 1,
    }
    let mut cells = Vec::new();
    for dy in 0..=r {
        for dx in min_x..=max_x {
            for dz in min_z..=max_z {
                let edge = dx == min_x || dx == max_x || dz == min_z || dz == max_z;
                if !edge && dy != r {
                    continue;
                }
                let head = f64::from(dx).hypot(f64::from(dz)) + f64::from(dy);
                let foot = f64::from(dx - bx).hypot(f64::from(dz - bz)) + f64::from(dy);
                let outer = head > f64::from(r) && foot > f64::from(r);
                let layer = if outer { r + 1 } else { r };
                if layer < 4 {
                    cells.push((dx, dy, dz, layer));
                }
            }
        }
    }
    cells
}

/// Items of layers 1..=3 in order, without repeats, stopping after the first layer with none.
pub fn visible_items(layers: &[Vec<(ItemKey, u32)>; 3]) -> Vec<ItemKey> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for layer in layers {
        if layer.is_empty() {
            break;
        }
        for (item, _) in layer {
            if seen.insert(*item) {
                out.push(*item);
            }
        }
    }
    out
}

struct Bed {
    facing: Facing,
    layers: [Vec<(ItemKey, u32)>; 3],
}

pub struct BedPlates {
    show_distance: BoolValue,
    sweep: Sweep,
    beds: HashMap<[i32; 3], Bed>,
    keys: Vec<BlockKey>,
    last_count: u64,
    /// Item of a block key (`None` for air and blocks with no item).
    items: HashMap<BlockKey, Option<ItemKey>>,
}

impl Default for BedPlates {
    fn default() -> Self {
        Self {
            show_distance: BoolValue::new("Show distance", "Show distance", true),
            sweep: Sweep::default(),
            beds: HashMap::new(),
            keys: Vec::new(),
            last_count: 0,
            items: HashMap::new(),
        }
    }
}

impl BedPlates {
    fn item_of(&mut self, host: &dyn ClientHost, block: BlockKey) -> Option<ItemKey> {
        *self.items.entry(block).or_insert_with(|| {
            let h: &dyn Host = host;
            let item = host.block_item(block)?;
            (!item.id(h).ends_with(":air")).then_some(item)
        })
    }

    fn count(&mut self, host: &dyn ClientHost, level: LevelRef, head: [i32; 3], facing: Facing) -> [Vec<(ItemKey, u32)>; 3] {
        let h: &dyn Host = host;
        let mut tallies: [HashMap<ItemKey, u32>; 3] = Default::default();
        for r in 1..=3 {
            for (dx, dy, dz, layer) in shell_cells(r, facing) {
                let Some(block) = level.block(h, [head[0] + dx, head[1] + dy, head[2] + dz]) else { continue };
                if let Some(item) = self.item_of(host, block) {
                    *tallies[(layer - 1) as usize].entry(item).or_insert(0) += 1;
                }
            }
        }
        tallies.map(|t| {
            let mut v: Vec<(ItemKey, u32)> = t.into_iter().collect();
            // Most common first; ties by item id so the order is stable.
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.id(h).cmp(&b.0.id(h))));
            v
        })
    }
}

impl Module for BedPlates {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.show_distance)]
    }

    fn on_enable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.beds.clear();
        self.sweep.reset();
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.beds.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.beds.clear();
        self.sweep.reset();
        self.items.clear();
    }

    fn tick_post(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        if self.keys.is_empty() {
            self.keys = COLORS.iter().filter_map(|c| host.block_key(&format!("minecraft:{c}_bed"))).collect();
        }
        let h: &dyn Host = host;
        let center = [me.pos[0] as i32, me.pos[1] as i32, me.pos[2] as i32];
        let mut visited = Vec::new();
        self.sweep.run(center, REACH, BUDGET, |p| visited.push((p, me.level.block(h, p))));
        for (p, block) in visited {
            let is_bed = block.is_some_and(|b| self.keys.contains(&b));
            if !is_bed {
                self.beds.remove(&p);
                continue;
            }
            if self.beds.contains_key(&p) {
                continue;
            }
            // Only the head half carries a plate.
            if me.level.block_property(h, p, "part").as_deref() != Some("head") {
                continue;
            }
            let Some(facing) = me.level.block_property(h, p, "facing").as_deref().and_then(Facing::parse) else {
                continue;
            };
            self.beds.insert(p, Bed { facing, layers: Default::default() });
        }
        // Too far beds go.
        self.beds.retain(|p, _| {
            let d = (f64::from(p[0]) - me.pos[0]).hypot(f64::from(p[2]) - me.pos[2]);
            d <= 100.0
        });
        if cx.now.saturating_sub(self.last_count) >= COUNT_EVERY_MS {
            self.last_count = cx.now;
            let heads: Vec<([i32; 3], Facing)> = self.beds.iter().map(|(p, b)| (*p, b.facing)).collect();
            for (p, facing) in heads {
                let layers = self.count(host, me.level, p, facing);
                if let Some(bed) = self.beds.get_mut(&p) {
                    bed.layers = layers;
                }
            }
        }
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, _: &mut Cx) {
        if self.beds.is_empty() {
            return;
        }
        let Some(cam) = host.camera() else { return };
        let size = draw.size();
        for (pos, bed) in &self.beds {
            let anchor = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.0, f64::from(pos[2]) + 0.5];
            let Some([x, y]) = screen::to_gui(host, anchor, size) else { continue };
            let dist = ((anchor[0] - cam.position[0]).powi(2)
                + (anchor[1] - cam.position[1]).powi(2)
                + (anchor[2] - cam.position[2]).powi(2))
            .sqrt();
            let items = visible_items(&bed.layers);
            let n = items.len().max(1) as f32;
            let mut width = n * 18.0 + 6.0;
            let mut height = 22.0_f32;
            let text = format!("{}m", dist as i32);
            let mut top = -height;
            if self.show_distance.get() {
                width = width.max(draw.text_width(&text) + 10.0);
                top = -height - 8.0;
                height += 8.0;
            }
            let left = x - width / 2.0;
            let top_y = y + top;
            let back = if items.is_empty() { 0xAA00_0000 } else { 0x9600_0000 };
            gui::rounded_rect(draw, [left - 1.0, top_y - 1.0, width + 2.0, height + 2.0], 6.0, 0xFF2D_2D2D);
            gui::rounded_rect(draw, [left, top_y, width, height], 6.0, back);
            if self.show_distance.get() {
                let w = draw.text_width(&text);
                draw.text(&text, [x - w / 2.0, top_y + 2.0], 0xFFFF_FFFF, true);
            }
            for (i, item) in items.iter().enumerate() {
                draw.item(*item, [left + 4.0 + 18.0 * i as f32, top_y + height - 20.0], 16.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_layer_hugs_the_bed() {
        let cells = shell_cells(1, Facing::North);
        // The head's own column above is layer 1; the far corner is layer 2.
        assert!(cells.iter().any(|c| *c == (0, 1, 0, 1)));
        assert!(cells.iter().all(|c| c.3 == 1 || c.3 == 2));
        // The shell leaves the interior of the bottom layer out.
        assert!(!cells.iter().any(|c| c.0 == 0 && c.2 == 0 && c.1 == 0));
    }

    #[test]
    fn shell_grows_towards_the_foot() {
        let north = shell_cells(1, Facing::North);
        assert!(north.iter().any(|c| c.2 == 2));
        assert!(!north.iter().any(|c| c.2 == -2));
        let east = shell_cells(1, Facing::East);
        assert!(east.iter().any(|c| c.0 == -2));
    }

    #[test]
    fn outer_layers_cap_at_three() {
        assert!(shell_cells(3, Facing::South).iter().all(|c| c.3 <= 3));
    }
}

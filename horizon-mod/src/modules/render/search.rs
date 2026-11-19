//! Search (`module/render/Search.java`; spec `render/Search.md`): wire boxes (and optional
//! tracers) around the blocks on the Search list, found by a time-sliced scan of the area around
//! the player instead of the Java's two scanner threads.

use std::collections::HashMap;

use mod_api::{
    BlockKey, ClientHost, Host, LevelRef, RenderLevelStage, WorldDepth, WorldDrawContext, WorldLine,
    WorldRenderView,
};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use mod_api::serde_json::{Map, Value as Json, json};

use crate::core::value::{BoolValue, NumberValue, ValueRef, from_b64_text, to_b64_text};
use crate::modules::render::scan::{self, Sweep};
use crate::render::world;

static INFO: ModuleInfo = ModuleInfo {
    name: "Search",
    category: Category::Render,
    description: "Draws outline around selected blocks\nAdd blocks in Search frame",
    default_key: None,
    visible_by_default: true,
    // (int) MODULE_HASH
    color: 0xFF00_99FF,
};

/// Positions read per client tick.
const BUDGET: usize = 24_000;
/// Results farther than this from the player are dropped.
const KEEP_DISTANCE: f64 = 200.0;
/// Boxes drawn per frame (the world view has a fixed line capacity).
const MAX_DRAWN: usize = 600;

/// One entry of the Search block list (`SearchBlock`; the profile's top-level `"search"` array).
#[derive(Clone, Debug, PartialEq)]
pub struct SearchBlock {
    /// A block name: `diamond_ore`, `Diamond Ore` or `minecraft:diamond_ore`.
    pub name: String,
    pub color: u32,
    pub enabled: bool,
    pub tracers: bool,
}

struct Found {
    entry: usize,
}

impl SearchBlock {
    /// One object of `SearchManager.toJson`: `blockname` (`b64:` or plain), `color2` (or the
    /// legacy `color`), `enabled` (default true), `tracersEnabled` (default false).
    pub fn from_json(j: &Json) -> Option<Self> {
        let name = from_b64_text(j.get("blockname")?.as_str()?);
        let color = j.get("color2").or_else(|| j.get("color")).and_then(Json::as_i64).unwrap_or(-1);
        Some(Self {
            name,
            color: color as u32,
            enabled: j.get("enabled").and_then(Json::as_bool).unwrap_or(true),
            tracers: j.get("tracersEnabled").and_then(Json::as_bool).unwrap_or(false),
        })
    }

    pub fn to_json(&self) -> Json {
        json!({
            "blockname": to_b64_text(&self.name),
            "color2": self.color as i32,
            "enabled": self.enabled,
            "tracersEnabled": self.tracers,
        })
    }
}

pub struct Search {
    range: NumberValue,
    only_caves: BoolValue,
    use_tracers: BoolValue,
    /// The list the Search frame edits, saved as the profile's `"search"` array.
    pub blocks: Vec<SearchBlock>,
    sweep: Sweep,
    results: HashMap<[i32; 3], Found>,
    /// Keys of `blocks`, resolved each tick: `(key, entry index)`.
    wanted: Vec<(BlockKey, usize)>,
    open_air: Vec<BlockKey>,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            range: NumberValue::new("Range", "Range", 50.0, 1.0, 100.0, 1.0),
            only_caves: BoolValue::new("Only caves", "Only caves", false),
            use_tracers: BoolValue::new("Use tracers", "Use tracers", false),
            blocks: Vec::new(),
            sweep: Sweep::default(),
            results: HashMap::new(),
            wanted: Vec::new(),
            open_air: Vec::new(),
        }
    }
}

const OPEN_AIR: [&str; 6] =
    ["minecraft:air", "minecraft:cave_air", "minecraft:void_air", "minecraft:water", "minecraft:lava", "minecraft:cobweb"];

const NEIGHBOURS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

impl Search {
    fn resolve(&mut self, host: &dyn ClientHost) {
        self.wanted.clear();
        for (i, b) in self.blocks.iter().enumerate() {
            if !b.enabled {
                continue;
            }
            if let Some(key) = host.block_key(&scan::block_id(&b.name)) {
                self.wanted.push((key, i));
            }
        }
        if self.open_air.is_empty() {
            self.open_air = OPEN_AIR.iter().filter_map(|n| host.block_key(n)).collect();
        }
    }

    fn exposed(&self, h: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
        NEIGHBOURS.iter().any(|d| {
            level.block(h, [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]).is_some_and(|b| self.open_air.contains(&b))
        })
    }
}

impl Module for Search {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Number(&mut self.range), ValueRef::Bool(&mut self.only_caves), ValueRef::Bool(&mut self.use_tracers)]
    }

    fn profile_load(&mut self, profile: &Json) {
        let list = profile.get("search").or_else(|| profile.get("data").and_then(|d| d.get("search")));
        self.blocks = list.and_then(Json::as_array).map(|a| a.iter().filter_map(SearchBlock::from_json).collect()).unwrap_or_default();
        self.results.clear();
    }

    fn profile_save(&mut self, out: &mut Map<String, Json>) {
        out.insert("search".into(), Json::Array(self.blocks.iter().map(SearchBlock::to_json).collect()));
    }

    fn on_enable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.results.clear();
        self.sweep.reset();
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.results.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.results.clear();
        self.sweep.reset();
    }

    fn tick_post(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        self.resolve(host);
        // An entry removed from the list drops its results at once.
        let count = self.blocks.len();
        self.results.retain(|_, f| f.entry < count && self.blocks[f.entry].enabled);
        if self.wanted.is_empty() {
            return;
        }
        let h: &dyn Host = host;
        let n = self.range.get() as i32;
        let center = [me.pos[0] as i32, me.pos[1] as i32, me.pos[2] as i32];
        let caves = self.only_caves.get();
        let mut seen: Vec<([i32; 3], Option<BlockKey>)> = Vec::new();
        self.sweep.run(center, [n, n, n], BUDGET, |p| seen.push((p, me.level.block(h, p))));
        for (p, block) in seen {
            let Some(block) = block else { continue };
            let entry = self.wanted.iter().find(|(k, _)| *k == block).map(|(_, i)| *i);
            match (self.results.contains_key(&p), entry) {
                (false, Some(i)) => {
                    if caves && !self.exposed(h, me.level, p) {
                        continue;
                    }
                    self.results.insert(p, Found { entry: i });
                }
                (true, None) => {
                    self.results.remove(&p);
                }
                _ => {}
            }
        }
        let far = KEEP_DISTANCE * KEEP_DISTANCE;
        self.results.retain(|p, _| {
            let d = [f64::from(p[0]) - me.pos[0], f64::from(p[1]) - me.pos[1], f64::from(p[2]) - me.pos[2]];
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= far
        });
    }

    fn world(
        &mut self,
        host: &dyn ClientHost,
        stage: RenderLevelStage,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        _: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel || self.results.is_empty() {
            return;
        }
        // Nearest first, so the cap drops the far ones.
        let cam = view.camera;
        let dist = |p: &[i32; 3]| {
            let d = [f64::from(p[0]) + 0.5 - cam[0], f64::from(p[1]) + 0.5 - cam[1], f64::from(p[2]) + 0.5 - cam[2]];
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
        };
        let mut shown: Vec<(&[i32; 3], &Found)> = self.results.iter().collect();
        shown.sort_by(|a, b| dist(a.0).total_cmp(&dist(b.0)));
        shown.truncate(MAX_DRAWN);

        let start = host.camera().map(|c| {
            let (yaw, pitch) = (f64::from(c.yaw).to_radians(), f64::from(c.pitch).to_radians());
            let look = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
            [c.position[0] + look[0], c.position[1] + look[1], c.position[2] + look[2]]
        });
        let mut lines = Vec::new();
        for (pos, found) in shown {
            let Some(b) = self.blocks.get(found.entry) else { continue };
            world::box_lines(world::block_box(*pos), b.color, 1.5, WorldDepth::ThroughWalls, &mut lines);
            if self.use_tracers.get() && b.tracers {
                if let Some(s) = start {
                    let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
                    lines.push(WorldLine::new(s, centre, b.color, 2.0, WorldDepth::ThroughWalls));
                }
            }
        }
        world::flush(draw, &lines, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_list_round_trips_through_the_profile() {
        let mut s = Search::default();
        let vape = json!({ "search": [
            { "blockname": to_b64_text("diamond_ore"), "color": 1, "color2": -16711936 },
            { "blockname": "Gold Ore", "enabled": false, "tracersEnabled": true },
            { "color2": 5 },
        ]});
        s.profile_load(&vape);
        assert_eq!(s.blocks.len(), 2);
        assert_eq!(s.blocks[0], SearchBlock { name: "diamond_ore".into(), color: 0xFF00_FF00, enabled: true, tracers: false });
        assert!(!s.blocks[1].enabled && s.blocks[1].tracers);
        let mut out = Map::new();
        s.profile_save(&mut out);
        let mut back = Search::default();
        back.profile_load(&Json::Object(out));
        assert_eq!(back.blocks, s.blocks);
    }
}

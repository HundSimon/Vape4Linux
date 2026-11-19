//! SpawnerFinder (`module/render/SpawnerFinder.java`; spec `render/SpawnerFinder.md`): a label
//! above every mob spawner showing its mob and the distance. The host cannot list block entities
//! on the client, so spawners are found by a time-sliced block scan around the player.

use std::collections::HashMap;

use mod_api::{BlockKey, ClientHost, DrawContext, Host, Tag};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, NumberValue, ValueRef};
use crate::modules::render::scan::Sweep;
use crate::render::screen;

static INFO: ModuleInfo = ModuleInfo {
    name: "SpawnerFinder",
    category: Category::Render,
    description: "",
    default_key: None,
    visible_by_default: true,
    // (int) moduleId
    color: 0xFF98_3AFD,
};

const BUDGET: usize = 20_000;
/// Horizontal and vertical reach of the scan.
const REACH: [i32; 3] = [64, 40, 64];

pub struct SpawnerFinder {
    scale: NumberValue,
    show_distance: BoolValue,
    whitelist: ListValue,
    sweep: Sweep,
    spawner: Option<BlockKey>,
    /// Spawner positions and their mob name (`Zombie`), "" when unknown.
    found: HashMap<[i32; 3], String>,
}

impl Default for SpawnerFinder {
    fn default() -> Self {
        Self {
            scale: NumberValue::new("Scale", "Scale", 1.0, 0.1, 1.5, 0.1),
            show_distance: BoolValue::new("Show distance", "Show distance", true),
            whitelist: ListValue::new(
                "Spawner names-whitelist",
                "Spawners",
                &["Zombie", "Skeleton", "Creeper", "Spider"],
            ),
            sweep: Sweep::default(),
            spawner: None,
            found: HashMap::new(),
        }
    }
}

/// `minecraft:cave_spider` -> `Cave Spider`.
pub fn display_name(entity_id: &str) -> String {
    let path = entity_id.rsplit_once(':').map_or(entity_id, |(_, p)| p);
    path.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The label text: `§a[§f12§a]§r Zombie spawner`.
pub fn label(name: &str, distance: i32, show_distance: bool) -> String {
    let prefix = if show_distance { format!("§a[§f{distance}§a]§r ") } else { String::new() };
    format!("{prefix}{name} spawner")
}

fn spawner_name(host: &dyn ClientHost, level: mod_api::LevelRef, pos: [i32; 3]) -> String {
    let h: &dyn Host = host;
    let Some(entity) = h.block_entity(level, pos) else { return String::new() };
    let Some(data) = entity.data(h) else { return String::new() };
    let root = Tag::Compound(data);
    match root.get("SpawnData").and_then(|d| d.get("entity")).and_then(|e| e.get("id")) {
        Some(Tag::String(id)) => display_name(&id.to_string_lossy()),
        _ => String::new(),
    }
}

impl Module for SpawnerFinder {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Number(&mut self.scale),
            ValueRef::Bool(&mut self.show_distance),
            ValueRef::List(&mut self.whitelist),
        ]
    }

    fn on_enable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.found.clear();
        self.sweep.reset();
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.found.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.found.clear();
        self.sweep.reset();
    }

    fn tick_post(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        if self.spawner.is_none() {
            self.spawner = host.block_key("minecraft:spawner");
        }
        let Some(spawner) = self.spawner else { return };
        let h: &dyn Host = host;
        let center = [me.pos[0] as i32, me.pos[1] as i32, me.pos[2] as i32];
        let mut hits = Vec::new();
        let mut gone = Vec::new();
        self.sweep.run(center, REACH, BUDGET, |p| match me.level.block(h, p) {
            Some(b) if b == spawner => hits.push(p),
            _ => gone.push(p),
        });
        for p in gone {
            self.found.remove(&p);
        }
        for p in hits {
            let known = self.found.get(&p).is_some_and(|n| !n.is_empty());
            if !known {
                self.found.insert(p, spawner_name(host, me.level, p));
            }
        }
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, _: &mut Cx) {
        if self.found.is_empty() {
            return;
        }
        let Some(cam) = host.camera() else { return };
        let size = draw.size();
        for (pos, name) in &self.found {
            if !self.whitelist.matches(name, true) {
                continue;
            }
            let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) - 0.25 + 0.5, f64::from(pos[2]) + 0.5];
            let dist = ((f64::from(pos[0]) - cam.position[0]).powi(2)
                + (f64::from(pos[1]) - cam.position[1]).powi(2)
                + (f64::from(pos[2]) - cam.position[2]).powi(2))
            .sqrt();
            let Some([x, y]) = screen::to_gui(host, at, size) else { continue };
            let text = label(name, dist as i32, self.show_distance.get());
            let w = draw.text_width(&text);
            draw.fill([x - w / 2.0 - 2.0, y - 8.0, w + 4.0, 11.0], 0x8014_1414);
            draw.text(&text, [x - w / 2.0, y - 6.0], 0xFFFF_FFFF, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_labels() {
        assert_eq!(display_name("minecraft:cave_spider"), "Cave Spider");
        assert_eq!(display_name("minecraft:zombie"), "Zombie");
        assert_eq!(label("Zombie", 12, true), "§a[§f12§a]§r Zombie spawner");
        assert_eq!(label("", 5, false), " spawner");
    }
}

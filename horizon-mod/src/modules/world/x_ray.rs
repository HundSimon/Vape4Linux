//! XRay (`module/world/XRay.java`; spec `world/XRay.md`): only the listed blocks are meshed.
//! The mesher asks a block part ([`XRayPart`], attached in `lib.rs` to the [`TAGS`]) about each
//! block state; the module shares its block list with the part through [`VISIBLE`] and asks
//! for a remesh when it changes. Blocks outside those tags (bedrock, some decoration) stay
//! drawn. Opacity, Cave Mode and the gamma change need renderer hooks the host does not have.

use std::collections::HashSet;
use std::sync::RwLock;

use mod_api::{BlockPart, BlockRenderVisibilityEvent, ClientHost, Host};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ListValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Xray",
    category: Category::Hidden,
    description: "Renders whitelisted blocks through walls.",
    default_key: None,
    visible_by_default: true,
    // (int) MODULE_ID_KEY
    color: 0xFF00_FFFF,
};

pub struct XRay {
    opacity: NumberValue,
    cave_mode: BoolValue,
    blocks: ListValue,
    /// Block ids of the enabled list entries, rebuilt every tick.
    targets: HashSet<String>,
}

/// Block tags the part is attached to: together they hold almost every solid block.
pub const TAGS: [&str; 5] = [
    "minecraft:mineable/pickaxe",
    "minecraft:mineable/shovel",
    "minecraft:mineable/axe",
    "minecraft:mineable/hoe",
    "minecraft:replaceable",
];

/// The blocks that stay drawn while XRay is on; None while it is off. Written by the module,
/// read by the part when the mesher asks.
pub static VISIBLE: RwLock<Option<HashSet<String>>> = RwLock::new(None);

fn publish(targets: Option<&HashSet<String>>) {
    let mut v = VISIBLE.write().unwrap_or_else(|e| e.into_inner());
    *v = targets.cloned();
}

/// Hides every block not on the list while the module is on.
pub struct XRayPart;

#[mod_api::horizon_part]
impl BlockPart for XRayPart {
    fn block_render_visibility(&self, host: &dyn ClientHost, event: &mut BlockRenderVisibilityEvent) {
        let v = VISIBLE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(visible) = v.as_ref() {
            let h: &dyn Host = host;
            event.hidden |= !visible.contains(&event.state.block().id(h));
        }
    }
}

impl Default for XRay {
    fn default() -> Self {
        Self {
            opacity: NumberValue::new("Opacity", "Opacity", 60.0, 0.0, 255.0, 1.0),
            cave_mode: BoolValue::new("Cave Mode", "Cave Mode", false),
            blocks: ListValue::new(
                "xray-blocks",
                "Xray Blocks",
                &[
                    "Gold Ore",
                    "Iron Ore",
                    "Diamond Ore",
                    "Emerald Ore",
                    "Lapis Lazuli Ore",
                    "Gold Block",
                    "Iron Block",
                    "Diamond Block",
                    "Emerald Block",
                ],
            ),
            targets: HashSet::new(),
        }
    }
}

/// `Lapis Lazuli Ore` -> `minecraft:lapis_ore`: the list name as a block id.
pub fn target_id(name: &str) -> String {
    let id = crate::modules::render::scan::block_id(name);
    id.replace("lapis_lazuli_ore", "lapis_ore")
}

fn target_set(list: &ListValue) -> HashSet<String> {
    list.items.iter().filter(|i| i.enabled).map(|i| target_id(&i.text)).collect()
}

impl XRay {
    /// Whether a block is hidden from the mesher while the module is on: everything that is not
    /// on the list.
    #[cfg(test)]
    fn hides(&self, block_id: &str) -> bool {
        !self.targets.contains(block_id)
    }

    /// The opacity and Cave Mode the renderer should use: `(alpha 0..=255, cave mode)`.
    #[allow(dead_code)]
    pub fn render_settings(&self) -> (u8, bool) {
        (self.opacity.get() as u8, self.cave_mode.get())
    }
}

impl Module for XRay {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Number(&mut self.opacity), ValueRef::Bool(&mut self.cave_mode), ValueRef::List(&mut self.blocks)]
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.targets = target_set(&self.blocks);
        publish(Some(&self.targets));
        cx.actions.push(Action::RefreshRenderVisibility);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        publish(None);
        cx.actions.push(Action::RefreshRenderVisibility);
    }

    fn tick_pre(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        let next = target_set(&self.blocks);
        if next != self.targets {
            self.targets = next;
            publish(Some(&self.targets));
            cx.actions.push(Action::RefreshRenderVisibility);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_ids() {
        assert_eq!(target_id("Diamond Ore"), "minecraft:diamond_ore");
        assert_eq!(target_id("Lapis Lazuli Ore"), "minecraft:lapis_ore");
    }

    #[test]
    fn only_listed_blocks_stay_visible() {
        let mut x = XRay::default();
        x.targets = target_set(&x.blocks);
        assert!(!x.hides("minecraft:diamond_ore"));
        assert!(!x.hides("minecraft:lapis_ore"));
        assert!(x.hides("minecraft:stone"));
        x.blocks.items[2].enabled = false;
        assert!(target_set(&x.blocks).iter().all(|b| b != "minecraft:diamond_ore"));
        assert_eq!(x.render_settings(), (60, false));
    }
}

//! AutoTool (`module/utility/AutoTool.java`). Holds the fastest tool for the block under the
//! crosshair, or the strongest weapon for an entity, and can switch back afterwards.

use mod_api::{ClientHost, CrosshairTarget, Host};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, Stack, HOTBAR, MINEABLE};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoTool",
    category: Category::World,
    description: "Automatically swaps your hand to the appropriate tool",
    default_key: None,
    visible_by_default: true,
    // (int) -983995720679623614L is 0x0062F442; Minecraft's text renderer makes a colour with no
    // alpha opaque.
    color: 0xFF62_F442,
};

const ID_INSTANT: &str = "Swap weapon-Instant swap";
const ID_BACK_DELAY: &str = "Swap back-Swap back delay";

pub struct AutoTool {
    swap_to_delay: NumberValue,
    swap_weapon: BoolValue,
    instant_swap: BoolValue,
    swap_back: BoolValue,
    swap_back_delay: NumberValue,
    require_mouse_down: BoolValue,
    only_while_sneaking: BoolValue,
    original: Option<u8>,
    swapped: bool,
    swap_pending: bool,
    back_pending: bool,
    swap_at: u64,
    back_at: u64,
}

impl Default for AutoTool {
    fn default() -> Self {
        Self {
            swap_to_delay: NumberValue::new("Swap to delay", "Swap to delay", 50.0, 0.0, 500.0, 50.0),
            swap_weapon: BoolValue::new("Swap weapon", "Swap weapon", true),
            instant_swap: BoolValue::new(ID_INSTANT, "Instant swap", true),
            swap_back: BoolValue::new("Swap back", "Swap back", false),
            swap_back_delay: NumberValue::new(ID_BACK_DELAY, "Swap back delay", 350.0, 50.0, 1000.0, 50.0),
            require_mouse_down: BoolValue::new("Require mouse down", "Require mouse down", true),
            only_while_sneaking: BoolValue::new("Only while sneaking", "Only while sneaking", false),
            original: None,
            swapped: false,
            swap_pending: false,
            back_pending: false,
            swap_at: 0,
            back_at: 0,
        }
    }
}

/// The hotbar slot whose score beats 1 by the most.
fn best(hotbar: &[Option<Stack>], score: impl Fn(&Stack) -> Option<f64>) -> Option<u8> {
    let mut best = (None, 1.0);
    for (i, s) in hotbar.iter().enumerate() {
        if let Some(v) = s.as_ref().and_then(&score) {
            if v > best.1 {
                best = (Some(i as u8), v);
            }
        }
    }
    best.0
}

/// The weapon slot: swords and axes by Vape's weapon score, swords ahead on a tie.
pub fn best_weapon(hotbar: &[Option<Stack>]) -> Option<u8> {
    best(hotbar, |s| {
        let p = s.path();
        let sword = p.ends_with("_sword");
        (sword || p.ends_with("_axe")).then(|| inventory::weapon_score(s) + if sword { 0.01 } else { 0.0 })
    })
}

/// The tool slot for a block: the destroy speed, halved for an axe with Sharpness.
pub fn best_tool(hotbar: &[Option<Stack>], block: &str, mineable: [bool; 4]) -> Option<u8> {
    best(hotbar, |s| {
        let v = inventory::destroy_speed(&s.id, block, mineable);
        Some(if s.path().ends_with("_axe") && s.enchant("sharpness") > 0 { v / 2.0 } else { v })
    })
}

impl AutoTool {
    fn find(&self, host: &dyn ClientHost, inv: &Inv, target: &Option<CrosshairTarget>) -> Option<u8> {
        let h: &dyn Host = host;
        let hotbar: Vec<Option<Stack>> = (0..9).map(|i| inv.get(HOTBAR + i).cloned()).collect();
        match target {
            Some(CrosshairTarget::Block { pos, .. }) => {
                let level = host.local_player()?.entity().level(h)?;
                let block = level.block(h, [pos.x, pos.y, pos.z])?;
                let mineable = MINEABLE.map(|t| host.block_in_tag(block, t).unwrap_or(false));
                best_tool(&hotbar, &block.id(h), mineable)
            }
            Some(CrosshairTarget::Entity { .. }) if self.swap_weapon.get() => best_weapon(&hotbar),
            _ => None,
        }
    }
}

impl Module for AutoTool {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Number(&mut self.swap_to_delay),
            ValueRef::Bool(&mut self.swap_weapon),
            ValueRef::Bool(&mut self.instant_swap),
            ValueRef::Bool(&mut self.swap_back),
            ValueRef::Number(&mut self.swap_back_delay),
            ValueRef::Bool(&mut self.require_mouse_down),
            ValueRef::Bool(&mut self.only_while_sneaking),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            ID_INSTANT => self.swap_weapon.get(),
            ID_BACK_DELAY => self.swap_back.get(),
            _ => true,
        }
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if host.observed_screen_id().is_some() {
            return;
        }
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
        let h: &dyn Host = host;
        let target = host.crosshair_target();
        let current = inv.selected as u8;
        let mut best = self.find(host, &inv, &target);
        if self.require_mouse_down.get() && !cx.mouse[0] {
            best = None;
        }
        if self.only_while_sneaking.get() && !me.entity.is_shift_key_down(h).unwrap_or(false) {
            best = None;
        }
        let now = cx.now;
        if self.swapped && self.swap_back.get() && !self.back_pending && best.is_none() && self.original.is_some() {
            self.back_pending = true;
            self.back_at = now;
        }
        if self.back_pending {
            if self.swapped && now.saturating_sub(self.back_at) >= self.swap_back_delay.get() as u64 {
                if let Some(o) = self.original {
                    cx.actions.push(Action::SelectSlot(o));
                }
                (self.swapped, self.back_pending, self.original) = (false, false, None);
            }
            return;
        }
        if !self.swap_pending && best.is_some_and(|b| b != current) {
            self.swap_pending = true;
            self.swap_at = now;
        }
        if self.swap_pending {
            let mut go = now.saturating_sub(self.swap_at) >= self.swap_to_delay.get() as u64;
            if self.swap_weapon.get() && self.instant_swap.get() && matches!(target, Some(CrosshairTarget::Entity { .. })) {
                go = true;
            }
            if go {
                self.original.get_or_insert(current);
                if let Some(b) = best.filter(|&b| b != current) {
                    cx.actions.push(Action::SelectSlot(b));
                    self.swapped = true;
                }
                self.swap_pending = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str) -> Option<Stack> {
        Some(Stack { id: id.into(), count: 1, ..Default::default() })
    }

    #[test]
    fn picks() {
        let bar = vec![s("minecraft:dirt"), s("minecraft:iron_pickaxe"), s("minecraft:diamond_shovel"), s("minecraft:stone_sword"), s("minecraft:iron_axe")];
        assert_eq!(best_tool(&bar, "minecraft:stone", [true, false, false, false]), Some(1));
        assert_eq!(best_tool(&bar, "minecraft:dirt", [false, false, true, false]), Some(2));
        assert_eq!(best_tool(&bar, "minecraft:bedrock", [false; 4]), None);
        // Iron axe (9 damage) beats a stone sword (5).
        assert_eq!(best_weapon(&bar), Some(4));
    }
}

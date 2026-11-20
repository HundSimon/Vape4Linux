//! AutoArmor (`module/utility/AutoArmor.java`). Puts on the best armour in the inventory, one
//! shift-click at a time with a random delay, optionally opening the inventory to do it.

use mod_api::{ClientHost, MenuClick, MouseButton};

use crate::core::actions::Action;
use crate::core::inventory::{self, Guard, GuardInput, Inv, Queue, BOOTS, HELMET, STORAGE};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoArmor",
    category: Category::Inventory,
    description: "Automatically equips armor when needed.",
    default_key: None,
    visible_by_default: true,
    // (int) -516952979702363148L
    color: 0xFF42_CBF4,
};

pub struct AutoArmor {
    open_inventory: BoolValue,
    inventory_only: BoolValue,
    check_durability: BoolValue,
    drop_equipped: BoolValue,
    combat_check: BoolValue,
    delay: RangeValue,
    queue: Queue,
    guard: Guard,
}

impl Default for AutoArmor {
    fn default() -> Self {
        Self {
            open_inventory: BoolValue::new("Open inventory", "Open inventory", true),
            inventory_only: BoolValue::new("Inventory only", "Inventory only", true),
            check_durability: BoolValue::new("Check durability", "Check durability", true),
            drop_equipped: BoolValue::new("Drop equipped", "Drop equipped", false),
            combat_check: BoolValue::new("Combat check", "Combat check", false),
            delay: RangeValue::new("Delay", "Delay", (100.0, 120.0), 1.0, 200.0, 1.0),
            queue: Queue::default(),
            guard: Guard::new(20),
        }
    }
}

/// The inventory slot holding better armour for `armor_slot` than what is worn, if any.
pub fn best_armor(slots: &[Option<inventory::Stack>], armor_slot: usize, durability: bool) -> Option<usize> {
    let get = |i: usize| slots.get(i).and_then(Option::as_ref);
    let (mut best_score, mut best_damage) =
        get(armor_slot).map_or((0.0, 999.0), |s| (inventory::auto_armor_score(s), f64::from(s.damage)));
    let mut best = None;
    for i in STORAGE {
        let Some(s) = get(i) else { continue };
        if inventory::armor_slot(&s.id) != Some(armor_slot) {
            continue;
        }
        let (score, damage) = (inventory::auto_armor_score(s), f64::from(s.damage));
        if score > best_score {
            (best, best_score, best_damage) = (Some(i), score, damage);
        } else if durability && score == best_score && damage < best_damage {
            (best, best_damage) = (Some(i), damage);
        }
    }
    best
}

impl AutoArmor {
    fn delay(&self, cx: &mut Cx) -> u64 {
        inventory::delay_ms(&self.delay, cx.rng)
    }
}

impl Module for AutoArmor {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.open_inventory),
            ValueRef::Bool(&mut self.inventory_only),
            ValueRef::Bool(&mut self.check_durability),
            ValueRef::Bool(&mut self.drop_equipped),
            ValueRef::Bool(&mut self.combat_check),
            ValueRef::Range(&mut self.delay),
        ]
    }

    fn detailed_suffix(&self) -> Option<String> {
        (self.combat_check.get() && self.guard.blocked()).then(|| "§c[In Combat]".to_owned())
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.queue.reset();
        cx.claims.inventory.unlock(INFO.name);
    }

    fn level_load(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.guard.reset();
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
        if !inventory::exclusive(&mut cx.claims.inventory, INFO.name, !self.queue.is_empty()) {
            self.queue.clear();
            return;
        }
        let now = cx.now;
        let _ = self.queue.track_screen(inv.screen.as_deref(), now);
        if !inv.is_player_menu() {
            return;
        }
        let in_inv = inv.in_inventory_screen();
        if (self.open_inventory.get() || self.inventory_only.get()) && !in_inv {
            self.queue.clear();
            if self.inventory_only.get() {
                return;
            }
        }
        let d = self.delay(cx);
        if !self.queue.open_elapsed(now, 100 + d) {
            return;
        }
        let d = self.delay(cx);
        if self.queue.step(now, d, cx.actions) {
            return;
        }
        if self.queue.closing {
            if inv.screen.is_some() {
                cx.actions.push(Action::CloseScreen);
            }
            self.queue.pressed_open = false;
            self.queue.closing = false;
            return;
        }
        if self.combat_check.get() {
            self.guard.update(&GuardInput::read(host, &me, &cx.positions.living, cx.social, cx.mouse[0]));
            if self.guard.blocked() {
                self.queue.reset_open_timer(now);
                return;
            }
        }
        for slot in HELMET..=BOOTS {
            let Some(candidate) = best_armor(&inv.slots, slot, self.check_durability.get()) else { continue };
            if self.open_inventory.get() && !in_inv {
                let d = self.delay(cx);
                if self.queue.open_elapsed(now, 200 + d) {
                    cx.actions.push(Action::OpenInventory);
                    self.queue.pressed_open = true;
                }
                return;
            }
            if inv.get(slot).is_some() {
                if self.drop_equipped.get() {
                    self.queue.push(MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left });
                    self.queue.push(MenuClick::Pickup { slot: None, button: MouseButton::Left });
                } else {
                    self.queue.push(MenuClick::QuickMove { slot });
                }
            }
            self.queue.push(MenuClick::QuickMove { slot: candidate });
        }
        if self.queue.pressed_open && self.queue.is_empty() {
            self.queue.closing = true;
            self.queue.reset_open_timer(now);
        }
        // Hold the lock from the tick the clicks were planned.
        inventory::exclusive(&mut cx.claims.inventory, INFO.name, !self.queue.is_empty());
    }

    fn debug(&self) -> String {
        format!("queued {} blocked {}", self.queue.len(), self.guard.blocked())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::Stack;

    fn s(id: &str, damage: u32) -> Option<Stack> {
        Some(Stack { id: id.into(), count: 1, damage, ..Default::default() })
    }

    #[test]
    fn picks_better_armor() {
        let mut slots = vec![None; 46];
        slots[6] = s("minecraft:iron_chestplate", 0);
        slots[12] = s("minecraft:diamond_chestplate", 100);
        slots[13] = s("minecraft:diamond_chestplate", 10);
        slots[20] = s("minecraft:golden_helmet", 0);
        assert_eq!(best_armor(&slots, 6, true), Some(13));
        assert_eq!(best_armor(&slots, 6, false), Some(12));
        assert_eq!(best_armor(&slots, 5, true), Some(20));
        assert_eq!(best_armor(&slots, 7, true), None);
        slots[6] = s("minecraft:diamond_chestplate", 5);
        assert_eq!(best_armor(&slots, 6, true), None);
    }
}

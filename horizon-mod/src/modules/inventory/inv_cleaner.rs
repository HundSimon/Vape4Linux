//! InvCleaner (`module/utility/InvCleaner.java`). Drops blacklisted items, food other than
//! golden apples, harmful splash potions and, with "Best Items", every sword, axe, pickaxe, bow
//! and armour piece but the best of each. "On Key" opens the inventory, cleans once and turns
//! off; "Toggle" cleans whenever something is left to drop.

use mod_api::{ClientHost, Host, MenuClick, MouseButton};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, Queue, Stack, BOOTS, HELMET};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ListValue, ModeValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "InvCleaner",
    category: Category::Inventory,
    description: "Cleans blacklisted items from your inventory",
    default_key: None,
    visible_by_default: false,
    // (int) -3117147329120510770L
    color: 0xFF36_DCCE,
};

const ID_OPEN: &str = "Activation-Open Inventory";
const ID_ONLY: &str = "Activation-Inventory Only";

/// Vape's default blacklist (legacy ids 280, 287, 318, 345, 288, 374, 116, 54, 145).
const DEFAULT_BLACKLIST: &[&str] =
    &["stick", "string", "flint", "compass", "feather", "glass_bottle", "enchanting_table", "chest", "anvil"];

/// Effects a splash potion is thrown out for.
const BAD_EFFECTS: &[&str] = &[
    "poison", "instant_damage", "slowness", "weakness", "blindness", "mining_fatigue", "nausea", "hunger", "wither",
    "levitation", "unluck", "darkness", "bad_omen",
];

pub struct InvCleaner {
    activation: ModeValue,
    delay: RangeValue,
    open_inventory: BoolValue,
    inventory_only: BoolValue,
    best_items: BoolValue,
    negative_potions: BoolValue,
    remove_food: BoolValue,
    blacklist: ListValue,
    queue: Queue,
    active: bool,
    done: bool,
    opened: bool,
}

impl Default for InvCleaner {
    fn default() -> Self {
        Self {
            activation: ModeValue::new("Activation", "Activation", &["On Key", "Toggle"], 0),
            delay: RangeValue::new("Delay", "Delay", (100.0, 120.0), 1.0, 200.0, 1.0),
            open_inventory: BoolValue::new(ID_OPEN, "Open Inventory", true),
            inventory_only: BoolValue::new(ID_ONLY, "Inventory Only", true),
            best_items: BoolValue::new("Best Items", "Best Items", true),
            negative_potions: BoolValue::new("Remove Negative Potions", "Remove Negative Potions", true),
            remove_food: BoolValue::new("Remove Food", "Remove Food", true),
            blacklist: ListValue::new("invcleaner-blacklisted", "Blacklisted", DEFAULT_BLACKLIST),
            queue: Queue::default(),
            active: false,
            done: false,
            opened: false,
        }
    }
}

/// What the cleaner keeps or drops.
pub struct Rules<'a> {
    pub best_items: bool,
    pub negative_potions: bool,
    pub food: bool,
    pub blacklisted: &'a dyn Fn(&Stack) -> bool,
}

/// `hotbarRegionOf`: the hotbar is searched first, then the inventory rows top down.
fn region(slot: usize) -> u8 {
    match slot {
        36..=44 => 0,
        9..=17 => 1,
        18..=26 => 2,
        _ => 3,
    }
}

/// The slot of the best item `kind` picks, ties to the first in region order.
fn best_of(slots: &[Option<Stack>], order: &[usize], kind: impl Fn(&Stack) -> bool, score: impl Fn(&Stack) -> f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for &i in order {
        let Some(s) = slots[i].as_ref().filter(|s| kind(s)) else { continue };
        let v = score(s);
        if best.is_none_or(|(_, b)| v > b) {
            best = Some((i, v));
        }
    }
    best.map(|b| b.0)
}

fn bad_potion(s: &Stack) -> bool {
    s.is_splash() && s.effects.iter().any(|e| BAD_EFFECTS.contains(&e.id.rsplit(':').next().unwrap_or(&e.id)))
}

/// `buildCleanupQueue`: the player-menu slots to drop, hotbar first.
pub fn plan(slots: &[Option<Stack>], rules: &Rules<'_>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| region(i));
    let path = |s: &Stack| s.path().to_owned();
    // Worn armour counts for the best piece but is never dropped.
    let mut armor = [None; 4];
    for &i in &order {
        let Some(s) = slots[i].as_ref() else { continue };
        let Some(a) = inventory::armor_slot(&s.id) else { continue };
        let k = a - HELMET;
        let score = inventory::armor_score(s);
        if armor[k].is_none_or(|(_, b)| score > b) {
            armor[k] = Some((i, score));
        }
    }
    let sword = best_of(slots, &order, |s| path(s).ends_with("_sword"), inventory::weapon_score);
    let pickaxe = best_of(slots, &order, |s| path(s).ends_with("_pickaxe"), inventory::tool_score);
    let bow = best_of(slots, &order, |s| path(s) == "bow", inventory::bow_score);
    let axe = best_of(slots, &order, |s| path(s).ends_with("_axe"), inventory::weapon_score);
    let mut out = Vec::new();
    for &i in &order {
        if (HELMET..=BOOTS).contains(&i) {
            continue;
        }
        let Some(s) = slots[i].as_ref() else { continue };
        let p = path(s);
        let not_best = |best: Option<usize>| best.is_some_and(|b| b != i);
        let spare_armor = inventory::armor_slot(&s.id).is_some_and(|a| armor[a - HELMET].is_some_and(|(b, _)| b != i));
        let spare = rules.best_items
            && ((p == "bow" && not_best(bow))
                || (p.ends_with("_pickaxe") && not_best(pickaxe))
                || (p.ends_with("_sword") && not_best(sword))
                || (p.ends_with("_axe") && not_best(axe)));
        let food = rules.food && items::is_food(&s.id) && !p.contains("golden_apple");
        if spare_armor || (rules.blacklisted)(s) || spare || food || (rules.negative_potions && bad_potion(s)) {
            out.push(i);
        }
    }
    out
}

impl InvCleaner {
    fn on_key(&self) -> bool {
        self.activation.is("On Key")
    }

    fn open_inv(&self) -> bool {
        self.on_key() && self.open_inventory.get()
    }

    fn finish(&mut self, inv: &Inv, cx: &mut Cx) {
        if self.on_key() {
            self.done = true;
            if self.open_inv() && inv.in_inventory_screen() {
                cx.actions.push(Action::CloseScreen);
            }
        } else {
            self.active = false;
        }
    }
}

impl Module for InvCleaner {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.activation),
            ValueRef::Range(&mut self.delay),
            ValueRef::Bool(&mut self.open_inventory),
            ValueRef::Bool(&mut self.inventory_only),
            ValueRef::Bool(&mut self.best_items),
            ValueRef::Bool(&mut self.negative_potions),
            ValueRef::Bool(&mut self.remove_food),
            ValueRef::List(&mut self.blacklist),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            ID_OPEN => self.on_key(),
            ID_ONLY => !self.on_key(),
            _ => true,
        }
    }

    fn on_enable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.queue.reset();
        (self.active, self.done, self.opened) = (false, false, false);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.inventory.unlock(INFO.name);
        self.queue.reset();
        self.active = false;
    }

    fn wants_disable(&self) -> bool {
        self.done
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if self.done {
            return;
        }
        if !inventory::exclusive(&mut cx.claims.inventory, INFO.name, self.active) {
            self.active = false;
            return;
        }
        let Some(inv) = Inv::read(host) else { return };
        let in_inv = inv.in_inventory_screen();
        if !self.active {
            if !in_inv && self.open_inv() {
                if !self.opened {
                    cx.actions.push(Action::OpenInventory);
                    self.opened = true;
                }
                return;
            }
            if !inv.is_player_menu() {
                return;
            }
            let list = &self.blacklist;
            let blacklisted = |s: &Stack| !list.items.is_empty() && crate::modules::inventory::refill::list_matches(list, s);
            let rules = Rules {
                best_items: self.best_items.get(),
                negative_potions: self.negative_potions.get(),
                food: self.remove_food.get(),
                blacklisted: &blacklisted,
            };
            for slot in plan(&inv.slots, &rules) {
                self.queue.push(MenuClick::Pickup { slot: Some(slot), button: MouseButton::Left });
                self.queue.push(MenuClick::Pickup { slot: None, button: MouseButton::Left });
                self.active = true;
            }
            if !self.active && self.on_key() {
                self.finish(&inv, cx);
            }
            inventory::exclusive(&mut cx.claims.inventory, INFO.name, self.active);
            return;
        }
        let h: &dyn Host = host;
        let creative = host.local_player().and_then(|p| p.is_creative(h)).unwrap_or(false);
        if !self.on_key() && self.inventory_only.get() && (!in_inv || creative) {
            return;
        }
        if self.open_inv() && !in_inv {
            // The player closed the inventory: stop.
            self.queue.reset();
            self.done = true;
            return;
        }
        let d = inventory::delay_ms(&self.delay, cx.rng);
        if self.queue.step(cx.now, d, cx.actions) {
            return;
        }
        self.finish(&inv, cx);
        inventory::exclusive(&mut cx.claims.inventory, INFO.name, self.active);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::potion_effects;

    fn s(id: &str) -> Option<Stack> {
        Some(Stack { id: id.into(), count: 1, ..Default::default() })
    }

    #[test]
    fn plans() {
        let mut slots: Vec<Option<Stack>> = vec![None; 46];
        slots[5] = s("minecraft:iron_helmet");
        slots[9] = s("minecraft:stick");
        slots[10] = s("minecraft:stone_sword");
        slots[11] = s("minecraft:leather_helmet");
        slots[12] = s("minecraft:cooked_beef");
        slots[13] = s("minecraft:golden_apple");
        slots[14] = Some(Stack { id: "minecraft:splash_potion".into(), count: 1, effects: potion_effects("minecraft:poison"), ..Default::default() });
        slots[15] = Some(Stack { id: "minecraft:splash_potion".into(), count: 1, effects: potion_effects("minecraft:healing"), ..Default::default() });
        slots[36] = s("minecraft:diamond_sword");
        let black = |s: &Stack| s.path() == "stick";
        let rules = Rules { best_items: true, negative_potions: true, food: true, blacklisted: &black };
        assert_eq!(plan(&slots, &rules), vec![9, 10, 11, 12, 14]);
        let rules = Rules { best_items: false, negative_potions: false, food: false, blacklisted: &|_| false };
        // A worse helmet still goes; everything else stays.
        assert_eq!(plan(&slots, &rules), vec![11]);
    }
}

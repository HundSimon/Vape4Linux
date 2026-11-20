//! ArmorSwitch (`module/utility/ArmorSwitch.java`). A one-shot: opens the inventory, swaps every
//! worn piece for the other configured set, three clicks a piece, then turns itself off.

use mod_api::{ClientHost, Host, MenuClick, MouseButton};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, BOOTS, HELMET, STORAGE};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{ModeValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "ArmorSwitch",
    category: Category::Inventory,
    description: "Switches between armor sets",
    default_key: None,
    visible_by_default: true,
    color: 0,
};

const SETS: &[&str] = &["Diamond", "Gold", "Iron", "Leather", "Chain"];

/// The id prefix of a set's armour.
pub fn set_material(option: &str) -> &'static str {
    match option {
        "Diamond" => "diamond",
        "Gold" => "golden",
        "Iron" => "iron",
        "Leather" => "leather",
        _ => "chainmail",
    }
}

pub struct ArmorSwitch {
    set1: ModeValue,
    set2: ModeValue,
    delay: NumberValue,
    screen_ready: bool,
    collecting: bool,
    finished: bool,
    done: bool,
    /// The armour slot being filled (5..=8) and the click within it (0..3).
    slot: usize,
    phase: u8,
    targets: [usize; 4],
    last_click: u64,
}

impl Default for ArmorSwitch {
    fn default() -> Self {
        Self {
            set1: ModeValue::new("Set 1", "Set 1", SETS, 0),
            set2: ModeValue::new("Set 2", "Set 2", SETS, 1),
            delay: NumberValue::new("Delay", "Delay", 100.0, 0.0, 200.0, 1.0),
            screen_ready: false,
            collecting: false,
            finished: false,
            done: false,
            slot: HELMET,
            phase: 0,
            targets: [0; 4],
            last_click: 0,
        }
    }
}

/// The material of the first armour piece worn.
fn worn_material(inv: &Inv) -> Option<String> {
    (HELMET..=BOOTS)
        .filter_map(|i| inv.get(i))
        .find(|s| inventory::armor_slot(&s.id).is_some())
        .map(|s| inventory::material(&s.id).to_owned())
}

/// The inventory slot of each piece (head to feet) of `material`; None unless all four are there.
pub fn find_set(slots: &[Option<inventory::Stack>], material: &str) -> Option<[usize; 4]> {
    let mut found = [0; 4];
    for i in STORAGE {
        let Some(s) = slots.get(i).and_then(Option::as_ref) else { continue };
        if inventory::material(&s.id) != material {
            continue;
        }
        if let Some(a) = inventory::armor_slot(&s.id) {
            found[a - HELMET] = i;
        }
    }
    found.iter().all(|&i| i != 0).then_some(found)
}

impl Module for ArmorSwitch {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Mode(&mut self.set1), ValueRef::Mode(&mut self.set2), ValueRef::Number(&mut self.delay)]
    }

    fn on_enable(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        (self.screen_ready, self.collecting, self.finished) = (false, false, false);
        (self.slot, self.phase, self.last_click) = (HELMET, 0, 0);
        let h: &dyn Host = host;
        self.done = host.local_player().and_then(|p| p.is_creative(h)).unwrap_or(false);
    }

    fn on_disable(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if inventory::is_inventory_screen(host.observed_screen_id().map(|s| s.id).as_deref()) {
            cx.actions.push(Action::CloseScreen);
        }
    }

    fn wants_disable(&self) -> bool {
        self.done
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if self.finished {
            self.done = true;
        }
        if self.done {
            return;
        }
        let Some(inv) = Inv::read(host) else { return };
        if !inv.in_inventory_screen() {
            if self.screen_ready {
                self.done = true;
            } else {
                cx.actions.push(Action::OpenInventory);
            }
            return;
        }
        if !self.screen_ready {
            self.screen_ready = true;
            return;
        }
        if self.collecting {
            if cx.now.saturating_sub(self.last_click) >= self.delay.get() as u64 {
                self.last_click = cx.now;
                let target = self.targets[self.slot - HELMET];
                let at = if self.phase == 1 { self.slot } else { target };
                cx.actions.push(Action::MenuClick(vec![MenuClick::Pickup { slot: Some(at), button: MouseButton::Left }]));
                self.phase += 1;
                if self.phase >= 3 {
                    self.phase = 0;
                    self.slot += 1;
                }
                if self.slot > BOOTS {
                    self.finished = true;
                }
            }
            return;
        }
        let Some(worn) = worn_material(&inv) else {
            self.done = true;
            return;
        };
        let wearing_set1 = worn == set_material(self.set1.get());
        let want = set_material(if wearing_set1 { self.set2.get() } else { self.set1.get() });
        match find_set(&inv.slots, want) {
            Some(t) => {
                self.targets = t;
                self.collecting = true;
            }
            None => self.done = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::Stack;

    #[test]
    fn finds_full_sets() {
        let mut slots: Vec<Option<Stack>> = vec![None; 46];
        for (i, p) in ["helmet", "chestplate", "leggings", "boots"].iter().enumerate() {
            slots[10 + i] = Some(Stack { id: format!("minecraft:golden_{p}"), count: 1, ..Default::default() });
        }
        assert_eq!(find_set(&slots, "golden"), Some([10, 11, 12, 13]));
        slots[13] = None;
        assert_eq!(find_set(&slots, "golden"), None);
        assert_eq!(set_material("Chain"), "chainmail");
    }
}

//! Refill (`module/utility/Refill.java`). A one-shot: opens the inventory, shift-clicks healing
//! items (splash potions of healing or regeneration, soup) into the empty or junk hotbar slots,
//! then closes it and turns itself off.

use mod_api::{ClientHost, MenuClick, MouseButton};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, Queue, Stack, HOTBAR};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ListValue, ModeValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Refill",
    category: Category::Inventory,
    description: "Refills your hotbar with healing items.",
    default_key: None,
    visible_by_default: true,
    color: 0,
};

const ID_ALLOWED: &str = "Hotbar clear-refill-alloweditems";

pub struct Refill {
    vertical: BoolValue,
    scatter: BoolValue,
    hotbar_clear: BoolValue,
    allowed: ListValue,
    delay: RangeValue,
    kind: ModeValue,
    queue: Queue,
    opened: bool,
    finished: bool,
    done: bool,
    last_click: u64,
}

impl Default for Refill {
    fn default() -> Self {
        Self {
            vertical: BoolValue::new("Vertical", "Vertical", false),
            scatter: BoolValue::new("Scatter", "Scatter", false),
            hotbar_clear: BoolValue::new("Hotbar clear", "Hotbar clear", false),
            allowed: ListValue::new(ID_ALLOWED, "Non Junk Items", &[]),
            delay: RangeValue::new("Delay", "Delay", (75.0, 125.0), 50.0, 200.0, 5.0),
            kind: ModeValue::new("Type", "Type", &["Both", "Pots", "Soup"], 0),
            queue: Queue::default(),
            opened: false,
            finished: false,
            done: false,
            last_click: 0,
        }
    }
}

/// An item-list entry against a stack's id, without a host (no block check).
pub fn list_matches(list: &ListValue, s: &Stack) -> bool {
    list.items.is_empty()
        || list.items.iter().filter(|i| i.enabled).any(|i| {
            let e = i.text.trim().to_ascii_lowercase();
            items::in_group(&e, &s.id, false) || s.id.eq_ignore_ascii_case(&e) || s.path().eq_ignore_ascii_case(&e)
        })
}

/// The main-inventory slots (9..=35) in the order Refill takes them: rows, or columns when
/// `vertical`.
pub fn scan_order(vertical: bool) -> Vec<usize> {
    if vertical {
        (0..9).flat_map(|c| (0..3).map(move |r| 9 + r * 9 + c)).collect()
    } else {
        (9..36).collect()
    }
}

impl Refill {
    fn soup(&self) -> bool {
        !self.kind.is("Pots")
    }

    fn healing(&self, s: &Stack) -> bool {
        inventory::is_healing(s, self.soup(), true)
    }

    /// Hotbar slots (0..=8) to fill: empty ones, and with "Hotbar clear" junk ones (anything
    /// not healing and not the first stack of an allowed item).
    fn targets(&self, inv: &Inv) -> Vec<usize> {
        let mut kept: Vec<String> = Vec::new();
        (0..9)
            .filter(|&i| match inv.get(HOTBAR + i) {
                None => true,
                Some(s) if self.hotbar_clear.get() => {
                    if self.healing(s) {
                        return false;
                    }
                    if list_matches(&self.allowed, s) && !kept.contains(&s.id) {
                        kept.push(s.id.clone());
                        return false;
                    }
                    true
                }
                Some(_) => false,
            })
            .collect()
    }

    fn plan(&mut self, inv: &Inv, cx: &mut Cx) {
        let targets = self.targets(inv);
        let mut heals: Vec<usize> = scan_order(self.vertical.get())
            .into_iter()
            .filter(|&i| inv.get(i).is_some_and(|s| self.healing(s)))
            .collect();
        if heals.is_empty() {
            self.finished = true;
            return;
        }
        if self.scatter.get() {
            for i in (1..heals.len()).rev() {
                heals.swap(i, cx.rng.below(i as i64 + 1) as usize);
            }
        }
        for (slot, hotbar) in heals.into_iter().zip(targets) {
            let pick = |s| MenuClick::Pickup { slot: Some(s), button: MouseButton::Left };
            if self.hotbar_clear.get() && inv.get(HOTBAR + hotbar).is_some() {
                self.queue.push(pick(slot));
                self.queue.push(pick(HOTBAR + hotbar));
                self.queue.push(pick(slot));
            } else {
                self.queue.push(MenuClick::QuickMove { slot });
                if cx.rng.chance(0.2) {
                    self.queue.push(MenuClick::QuickMove { slot });
                }
            }
        }
    }
}

impl Module for Refill {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.vertical),
            ValueRef::Bool(&mut self.scatter),
            ValueRef::Bool(&mut self.hotbar_clear),
            ValueRef::List(&mut self.allowed),
            ValueRef::Range(&mut self.delay),
            ValueRef::Mode(&mut self.kind),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != ID_ALLOWED || self.hotbar_clear.get()
    }

    fn on_enable(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        (self.opened, self.finished, self.done, self.last_click) = (false, false, false, 0);
        self.queue.clear();
        let Some(inv) = Inv::read(host) else {
            self.done = true;
            return;
        };
        let has_heal = (9..36).any(|i| inv.get(i).is_some_and(|s| self.healing(s)));
        self.done = self.targets(&inv).is_empty() || !has_heal;
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.opened = false;
        self.queue.clear();
    }

    fn wants_disable(&self) -> bool {
        self.done
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if self.done {
            return;
        }
        let Some(inv) = Inv::read(host) else { return };
        let in_inv = inv.in_inventory_screen();
        if !self.opened {
            if in_inv {
                self.opened = true;
            } else {
                cx.actions.push(Action::OpenInventory);
            }
            return;
        }
        if self.finished {
            if inv.screen.is_some() {
                cx.actions.push(Action::CloseScreen);
            }
            self.queue.clear();
            self.done = true;
            return;
        }
        if !in_inv {
            self.finished = true;
            return;
        }
        if !self.queue.is_empty() {
            if self.delay.high == 0.0 {
                while !self.queue.is_empty() {
                    self.queue.step_now(cx.actions);
                }
            } else {
                let d = inventory::delay_ms(&self.delay, cx.rng);
                if cx.now.saturating_sub(self.last_click) >= d {
                    self.queue.step_now(cx.actions);
                    self.last_click = cx.now;
                }
            }
            return;
        }
        self.plan(&inv, cx);
        if self.queue.is_empty() {
            self.finished = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders() {
        assert_eq!(scan_order(false)[..3], [9, 10, 11]);
        assert_eq!(scan_order(true)[..4], [9, 18, 27, 10]);
        assert_eq!(scan_order(true).len(), 27);
    }
}

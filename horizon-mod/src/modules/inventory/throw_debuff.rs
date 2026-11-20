//! ThrowDebuff (`module/utility/ThrowDebuff.java`). A one-shot: throws the debuff splash potions
//! on the hotbar (Harming, Weakness, Poison, Slowness), then goes back to the slot it started on.

use mod_api::ClientHost;

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, Stack, HOTBAR};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ModeValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "ThrowDebuff",
    category: Category::Inventory,
    description: "",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

const ID_SCROLL_DELAY: &str = "Scroll-Scroll delay";
/// Each toggle's effect: Vape matched the potion's name ("Splash Potion of Harming").
const EFFECTS: [&str; 4] = ["instant_damage", "weakness", "poison", "slowness"];

pub struct ThrowDebuff {
    mode: ModeValue,
    debuffs: [BoolValue; 4],
    delay: RangeValue,
    scroll: BoolValue,
    scroll_delay: NumberValue,
    queue: Vec<u8>,
    saved: u8,
    throwing: bool,
    done: bool,
    last_throw: u64,
    last_scroll: u64,
    /// The slot the last selection asked for: the host's read lags a tick behind it.
    selected: u8,
}

impl Default for ThrowDebuff {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["All", "One of each", "First"], 1),
            debuffs: [
                BoolValue::new("Harming", "Harming", true),
                BoolValue::new("Weakness", "Weakness", true),
                BoolValue::new("Poison", "Poison", true),
                BoolValue::new("Slowness", "Slowness", true),
            ],
            delay: RangeValue::new("Delay", "Delay", (70.0, 120.0), 0.0, 200.0, 0.1),
            scroll: BoolValue::new("Scroll", "Scroll", false),
            scroll_delay: NumberValue::new(ID_SCROLL_DELAY, "Scroll delay", 100.0, 0.0, 200.0, 1.0),
            queue: Vec::new(),
            saved: 0,
            throwing: false,
            done: false,
            last_throw: 0,
            last_scroll: 0,
            selected: 0,
        }
    }
}

/// `collectDebuffs`: hotbar slots of enabled debuff potions, per the mode.
pub fn collect(hotbar: &[Option<Stack>], enabled: [bool; 4], mode: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut taken = [false; 4];
    for (i, s) in hotbar.iter().enumerate() {
        let Some(s) = s.as_ref().filter(|s| s.path().ends_with("splash_potion")) else { continue };
        for (k, effect) in EFFECTS.iter().enumerate() {
            if mode == "One of each" && taken[k] {
                continue;
            }
            if !enabled[k] || !s.has_effect(effect) {
                continue;
            }
            out.push(i as u8);
            taken[k] = true;
            if mode == "First" {
                return out;
            }
            break;
        }
    }
    out
}

impl ThrowDebuff {
    /// `selectHotbarSlotIncrementally`: true once `target` is held.
    fn select(&mut self, target: u8, cx: &mut Cx) -> bool {
        if !self.scroll.get() {
            self.selected = target;
            cx.actions.push(Action::SelectSlot(target));
            return true;
        }
        if cx.now.saturating_sub(self.last_scroll) < self.scroll_delay.get() as u64 {
            return false;
        }
        let cur = self.selected;
        if target == cur {
            self.last_scroll = cx.now;
            return true;
        }
        self.selected = if target > cur { cur + 1 } else { cur - 1 };
        cx.actions.push(Action::SelectSlot(self.selected));
        false
    }
}

impl Module for ThrowDebuff {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        let mut v = vec![ValueRef::Mode(&mut self.mode)];
        v.extend(self.debuffs.iter_mut().map(ValueRef::Bool));
        v.push(ValueRef::Range(&mut self.delay));
        v.push(ValueRef::Bool(&mut self.scroll));
        v.push(ValueRef::Number(&mut self.scroll_delay));
        v
    }

    fn value_visible(&self, id: &str) -> bool {
        id != ID_SCROLL_DELAY || self.scroll.get()
    }

    fn on_enable(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        (self.throwing, self.done, self.last_throw, self.last_scroll) = (false, false, 0, 0);
        let Some(inv) = Inv::read(host) else {
            self.done = true;
            return;
        };
        let hotbar: Vec<Option<Stack>> = (0..9).map(|i| inv.get(HOTBAR + i).cloned()).collect();
        let enabled = [0, 1, 2, 3].map(|k| self.debuffs[k].get());
        self.queue = collect(&hotbar, enabled, self.mode.get());
        self.saved = inv.selected as u8;
        self.selected = self.saved;
        self.done = self.queue.is_empty();
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.throwing {
            cx.actions.push(Action::Hold { key: "key.use", down: false });
        }
        self.throwing = false;
        self.queue.clear();
    }

    fn wants_disable(&self) -> bool {
        self.done
    }

    fn tick_pre(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.done {
            return;
        }
        if self.throwing {
            cx.actions.push(Action::Hold { key: "key.use", down: false });
            self.throwing = false;
            return;
        }
        let Some(&next) = self.queue.first() else {
            if self.select(self.saved, cx) {
                self.done = true;
            }
            return;
        };
        let d = inventory::delay_ms(&self.delay, cx.rng);
        if cx.now.saturating_sub(self.last_throw) >= d && self.select(next, cx) {
            cx.actions.push(Action::Hold { key: "key.use", down: true });
            cx.actions.push(Action::Click("key.use"));
            self.throwing = true;
            self.last_throw = cx.now;
            self.queue.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::potion_effects;

    fn pot(id: &str) -> Option<Stack> {
        Some(Stack { id: "minecraft:splash_potion".into(), count: 1, effects: potion_effects(id), ..Default::default() })
    }

    #[test]
    fn modes() {
        let bar = vec![pot("minecraft:harming"), pot("minecraft:strong_harming"), None, pot("minecraft:poison"), pot("minecraft:healing")];
        assert_eq!(collect(&bar, [true; 4], "All"), vec![0, 1, 3]);
        assert_eq!(collect(&bar, [true; 4], "One of each"), vec![0, 3]);
        assert_eq!(collect(&bar, [true; 4], "First"), vec![0]);
        assert_eq!(collect(&bar, [false, true, true, true], "All"), vec![3]);
    }
}

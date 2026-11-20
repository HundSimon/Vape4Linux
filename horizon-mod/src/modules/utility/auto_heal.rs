//! AutoHeal (`module/blatant/AutoHeal.java`). Below the health threshold it uses a soup (or a
//! custom healing item) from the hotbar and swaps back; in Silent mode it can also throw splash
//! potions (healing, regeneration, speed, resistance) at its feet. Empty bowls are thrown out or
//! stacked in slot 17, and "Replace" moves healing items from the inventory into empty hotbar
//! slots through the inventory screen.
//!
//! The Java registers it in the Hidden category, so it is kept for profiles and binds and never
//! shown in the GUI. Horizon gaps: "Silent" cannot send the use with a carried-item packet pair in
//! one tick (a click starts on a later tick), so it selects the slot, uses and swaps back two
//! ticks later; the potion throw turns the real view down to 89 degrees and back.

use mod_api::{ClientHost, Host, MenuClick, MouseButton, SwapWith};

use crate::core::actions::Action;
use crate::core::inventory::{Inv, Stack, HOTBAR, MAIN, OFFHAND};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, ModeValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoHeal",
    category: Category::Hidden,
    description: "Automatically heals for you when health is under threshold.",
    default_key: None,
    visible_by_default: true,
    // 16711819
    color: 0x00FF_008B,
};

const BOWL_MODE: &str = "Soup-Bowl Mode";
const POTIONS: &str = "Mode-Silent-Potions";
const REGEN: &str = "Mode-Silent-Potions-Regen";
const SPEED: &str = "Mode-Silent-Potions-Speed";
const RESISTANCE: &str = "Mode-Silent-Potions-Resistance";
const SLOT: &str = "Mode-Silent-Potions-Slot";
const CUSTOM_ITEMS: &str = "Use Custom Items-autoheal-customitems";
const SWAP_DELAY: &str = "Mode-Legit-Swap Delay";
/// Where stacked bowls are kept.
const BOWL_SLOT: usize = 17;
/// The use click starts on a later tick: swap back no sooner than two ticks after it.
const MIN_SWAP_MS: u64 = 100;

/// `shouldHeal`'s health test: the share of max health at or under `threshold` / 20.
pub fn low(health: f32, max: f32, threshold: f64) -> bool {
    health / max.max(1.0) <= (threshold.floor() / 20.0) as f32
}

/// `isHealingPotion`: what a splash potion is worth throwing for.
pub fn wanted_potion(s: &Stack, low_health: bool, regen_on: bool, has_regen: bool, speed_on: bool, has_speed: bool) -> bool {
    s.is_splash()
        && ((s.has_effect("instant_health") && low_health)
            || (s.has_effect("speed") && speed_on && !has_speed)
            || (s.has_effect("regeneration") && regen_on && low_health && !has_regen))
}

/// The empty-bowl handling of one tick (`manageInventory`): one gesture, or none.
pub fn bowl_clicks(slots: &[Option<Stack>], mode: &str) -> Option<Vec<MenuClick>> {
    let is_bowl = |s: usize| slots.get(s).and_then(Option::as_ref).is_some_and(|st| st.path() == "bowl");
    let slot = (MAIN..OFFHAND).find(|&s| is_bowl(s) && (mode != "Stack" || s != BOWL_SLOT))?;
    let pick = |s| MenuClick::Pickup { slot: Some(s), button: MouseButton::Left };
    match mode {
        "Throw" => Some(vec![MenuClick::Throw { slot, whole_stack: true }]),
        "Stack" => {
            let hotbar = slot >= HOTBAR;
            Some(if !is_bowl(BOWL_SLOT) {
                if hotbar {
                    vec![MenuClick::Swap { slot: BOWL_SLOT, with: SwapWith::Hotbar((slot - HOTBAR) as u8) }]
                } else {
                    vec![pick(slot), pick(BOWL_SLOT), pick(slot)]
                }
            } else if hotbar {
                vec![MenuClick::QuickMove { slot }]
            } else {
                vec![pick(slot), pick(BOWL_SLOT)]
            })
        }
        _ => None,
    }
}

struct SwapBack {
    slot: u8,
    at: u64,
    /// The view to turn back to after a potion throw.
    view: Option<(f32, f32)>,
}

pub struct AutoHeal {
    mode: ModeValue,
    soup: BoolValue,
    bowl_mode: ModeValue,
    potions: BoolValue,
    regen: BoolValue,
    speed: BoolValue,
    resistance: BoolValue,
    slot: NumberValue,
    custom: BoolValue,
    custom_items: ListValue,
    replace: BoolValue,
    health: NumberValue,
    delay: NumberValue,
    swap_delay: RangeValue,

    last_use: Option<u64>,
    swap_back: Option<SwapBack>,
    refill_open: bool,
}

impl Default for AutoHeal {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["Silent", "Legit"], 1),
            soup: BoolValue::new("Soup", "Soup", false),
            bowl_mode: ModeValue::new(BOWL_MODE, "Bowl Mode", &["Stack", "Throw", "None"], 0),
            potions: BoolValue::new(POTIONS, "Potions", false),
            regen: BoolValue::new(REGEN, "Regen", true),
            speed: BoolValue::new(SPEED, "Speed", false),
            resistance: BoolValue::new(RESISTANCE, "Resistance", false),
            slot: NumberValue::new(SLOT, "Slot", 6.0, 1.0, 9.0, 1.0),
            custom: BoolValue::new("Use Custom Items", "Use Custom Items", false),
            custom_items: ListValue::new(CUSTOM_ITEMS, "Healing Items", &["397:3"]),
            replace: BoolValue::new("Replace", "Replace", false),
            health: NumberValue::new("Health", "Health", 17.0, 1.0, 20.0, 1.0),
            delay: NumberValue::new("Delay", "Delay", 500.0, 50.0, 1000.0, 50.0),
            swap_delay: RangeValue::new(SWAP_DELAY, "Swap Delay", (75.0, 125.0), 0.0, 200.0, 5.0),
            last_use: None,
            swap_back: None,
            refill_open: false,
        }
    }
}

impl AutoHeal {
    fn silent(&self) -> bool {
        self.mode.is("Silent")
    }

    fn delay_passed(&self, now: u64) -> bool {
        self.last_use.is_none_or(|t| now.saturating_sub(t) >= self.delay.get() as u64)
    }

    /// `isHealingItem`: soup, or a custom healing item.
    fn healing_item(&self, host: &dyn ClientHost, inv: &Inv, slot: usize) -> bool {
        let Some(s) = inv.get(slot) else { return false };
        if self.soup.get() && s.path() == "mushroom_stew" {
            return true;
        }
        if !self.custom.get() {
            return false;
        }
        let h: &dyn Host = host;
        let stack = host.local_player().and_then(|p| p.container_menu(h)).and_then(|m| m.slot(h, slot).flatten());
        let hotbar = slot.checked_sub(HOTBAR).filter(|i| *i < 9);
        self.custom_items.items.iter().filter(|i| i.enabled).any(|i| items::entry_matches(&i.text, host, stack.as_ref(), hotbar))
    }

    fn use_slot(&mut self, slot: usize, inv: &Inv, view: Option<(f32, f32)>, cx: &mut Cx) {
        let wait = if self.silent() {
            MIN_SWAP_MS
        } else {
            let (lo, hi) = (self.swap_delay.low as i64, self.swap_delay.high as i64);
            (if hi > lo { cx.rng.range(lo, hi) } else { lo }).max(0) as u64 + MIN_SWAP_MS
        };
        if let Some((yaw, _)) = view {
            // `EventMotion.setRotationPitch(88.99f)`: throw at the feet.
            cx.actions.push(Action::Rotate { yaw, pitch: 88.99 });
        }
        cx.actions.push(Action::SelectSlot(slot as u8));
        cx.actions.push(Action::Click("key.use"));
        self.swap_back = Some(SwapBack { slot: inv.selected as u8, at: cx.now + wait, view });
        self.last_use = Some(cx.now);
    }

    /// The splash potion to throw now, moving one up from the inventory with "Replace".
    fn potion_slot(&self, host: &dyn ClientHost, me: &Me, inv: &Inv, cx: &mut Cx) -> Option<usize> {
        let h: &dyn Host = host;
        let effects: Vec<String> = me.living.effects(h).unwrap_or_default().iter().map(|e| e.id.id(h)).collect();
        let has = |id: &str| effects.iter().any(|e| e.ends_with(id));
        let hp = me.living.health(h).unwrap_or(20.0);
        let low_hp = f64::from(hp) <= self.health.get();
        let needs = (low_hp && (!self.regen.get() || !has(":regeneration")))
            || (self.speed.get() && !has(":speed"))
            || (self.resistance.get() && !has(":resistance"));
        if !needs || !me.on_ground || !self.delay_passed(cx.now) {
            return None;
        }
        let wanted = |s: usize| {
            inv.get(s).is_some_and(|st| wanted_potion(st, low_hp, self.regen.get(), has(":regeneration"), self.speed.get(), has(":speed")))
        };
        // The Java walks container slots 0..45 and takes the first; its hotbar test is `slot < 8`.
        let first = (0..OFFHAND).find(|&s| wanted(s))?;
        if (HOTBAR..OFFHAND).contains(&first) {
            return Some(first - HOTBAR);
        }
        if !self.replace.get() {
            return None;
        }
        let to = (self.slot.get() as usize).clamp(1, 9) - 1;
        cx.actions.push(Action::MenuClick(vec![MenuClick::Swap { slot: first, with: SwapWith::Hotbar(to as u8) }]));
        Some(to)
    }

    /// `manageInventory`: bowls, then refilling the hotbar.
    fn manage(&mut self, host: &dyn ClientHost, inv: &Inv, cx: &mut Cx) {
        if !self.refill_open && self.soup.get() && !self.bowl_mode.is("None") {
            if let Some(clicks) = bowl_clicks(&inv.slots, self.bowl_mode.get()) {
                cx.actions.push(Action::MenuClick(clicks));
                return;
            }
        }
        if !self.replace.get() {
            return;
        }
        let from = (MAIN..HOTBAR).find(|&s| self.healing_item(host, inv, s));
        let empty = (HOTBAR..OFFHAND).find(|&s| inv.get(s).is_none());
        if let (Some(from), Some(to)) = (from, empty) {
            if !self.refill_open && !self.silent() {
                cx.actions.push(Action::OpenInventory);
                self.refill_open = true;
                return;
            }
            cx.actions.push(Action::MenuClick(vec![MenuClick::Swap { slot: from, with: SwapWith::Hotbar((to - HOTBAR) as u8) }]));
            return;
        }
        if self.refill_open {
            self.refill_open = false;
            cx.actions.push(Action::CloseScreen);
        }
    }
}

impl Module for AutoHeal {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.mode),
            ValueRef::Bool(&mut self.soup),
            ValueRef::Mode(&mut self.bowl_mode),
            ValueRef::Bool(&mut self.potions),
            ValueRef::Bool(&mut self.regen),
            ValueRef::Bool(&mut self.speed),
            ValueRef::Bool(&mut self.resistance),
            ValueRef::Number(&mut self.slot),
            ValueRef::Bool(&mut self.custom),
            ValueRef::List(&mut self.custom_items),
            ValueRef::Bool(&mut self.replace),
            ValueRef::Number(&mut self.health),
            ValueRef::Number(&mut self.delay),
            ValueRef::Range(&mut self.swap_delay),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            BOWL_MODE => self.soup.get(),
            POTIONS => self.silent(),
            REGEN | SPEED | RESISTANCE | SLOT => self.silent() && self.potions.get(),
            CUSTOM_ITEMS => self.custom.get(),
            SWAP_DELAY => !self.silent(),
            _ => true,
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().to_owned())
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if let Some(back) = &self.swap_back {
            if cx.now >= back.at {
                cx.actions.push(Action::SelectSlot(back.slot));
                if let Some((yaw, pitch)) = back.view {
                    cx.actions.push(Action::Rotate { yaw, pitch });
                }
                self.swap_back = None;
            }
            return;
        }
        if host.observed_screen_id().is_some() || self.refill_open {
            return;
        }
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
        let h: &dyn Host = host;
        let hp = me.living.health(h).unwrap_or(20.0);
        let max = me.living.max_health(h).unwrap_or(20.0);
        if low(hp, max, self.health.get()) && self.delay_passed(cx.now) {
            if let Some(slot) = (HOTBAR..OFFHAND).find(|&s| self.healing_item(host, &inv, s)) {
                return self.use_slot(slot - HOTBAR, &inv, None, cx);
            }
        }
        if self.silent() && self.potions.get() {
            if let Some(slot) = self.potion_slot(host, &me, &inv, cx) {
                self.use_slot(slot, &inv, Some(me.rotation), cx);
            }
        }
    }

    fn tick_post(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if self.swap_back.is_some() {
            return;
        }
        if let Some(inv) = Inv::read(host) {
            self.manage(host, &inv, cx);
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if let Some(back) = self.swap_back.take() {
            cx.actions.push(Action::SelectSlot(back.slot));
        }
        if std::mem::take(&mut self.refill_open) {
            cx.actions.push(Action::CloseScreen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: &str) -> Option<Stack> {
        Some(Stack { id: id.to_owned(), count: 1, ..Stack::default() })
    }

    #[test]
    fn health_threshold() {
        assert!(low(17.0, 20.0, 17.0));
        assert!(!low(18.0, 20.0, 17.0));
        assert!(low(8.0, 10.0, 17.0));
    }

    #[test]
    fn bowls() {
        let mut slots = vec![None; 46];
        assert!(bowl_clicks(&slots, "Throw").is_none());
        slots[40] = stack("minecraft:bowl");
        assert_eq!(bowl_clicks(&slots, "Throw"), Some(vec![MenuClick::Throw { slot: 40, whole_stack: true }]));
        assert_eq!(
            bowl_clicks(&slots, "Stack"),
            Some(vec![MenuClick::Swap { slot: BOWL_SLOT, with: SwapWith::Hotbar(4) }])
        );
        slots[BOWL_SLOT] = stack("minecraft:bowl");
        // Slot 17 holds the stack; the hotbar bowls are shift-clicked onto it.
        assert_eq!(bowl_clicks(&slots, "Stack"), Some(vec![MenuClick::QuickMove { slot: 40 }]));
        slots[40] = None;
        assert_eq!(bowl_clicks(&slots, "Stack"), None);
        assert_eq!(bowl_clicks(&slots, "None"), None);
    }
}

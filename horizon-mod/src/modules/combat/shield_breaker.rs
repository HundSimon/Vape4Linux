//! ShieldBreaker (`module/combat/ShieldBreaker.java`). On an attack at a player holding up a
//! shield, holds the axe from the hotbar, attacks with it, and goes back to the slot it started
//! on a few ticks later.
//!
//! Horizon gap: on a client the host answers `isBlocking` for the local player only, so another
//! player's raised shield is seen only where the read reaches the server (single player).

use mod_api::{ClientHost, CrosshairTarget, Flow, Host, InteractionKey, InteractionKeyMappingTriggeredEvent};

use crate::core::actions::Action;
use crate::core::inventory::{Inv, HOTBAR};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "ShieldBreaker",
    category: Category::Combat,
    description: "Swaps to an axe when attacking a player with a raised shield",
    default_key: None,
    visible_by_default: true,
    // (int) 7954407336301342843L
    color: 0xFF00_B07B,
};

const ID_ITEMS: &str = "Limit to items-shieldbreaker-alloweditems";

pub struct ShieldBreaker {
    swap_delay: NumberValue,
    swap_back_delay: NumberValue,
    double_click: BoolValue,
    limit_to_items: BoolValue,
    allowed_items: ListValue,
    active: bool,
    waiting: bool,
    original: Option<u8>,
    axe: u8,
    swap_ticks: u32,
    restore_ticks: u32,
    /// Attack clicks this module queued, which its own hook lets through.
    own_clicks: u32,
}

impl Default for ShieldBreaker {
    fn default() -> Self {
        Self {
            swap_delay: NumberValue::new("Swap delay", "Swap delay", 0.0, 0.0, 10.0, 1.0),
            swap_back_delay: NumberValue::new("Swap back delay", "Swap back delay", 2.0, 1.0, 10.0, 1.0),
            double_click: BoolValue::new("Double click", "Double click", false),
            limit_to_items: BoolValue::new("Limit to items", "Limit to items", false),
            allowed_items: ListValue::new(ID_ITEMS, "Allowed Items", &["swords"]),
            active: false,
            waiting: false,
            original: None,
            axe: 0,
            swap_ticks: 0,
            restore_ticks: 0,
            own_clicks: 0,
        }
    }
}

fn is_axe(id: &str) -> bool {
    id.ends_with("_axe")
}

fn find_axe(inv: &Inv) -> Option<u8> {
    (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| is_axe(&s.id))).map(|i| i as u8)
}

/// Whether the crosshair is on a player holding up a shield.
fn at_raised_shield(host: &dyn ClientHost) -> bool {
    let h: &dyn Host = host;
    let Some(CrosshairTarget::Entity { entity, .. }) = host.crosshair_target() else { return false };
    entity.kind(h).is_some_and(|k| k.id(h) == "minecraft:player")
        && host.living(entity).and_then(|l| l.is_blocking(h)).unwrap_or(false)
}

impl ShieldBreaker {
    fn attack(&mut self, cx: &mut Cx) {
        let n = if self.double_click.get() { 2 } else { 1 };
        for _ in 0..n {
            cx.actions.push(Action::Click("key.attack"));
        }
        self.own_clicks += n;
    }

    fn reset(&mut self, cx: &mut Cx, restore: bool) {
        if restore {
            if let Some(o) = self.original {
                cx.actions.push(Action::SelectSlot(o));
            }
        }
        (self.active, self.waiting, self.original, self.swap_ticks, self.restore_ticks) = (false, false, None, 0, 0);
    }
}

impl Module for ShieldBreaker {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Number(&mut self.swap_delay),
            ValueRef::Number(&mut self.swap_back_delay),
            ValueRef::Bool(&mut self.double_click),
            ValueRef::Bool(&mut self.limit_to_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != ID_ITEMS || self.limit_to_items.get()
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.reset(cx, true);
        self.own_clicks = 0;
    }

    fn interaction(&mut self, host: &dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent, cx: &mut Cx) -> Flow {
        if event.key != InteractionKey::Attack {
            return Flow::Continue;
        }
        if self.own_clicks > 0 {
            self.own_clicks -= 1;
            return Flow::Continue;
        }
        if self.active || host.observed_screen_id().is_some() {
            return Flow::Continue;
        }
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return Flow::Continue };
        if self.limit_to_items.get() && !items::held_matches(&self.allowed_items, host, &me, false) {
            return Flow::Continue;
        }
        if !at_raised_shield(host) {
            return Flow::Continue;
        }
        let selected = inv.selected as u8;
        if inv.get(HOTBAR + inv.selected).is_some_and(|s| is_axe(&s.id)) {
            // Already on the axe: the second hit knocks back.
            if self.double_click.get() {
                cx.actions.push(Action::Click("key.attack"));
                self.own_clicks += 1;
            }
            return Flow::Continue;
        }
        let Some(axe) = find_axe(&inv) else { return Flow::Continue };
        (self.original, self.axe, self.active, self.waiting, self.swap_ticks, self.restore_ticks) =
            (Some(selected), axe, true, true, 0, 0);
        cx.actions.push(Action::SelectSlot(axe));
        if self.swap_delay.get() as u32 == 0 {
            self.attack(cx);
            self.waiting = false;
        }
        Flow::Cancel
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !self.active {
            self.own_clicks = 0;
            return;
        }
        let Some(inv) = Inv::read(host) else {
            self.reset(cx, false);
            return;
        };
        let valid = host.observed_screen_id().is_none() && inv.selected as u8 == self.axe && (!self.waiting || at_raised_shield(host));
        if !valid {
            self.reset(cx, true);
            return;
        }
        if self.waiting {
            self.swap_ticks += 1;
            if self.swap_ticks > self.swap_delay.get() as u32 {
                self.attack(cx);
                self.waiting = false;
                self.restore_ticks = 0;
            }
            return;
        }
        self.restore_ticks += 1;
        if self.restore_ticks > self.swap_back_delay.get() as u32 {
            self.reset(cx, true);
        }
    }
}

//! FastPlace (`module/world/FastPlace.java`). Shortens the delay between uses while the use key
//! is held.
//!
//! Horizon has no write for the client's `rightClickDelay`. A queued click of `key.use` starts a
//! use whatever that delay is (vanilla's `consumeClick` loop does not check it), so while the key
//! is held this clicks it once every `Delay` ticks (every tick at 0 or 1).

use mod_api::{ClientHost, Hand, Host, ItemStack};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{ModeValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "FastPlace",
    category: Category::World,
    description: "Changes the block place delay.",
    default_key: None,
    visible_by_default: true,
    // (int) 506362964711178016L
    color: 0xFF05_FF20,
};

pub struct FastPlace {
    held_item: ModeValue,
    delay: NumberValue,
    /// Ticks since the last use this module clicked.
    since: u32,
}

impl Default for FastPlace {
    fn default() -> Self {
        Self {
            held_item: ModeValue::new("Held Item", "Held Item", &["All", "Blocks", "Projectiles"], 0),
            delay: NumberValue::new("Delay", "Delay", 1.0, 0.0, 4.0, 1.0),
            since: 0,
        }
    }
}

/// Snowballs and eggs (`ItemStackScoreUtil.Z`).
pub fn is_projectile(id: &str) -> bool {
    matches!(id.rsplit_once(':').map_or(id, |(_, p)| p), "snowball" | "egg" | "blue_egg" | "brown_egg")
}

/// Whether a use should be clicked this tick, `since` ticks after the last one.
pub fn due(since: u32, delay: f64) -> bool {
    f64::from(since) + 1.0 >= delay.max(1.0)
}

impl FastPlace {
    fn item_ok(&self, host: &dyn ClientHost, stack: Option<ItemStack>) -> bool {
        let Some(stack) = stack else { return false };
        let h: &dyn Host = host;
        match self.held_item.get() {
            "Blocks" => host.item_block(stack.item()).is_some(),
            "Projectiles" => is_projectile(&stack.item().id(h)),
            _ => true,
        }
    }
}

impl Module for FastPlace {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Mode(&mut self.held_item), ValueRef::Number(&mut self.delay)]
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        self.since = self.since.saturating_add(1);
        if cx.claims.right_click_use.is_locked() || host.observed_screen_id().is_some() || !cx.mouse[1] {
            return;
        }
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        if !self.held_item.is("All")
            && !self.item_ok(host, me.living.hand_item(h, Hand::Main))
            && !self.item_ok(host, me.living.hand_item(h, Hand::Off))
        {
            return;
        }
        // Still using an item (eating, drawing a bow): a click would restart it.
        if me.living.used_item_hand(h).is_some() {
            return;
        }
        if self.delay.get() < 4.0 && due(self.since, self.delay.get()) {
            cx.actions.push(Action::Click("key.use"));
            self.since = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing() {
        assert!(due(0, 0.0));
        assert!(due(0, 1.0));
        assert!(!due(0, 2.0));
        assert!(due(1, 2.0));
        assert!(is_projectile("minecraft:snowball"));
        assert!(!is_projectile("minecraft:ender_pearl"));
    }
}

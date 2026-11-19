//! NoItemRelease (`module/combat/NoItemRelease.java`; spec `combat/NoItemRelease.md`). Cancels the
//! outgoing "release use item" packet so the server keeps the item in use.
//!
//! Horizon limit: `client_packet_send` carries only the packet id, so the release action cannot be
//! told apart from a dig action (`player_action`). The packet is cancelled only while the local
//! player is using an item, when a release is the only action it sends.

use mod_api::{ClientHost, ClientPacketSendEvent, Flow, Hand, Host};

use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{ListValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "NoItemRelease",
    // `Category.OTHER` in the Java, although the file sits in `module/combat/`.
    category: Category::Other,
    description: "",
    default_key: None,
    visible_by_default: true,
    // (int) -2073545794591715018L
    color: 0xFFDB_1136,
};

pub struct NoItemRelease {
    allowed: ListValue,
}

impl Default for NoItemRelease {
    fn default() -> Self {
        Self {
            allowed: ListValue::new("noitemrelease-alloweditems", "Allowed items", &["swords", "food", "potions"]),
        }
    }
}

/// The `food` group (`core::items` has no food group): items eaten or drunk.

impl NoItemRelease {
    /// `allowedItems.matches(held item)`: an empty list allows everything.
    fn allows(&self, host: &dyn ClientHost, me: &Me) -> bool {
        if self.allowed.items.is_empty() {
            return true;
        }
        let h: &dyn Host = host;
        let stack = me.living.hand_item(h, Hand::Main);
        let slot = host.local_player().and_then(|p| p.selected_slot(h));
        let id = stack.as_ref().map(|s| s.item().id(h));
        self.allowed.items.iter().filter(|i| i.enabled).any(|i| {
            if i.text.trim().eq_ignore_ascii_case("food") {
                id.as_deref().is_some_and(items::is_food)
            } else {
                items::entry_matches(&i.text, host, stack.as_ref(), slot)
            }
        })
    }
}

impl Module for NoItemRelease {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::List(&mut self.allowed)]
    }

    fn packet_send(&mut self, host: &dyn ClientHost, event: &mut ClientPacketSendEvent<'_>, _: &mut Cx) -> Flow {
        if event.packet.id.path() != "player_action" {
            return Flow::Continue;
        }
        let Some(me) = Me::read(host) else { return Flow::Continue };
        let h: &dyn Host = host;
        if me.living.used_item_hand(h).is_none() || !self.allows(host, &me) {
            return Flow::Continue;
        }
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn food_group() {
        assert!(items::is_food("minecraft:golden_apple"));
        assert!(items::is_food("minecraft:cooked_beef"));
        assert!(!items::is_food("minecraft:diamond_sword"));
        assert!(!items::is_food("minecraft:splash_potion"));
    }
}

//! MurderFinder (`module/world/MurderFinder.java`, module name `MurdererFinder`; spec
//! `world/MurderFinder.md`): players seen holding a murder-mystery weapon are listed on screen
//! and optionally called out.

use mod_api::{ClientHost, DrawContext, Hand, Host, ItemStack};

use crate::core::actions::Action;
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{Kind, Me};
use crate::core::value::{BoolValue, ListValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "MurdererFinder",
    category: Category::World,
    description: "Shows a list of suspected Murderers.",
    default_key: None,
    visible_by_default: true,
    color: 0xFFFF_D1AD,
};

/// Hypixel Murder Mystery weapons, stored by the profile as 1.8 item ids.
const DEFAULT_ITEMS: [&str; 12] =
    ["swords", "shovels", "axes", "pickaxes", "288", "396", "421", "398", "369", "75", "50", "352"];

/// A legacy numeric item id as its modern item name.
pub fn legacy_item(entry: &str) -> &str {
    match entry.trim() {
        "288" => "feather",
        "396" => "golden_carrot",
        "421" => "name_tag",
        "398" => "carrot_on_a_stick",
        "369" => "blaze_rod",
        "75" => "redstone_torch",
        "50" => "torch",
        "352" => "bone",
        other => other,
    }
}

pub struct MurderFinder {
    callout: BoolValue,
    delay: NumberValue,
    messages: ListValue,
    weapons: ListValue,
    /// Names of flagged players, in the order they were seen. The Java keeps entity ids; names
    /// survive a respawn and a player has one name.
    murderers: Vec<String>,
    pending: Vec<String>,
    last_callout: u64,
}

impl Default for MurderFinder {
    fn default() -> Self {
        Self {
            callout: BoolValue::new("Callout", "Callout", false),
            delay: NumberValue::new("Callout-Delay", "Delay", 3100.0, 0.0, 5000.0, 1.0),
            messages: ListValue::new(
                "Callout-murder-messages",
                "Messages",
                &["%s is the murderer!", "i saw that %s!"],
            ),
            weapons: ListValue::new("murderer-items", "Murderer Items", &DEFAULT_ITEMS),
            murderers: Vec::new(),
            pending: Vec::new(),
            last_callout: 0,
        }
    }
}

impl MurderFinder {
    fn is_weapon(&self, host: &dyn ClientHost, stack: &ItemStack) -> bool {
        self.weapons.items.is_empty()
            || self.weapons.items.iter().filter(|i| i.enabled).any(|i| items::entry_matches(legacy_item(&i.text), host, Some(stack), None))
    }

    /// `round(len * random())`, clamped to the last message: the Java's pick.
    fn pick_message(&self, unit: f64) -> Option<&str> {
        let msgs: Vec<&str> = self.messages.items.iter().filter(|i| i.enabled).map(|i| i.text.as_str()).collect();
        let last = msgs.len().checked_sub(1)?;
        let i = ((msgs.len() as f64 * unit).round() as usize).min(last);
        Some(msgs[i])
    }
}

impl Module for MurderFinder {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.callout),
            ValueRef::Number(&mut self.delay),
            ValueRef::List(&mut self.messages),
            ValueRef::List(&mut self.weapons),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        !matches!(id, "Callout-Delay" | "Callout-murder-messages") || self.callout.get()
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.murderers.clear();
        self.pending.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.murderers.clear();
        self.pending.clear();
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if Me::read(host).is_none() {
            return;
        }
        if !self.pending.is_empty() && cx.now.saturating_sub(self.last_callout) >= self.delay.get() as u64 {
            let message = self.pending.remove(0);
            self.last_callout = cx.now;
            cx.actions.push(Action::SendChat(message));
        }
        let h: &dyn Host = host;
        for t in &cx.positions.living {
            if t.kind != Kind::Player || self.murderers.iter().any(|n| *n == t.name) {
                continue;
            }
            let Some(stack) = t.living.and_then(|l| l.hand_item(h, Hand::Main)) else { continue };
            if !self.is_weapon(host, &stack) {
                continue;
            }
            self.murderers.push(t.name.clone());
            if self.callout.get() {
                if let Some(template) = self.pick_message(cx.rng.unit()) {
                    self.pending.push(template.replace("%s", &t.name));
                }
            }
        }
    }

    fn hud(&mut self, _: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        if self.murderers.is_empty() {
            return;
        }
        let x = draw.size()[0] / 2.0 - 20.0;
        draw.text("§nMurderer List", [x, 15.0], 0xFFFF_FFFF, true);
        let present = cx.positions.living.iter().filter(|t| self.murderers.contains(&t.name));
        for (i, t) in present.enumerate() {
            draw.text(&t.name, [x, 25.0 + 10.0 * i as f32], 0xFFFF_FFFF, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_ids_and_message_pick() {
        assert_eq!(legacy_item("288"), "feather");
        assert_eq!(legacy_item("swords"), "swords");
        let m = MurderFinder::default();
        assert_eq!(m.pick_message(0.0), Some("%s is the murderer!"));
        assert_eq!(m.pick_message(0.99), Some("i saw that %s!"));
        assert_eq!(m.pick_message(0.5), Some("i saw that %s!"));
    }

    #[test]
    fn ids_follow_the_parent_prefix() {
        let mut m = MurderFinder::default();
        let ids: Vec<&str> = m.values().iter().map(|v| match v {
            ValueRef::Bool(b) => b.meta.id,
            ValueRef::Number(n) => n.meta.id,
            ValueRef::List(l) => l.meta.id,
            _ => "",
        }).collect();
        assert_eq!(ids, ["Callout", "Callout-Delay", "Callout-murder-messages", "murderer-items"]);
        assert!(!m.value_visible("Callout-Delay"));
    }
}

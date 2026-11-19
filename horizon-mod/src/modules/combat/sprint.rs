//! Sprint (`module/combat/Sprint.java`; spec `combat/Sprint.md`). Holds the sprint key down every
//! tick; vanilla decides whether the player actually sprints.
//!
//! The Java's two unnamed player flags are read as "sneaking"; the abilities flag (likely flying)
//! and Scaffold's `isActivelyScaffolding` are not read.

use mod_api::{ClientHost, Host};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Sprint",
    category: Category::Combat,
    description: "Sets your sprinting to true.",
    default_key: None,
    visible_by_default: true,
    // (int) -2755412642150416500L
    color: 0xFF00_FF8C,
};

pub struct Sprint {
    cancel_invis: BoolValue,
}

impl Default for Sprint {
    fn default() -> Self {
        Self { cancel_invis: BoolValue::new("Cancel Invis", "Cancel Invis", false) }
    }
}

/// Whether the key should be pressed now.
pub fn should_press(blocked: bool, cancel_invis: bool, invisible: bool, sneaking: bool, key_down: bool) -> bool {
    !(blocked || (cancel_invis && invisible) || sneaking || key_down)
}

impl Module for Sprint {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.cancel_invis)]
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.actions.push(Action::Hold { key: "key.sprint", down: false });
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        let blocked = !host.playing() || cx.claims.movement_input.is_locked();
        let invisible = me.entity.is_invisible(h).unwrap_or_else(|| me.living.effects(h).unwrap_or_default().iter().any(|e| e.id.id(h) == "minecraft:invisibility"));
        let sneaking = me.entity.is_shift_key_down(h).unwrap_or(false);
        let key_down = host.mapping("key.sprint").ok().flatten().is_some_and(|m| m.down);
        if should_press(blocked, self.cancel_invis.get(), invisible, sneaking, key_down) {
            cx.actions.push(Action::Hold { key: "key.sprint", down: true });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn press_rules() {
        assert!(should_press(false, false, false, false, false));
        assert!(!should_press(true, false, false, false, false));
        assert!(!should_press(false, true, true, false, false));
        assert!(should_press(false, false, true, false, false));
        assert!(!should_press(false, false, false, true, false));
        assert!(!should_press(false, false, false, false, true));
    }
}

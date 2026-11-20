//! SafeWalk (`module/blatant/SafeWalk.java`). Holds the player to block edges as crouching does,
//! through `player_stays_on_ground_surface` (the knob `native::SAFE_WALK` names the local player).
//!
//! "Direction Check" lets the player walk off when only going forwards. The Java's `P()` flag in
//! that check is read as sneaking.

use mod_api::{ClientHost, Host};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ValueRef};
use crate::native;

static INFO: ModuleInfo = ModuleInfo {
    name: "SafeWalk",
    category: Category::World,
    description: "Helps you from falling off the edge.",
    default_key: None,
    visible_by_default: true,
    // (int) -5388886013077358019L
    color: 0xFF73_FA3D,
};

pub struct SafeWalk {
    direction_check: BoolValue,
}

impl Default for SafeWalk {
    fn default() -> Self {
        Self { direction_check: BoolValue::new("Direction Check", "Direction Check", true) }
    }
}

fn down(host: &dyn ClientHost, key: &str) -> bool {
    host.mapping(key).ok().flatten().is_some_and(|m| m.down)
}

/// `onPreMove`: whether to hold the edge this tick.
pub fn holds_edge(direction_check: bool, sneaking: bool, forward: f32, strafe: f32) -> bool {
    !(direction_check && !sneaking && forward > 0.0 && strafe == 0.0)
}

impl Module for SafeWalk {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.direction_check)]
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        let Some(player) = host.local_player() else {
            native::SAFE_WALK.store(0, std::sync::atomic::Ordering::Relaxed);
            return;
        };
        let entity = player.entity();
        let h: &dyn Host = host;
        let axis = |a: &str, b: &str| f32::from(i8::from(down(host, a)) - i8::from(down(host, b)));
        let forward = axis("key.forward", "key.back");
        let strafe = axis("key.left", "key.right");
        let sneaking = entity.is_shift_key_down(h).unwrap_or(false);
        let id = if holds_edge(self.direction_check.get(), sneaking, forward, strafe) { u64::from(entity.id()) + 1 } else { 0 };
        native::SAFE_WALK.store(id, std::sync::atomic::Ordering::Relaxed);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        native::SAFE_WALK.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_check() {
        assert!(!holds_edge(true, false, 1.0, 0.0));
        assert!(holds_edge(true, false, 1.0, 1.0));
        assert!(holds_edge(true, true, 1.0, 0.0));
        assert!(holds_edge(false, false, 1.0, 0.0));
        assert!(holds_edge(true, false, -1.0, 0.0));
    }
}

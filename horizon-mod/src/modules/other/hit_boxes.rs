//! HitBoxes (`module/blatant/HitBoxes.java`). Expands entity hit boxes for the crosshair pick: each
//! tick it finds the nearest entity whose widened box the look ray meets within reach and makes it
//! the client's crosshair target (`set_targeting`). The game checks reach again against the real
//! box, so `native::HITBOX_BONUS` widens the entity range by the most the widening can add.
//!
//! The Java's packet edit (pulling an interact-at hit vector back inside the real box) is for
//! `ServerboundInteractPacket`'s location, which this client builds itself from the real box.

use mod_api::{ClientHost, EntityRef, Host};

use crate::core::actions::Action;
use crate::core::ray;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Me};
use crate::core::value::{NumberValue, ValueRef};
use crate::native;

static INFO: ModuleInfo = ModuleInfo {
    name: "HitBoxes",
    category: Category::Other,
    description: "Expands entities hitboxes",
    default_key: None,
    visible_by_default: true,
    // (int) -170962805321564187L
    color: 0xFF00_FFE5,
};

/// How far a hit on a box widened by `grow` can lie from the real box: its corner, `grow * sqrt 3`.
pub fn bonus(grow: f64) -> f64 {
    grow * 3f64.sqrt()
}

pub struct HitBoxes {
    expand: NumberValue,
    current: Option<EntityRef>,
}

impl Default for HitBoxes {
    fn default() -> Self {
        Self { expand: NumberValue::new("Expand amount", "Expand amount", 0.35, 0.0, 1.0, 0.01), current: None }
    }
}

impl HitBoxes {
    fn set(&mut self, cx: &mut Cx, entity: Option<EntityRef>) {
        if self.current != entity {
            self.current = entity;
            cx.actions.push(Action::Target(entity));
        }
    }
}

impl Module for HitBoxes {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Number(&mut self.expand)]
    }

    fn suffix(&self) -> Option<String> {
        Some(format!("{:.2}", self.expand.get()))
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else {
            native::HITBOX_BONUS.set(0.0);
            self.current = None;
            return;
        };
        if native::AURA_BUSY.get() {
            // Killaura is steering the targeting override.
            native::HITBOX_BONUS.set(0.0);
            self.current = None;
            return;
        }
        let h: &dyn Host = host;
        let grow = self.expand.get();
        let base = me.living.attribute_value(h, "minecraft:entity_interaction_range").unwrap_or(3.0);
        let reach = native::entity_range("minecraft:entity_interaction_range", base) - native::HITBOX_BONUS.get();
        let found = targets::scan(host, &me, reach + grow + 2.0);
        let dir = ray::look(me.rotation.0, me.rotation.1);
        let picked = if host.playing() { ray::pick(&found, me.eye, dir, reach, grow).map(|(t, _)| t.entity) } else { None };
        native::HITBOX_BONUS.set(if picked.is_some() { bonus(grow) } else { 0.0 });
        self.set(cx, picked);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        native::HITBOX_BONUS.set(0.0);
        self.set(cx, None);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bonus_covers_the_corner() {
        assert!((super::bonus(1.0) - 3f64.sqrt()).abs() < 1e-12);
        assert_eq!(super::bonus(0.0), 0.0);
    }
}

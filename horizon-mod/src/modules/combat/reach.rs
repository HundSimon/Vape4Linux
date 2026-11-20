//! Reach (`module/combat/Reach.java`). Raises the entity interaction range the client picks and
//! attacks with (`native::REACH`, read at `Game::interaction_range`'s return).
//!
//! The 26.x path is `Packet.h()`: in Advanced mode a target held under the crosshair gets one chance
//! roll every 10 ticks and keeps the longer reach until the next attack; in Normal mode every tick
//! rolls. The server's own reach check still applies.
//!
//! Gap: Misplace (pulling other players' positions towards the player) needs writes to other
//! entities' client positions, which the API does not have; with it on, Reach does nothing, as the
//! Java's `isReachAllowed` also says. "Vertical check" is read nowhere in the Java.

use mod_api::{ClientAttackTargetEvent, ClientHost, Flow, Host};

use crate::core::ray;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Me};
use crate::core::value::{BoolValue, ModeValue, NumberValue, RangeValue, ValueRef};
use crate::native;

static INFO: ModuleInfo = ModuleInfo {
    name: "Reach",
    category: Category::Combat,
    description: "Extends attack reach",
    default_key: None,
    visible_by_default: true,
    color: 0xFF00_FF00,
};

const MODES: &[&str] = &["Advanced", "Normal"];

pub struct Reach {
    range: RangeValue,
    chance: NumberValue,
    chance_mode: ModeValue,
    misplace: BoolValue,
    disadvantage: BoolValue,
    vertical_check: BoolValue,
    only_sprinting: BoolValue,
    disable_in_water: BoolValue,
    hit_cooldown: i32,
    active: bool,
    last_target: Option<u32>,
    attacked: bool,
}

impl Default for Reach {
    fn default() -> Self {
        Self {
            range: RangeValue::new("Range", "Range", (3.0, 3.1), 3.0, 4.0, 0.01),
            chance: NumberValue::new("Chance", "Chance", 50.0, 0.0, 100.0, 1.0),
            chance_mode: ModeValue::new("Chance mode", "Chance mode", MODES, 0),
            misplace: BoolValue::new("Misplace", "Misplace", false),
            disadvantage: BoolValue::new("Misplace-Disadvantage", "Disadvantage", false),
            vertical_check: BoolValue::new("Vertical check", "Vertical check", false),
            only_sprinting: BoolValue::new("Only while sprinting", "Only while sprinting", false),
            disable_in_water: BoolValue::new("Disable in water", "Disable in water", false),
            hit_cooldown: 0,
            active: false,
            last_target: None,
            attacked: false,
        }
    }
}

/// `updateTarget` on 26.x: the advanced roll, given the entity under the crosshair this tick.
/// Returns whether to roll now; updates the cooldown and the remembered target.
pub fn advanced_step(cooldown: &mut i32, last: &mut Option<u32>, traced: Option<u32>, allowed: bool) -> bool {
    if *cooldown > 0 {
        *cooldown -= 1;
    }
    match traced {
        Some(id) if last.is_none_or(|l| l == id) => {
            *last = Some(id);
            allowed && *cooldown == 0
        }
        _ => {
            *last = None;
            false
        }
    }
}

impl Reach {
    fn allowed(&self, host: &dyn ClientHost, me: &Me) -> bool {
        let h: &dyn Host = host;
        if self.misplace.get() {
            return false;
        }
        if self.disable_in_water.get() && me.entity.is_in_water(h).unwrap_or(false) {
            return false;
        }
        !self.only_sprinting.get() || me.entity.is_sprinting(h).unwrap_or(false)
    }
}

impl Module for Reach {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Range(&mut self.range),
            ValueRef::Number(&mut self.chance),
            ValueRef::Mode(&mut self.chance_mode),
            ValueRef::Bool(&mut self.misplace),
            ValueRef::Bool(&mut self.disadvantage),
            ValueRef::Bool(&mut self.vertical_check),
            ValueRef::Bool(&mut self.only_sprinting),
            ValueRef::Bool(&mut self.disable_in_water),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Misplace-Disadvantage" || self.misplace.get()
    }

    fn detailed_suffix(&self) -> Option<String> {
        Some(format!("{:.2}-{:.2}", self.range.low, self.range.high))
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else {
            native::REACH.set(0.0);
            return;
        };
        let allowed = self.allowed(host, &me);
        let advanced = self.chance_mode.is("Advanced");
        if std::mem::take(&mut self.attacked) && advanced {
            self.active = false;
        }
        if advanced {
            let found = targets::scan(host, &me, self.range.high + 3.0);
            let dir = ray::look(me.rotation.0, me.rotation.1);
            let traced = ray::pick(&found, me.eye, dir, self.range.high, 0.0).map(|(t, _)| t.entity.id());
            if advanced_step(&mut self.hit_cooldown, &mut self.last_target, traced, allowed) {
                self.active = self.chance.get() > cx.rng.below(100) as f64;
                if self.active {
                    self.hit_cooldown = 10;
                }
            }
        }
        let extend = if advanced { self.active } else { self.chance.get() > cx.rng.below(100) as f64 };
        native::REACH.set(if allowed && extend { self.range.pick(cx.rng.unit()) } else { 0.0 });
    }

    fn attack_target(&mut self, _: &dyn ClientHost, _: &mut ClientAttackTargetEvent<'_>, _: &mut Cx) -> Flow {
        self.attacked = true;
        Flow::Continue
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        native::REACH.set(0.0);
        self.active = false;
        self.last_target = None;
    }

    fn debug(&self) -> String {
        format!("reach {:.2} active {} cooldown {}", native::REACH.get(), self.active, self.hit_cooldown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advanced_rolls_once_per_cooldown_on_one_target() {
        let (mut cd, mut last) = (0, None);
        assert!(advanced_step(&mut cd, &mut last, Some(7), true));
        cd = 10;
        for _ in 0..9 {
            assert!(!advanced_step(&mut cd, &mut last, Some(7), true));
        }
        assert!(advanced_step(&mut cd, &mut last, Some(7), true));
        // Another entity resets the target without a roll.
        assert!(!advanced_step(&mut cd, &mut last, Some(8), true));
        assert_eq!(last, None);
        assert!(!advanced_step(&mut cd, &mut last, None, true));
        assert!(!advanced_step(&mut cd, &mut last, Some(8), false));
    }
}

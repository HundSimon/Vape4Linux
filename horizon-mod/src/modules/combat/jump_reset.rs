//! JumpReset (`module/combat/JumpReset.java`; spec `combat/JumpReset.md`). Holds the jump key for one
//! tick when knockback arrives.
//!
//! Horizon limits: `client_packet` carries only the packet id, so the motion and target entity of
//! the velocity packet are unknown. A `set_entity_motion` packet arms the module; on the next tick
//! the knockback counts when the local player was just hurt (`invulnerable_time`), and the player's
//! own velocity (already the packet's motion) takes the place of the expected motion. The
//! `waitingForReset` motion comparison is therefore dropped.

use mod_api::{ClientHost, ClientPacketEvent, Host};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{Kind, Me};
use crate::core::value::{BoolValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "JumpReset",
    category: Category::Combat,
    description: "Reduces knockback taken by jumping when hit",
    default_key: None,
    visible_by_default: true,
    // (int) 4814624859532464040L
    color: 0xFF32_8FA8,
};

/// Distance within which an opponent counts as facing us.
const FACE_RANGE: f64 = 6.0;
const FACE_ANGLE: i32 = 60;

pub struct JumpReset {
    chance: NumberValue,
    accuracy: RangeValue,
    only_when_targeting: BoolValue,
    water_check: BoolValue,

    packet_seen: bool,
    should_jump: bool,
    jumping: bool,
}

impl Default for JumpReset {
    fn default() -> Self {
        Self {
            chance: NumberValue::new("Chance", "Chance", 40.0, 0.0, 100.0, 1.0),
            accuracy: RangeValue::new("Accuracy", "Accuracy", (40.0, 60.0), 0.0, 100.0, 1.0),
            only_when_targeting: BoolValue::new("Only when targeting", "Only when targeting", false),
            water_check: BoolValue::new("Water check", "Water check", false),
            packet_seen: false,
            should_jump: false,
            jumping: false,
        }
    }
}

/// `roll >= 100 - chance` with `roll` in `0..100`.
pub fn reduce_roll(roll: i64, chance: f64) -> bool {
    roll as f64 >= 100.0 - chance
}

/// The knockback is usable: some horizontal push and not downward.
pub fn suitable_velocity(v: [f64; 3]) -> bool {
    !((v[0].abs() < 1e-9 && v[2].abs() < 1e-9) || v[1] < 0.0)
}

/// Yaw (degrees, Minecraft convention) from `from` towards `to`.
pub fn bearing(from: [f64; 3], to: [f64; 3]) -> f64 {
    (-(to[0] - from[0])).atan2(to[2] - from[2]).to_degrees()
}

/// Integer yaw difference, 0..=180.
pub fn yaw_diff(a: f64, b: f64) -> i32 {
    let d = (a - b).rem_euclid(360.0);
    (if d > 180.0 { 360.0 - d } else { d }) as i32
}

/// The accuracy roll: the jump fires when `roll >= 100 - accuracy`.
pub fn accuracy_fires(roll: i64, accuracy: f64) -> bool {
    !((roll as f64) < 100.0 - accuracy)
}

impl JumpReset {
    /// `isFacedByOpponent`.
    fn faced_by_opponent(&self, host: &dyn ClientHost, me: &Me, cx: &Cx) -> bool {
        let h: &dyn Host = host;
        cx.positions.living.iter().any(|t| {
            t.kind == Kind::Player
                && t.distance < FACE_RANGE
                && !cx.social.is_friend(&t.name)
                && t.entity.rotation(h).is_some_and(|[yaw, _]| {
                    yaw_diff(f64::from(yaw), bearing(t.pos, me.pos)) < FACE_ANGLE
                })
        })
    }

    fn has_jump_boost(host: &dyn ClientHost, me: &Me) -> bool {
        let h: &dyn Host = host;
        me.living.effects(h).is_some_and(|list| list.iter().any(|e| e.id.id(h).ends_with(":jump_boost")))
    }

    /// `shouldReduce`.
    fn should_reduce(&self, host: &dyn ClientHost, me: &Me, cx: &mut Cx) -> bool {
        let h: &dyn Host = host;
        if self.jumping || Self::has_jump_boost(host, me) {
            return false;
        }
        if self.water_check.get() && me.entity.fluid_heights(h).is_some_and(|f| f.iter().any(|(id, d)| id.ends_with("water") && *d > 0.0)) {
            return false;
        }
        if self.only_when_targeting.get() && !self.faced_by_opponent(host, me, cx) {
            return false;
        }
        reduce_roll(cx.rng.below(100), self.chance.get())
    }

    fn jump_down(host: &dyn ClientHost) -> bool {
        host.mapping("key.jump").ok().flatten().is_some_and(|m| m.down)
    }
}

impl Module for JumpReset {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Number(&mut self.chance),
            ValueRef::Range(&mut self.accuracy),
            ValueRef::Bool(&mut self.only_when_targeting),
            ValueRef::Bool(&mut self.water_check),
        ]
    }

    fn suffix(&self) -> Option<String> {
        Some(format!("{}%", self.chance.get() as i64))
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.jumping {
            cx.actions.push(Action::Hold { key: "key.jump", down: false });
        }
        self.jumping = false;
        self.should_jump = false;
        self.packet_seen = false;
    }

    fn packet_receive(&mut self, _: &dyn ClientHost, event: &mut ClientPacketEvent<'_>, _: &mut Cx) {
        if event.packet.id.path() == "set_entity_motion" {
            self.packet_seen = true;
        }
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else {
            self.should_jump = false;
            self.packet_seen = false;
            return;
        };
        
        if self.packet_seen {
            self.packet_seen = false;
            let hurt = me.invulnerable_time > 10;
            if hurt && suitable_velocity(me.velocity) && self.should_reduce(host, &me, cx) && !Self::jump_down(host) {
                self.should_jump = true;
            }
        }
        if self.should_jump {
            let roll = cx.rng.below(100);
            let accuracy = self.accuracy.pick(cx.rng.unit()).round();
            if !accuracy_fires(roll, accuracy) {
                return;
            }
            cx.actions.push(Action::Hold { key: "key.jump", down: true });
            self.jumping = true;
            self.should_jump = false;
        }
    }

    fn tick_post(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.jumping {
            cx.actions.push(Action::Hold { key: "key.jump", down: false });
            self.jumping = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chance_rolls() {
        assert!(reduce_roll(60, 40.0));
        assert!(!reduce_roll(59, 40.0));
        assert!(reduce_roll(0, 100.0));
        assert!(!reduce_roll(99, 0.0));
    }

    #[test]
    fn velocity_suitability() {
        assert!(suitable_velocity([0.3, 0.36, 0.1]));
        assert!(!suitable_velocity([0.0, 0.36, 0.0]));
        assert!(!suitable_velocity([0.3, -0.1, 0.0]));
    }

    #[test]
    fn facing() {
        // Opponent at the origin looking +z (yaw 0) at a player 3 blocks ahead.
        let b = bearing([0.0; 3], [0.0, 0.0, 3.0]);
        assert_eq!(yaw_diff(0.0, b), 0);
        // Looking away.
        assert_eq!(yaw_diff(180.0, b), 180);
        // Player towards -x is yaw 90.
        assert_eq!(yaw_diff(90.0, bearing([0.0; 3], [-3.0, 0.0, 0.0])), 0);
        assert_eq!(yaw_diff(-350.0, 10.0), 0);
    }

    #[test]
    fn accuracy_is_a_per_tick_chance() {
        assert!(accuracy_fires(40, 60.0));
        assert!(!accuracy_fires(39, 60.0));
        assert!(accuracy_fires(0, 100.0));
    }
}

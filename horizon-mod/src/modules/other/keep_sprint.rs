//! KeepSprint (`module/blatant/KeepSprint.java`). After a hit on a player the client cuts its own
//! speed to 0.6 and stops sprinting (`causeExtraKnockback`); KeepSprint keeps "Retain factor" of the
//! speed instead and keeps the sprint, unless "Reset sprint" lets vanilla's sprint stop stand.
//!
//! The sprint stop is cancelled by the `keep_sprint` inject. The speed cut happens inside the
//! attack, where no hook can write, and the movement tick runs right after it, so the missing speed
//! is added at the next tick (`push_player`): `(retain - 0.6)` of the speed before the hit, times the
//! tick's drag (0.546 on the ground, 0.91 in the air). The cut is assumed when the target was a
//! player and the player sprinted, which is when vanilla makes it (knockback above 0). Scaffold's
//! "actively scaffolding" pause waits for Scaffold.

use mod_api::{ClientAttackTargetEvent, ClientHost, Flow, Host};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, NumberValue, ValueRef};
use crate::native;

static INFO: ModuleInfo = ModuleInfo {
    name: "KeepSprint",
    category: Category::Other,
    description: "Prevents you from losing sprint when attacking",
    default_key: None,
    visible_by_default: true,
    // (int) -249991328817855756L
    color: 0x00E2_42F4,
};

pub struct KeepSprint {
    retain: NumberValue,
    reset_sprint: BoolValue,
    /// The velocity and ground state before a hit that cut the speed.
    cut: Option<([f64; 3], bool)>,
}

impl Default for KeepSprint {
    fn default() -> Self {
        Self {
            retain: NumberValue::new("Retain factor", "Retain factor", 0.95, 0.6, 1.0, 0.01),
            reset_sprint: BoolValue::new("Reset sprint", "Reset sprint", false),
            cut: None,
        }
    }
}

/// The push that turns the 0.6 cut of `before` into `retain` of it, one movement tick later.
pub fn restore(before: [f64; 3], on_ground: bool, retain: f64) -> [f64; 3] {
    let drag = if on_ground { 0.546 } else { 0.91 };
    let k = (retain - 0.6) * drag;
    [before[0] * k, 0.0, before[2] * k]
}

fn forward(host: &dyn ClientHost) -> bool {
    host.mapping("key.forward").ok().flatten().is_some_and(|m| m.down)
}

impl Module for KeepSprint {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Number(&mut self.retain), ValueRef::Bool(&mut self.reset_sprint)]
    }

    fn detailed_suffix(&self) -> Option<String> {
        Some(format!("{:.2}", self.retain.get()))
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        // `onPostAttack` acts only while the forward key moves the player.
        native::KEEP_SPRINT.set(forward(host) && !self.reset_sprint.get());
        if let Some((before, ground)) = self.cut.take() {
            cx.actions.push(Action::Push(restore(before, ground, self.retain.get())));
        }
    }

    fn attack_target(&mut self, host: &dyn ClientHost, event: &mut ClientAttackTargetEvent<'_>, _: &mut Cx) -> Flow {
        let h: &dyn Host = host;
        let Some(first) = event.targets.first().copied() else { return Flow::Continue };
        let Some(me) = Me::read(host) else { return Flow::Continue };
        let player = first.kind(h).is_some_and(|k| k.id(h) == "minecraft:player");
        let sprinting = me.entity.is_sprinting(h).unwrap_or(false);
        if player && sprinting && forward(host) {
            self.cut = Some((me.velocity, me.on_ground));
        }
        Flow::Continue
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        native::KEEP_SPRINT.set(false);
        self.cut = None;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn restores_the_retained_part() {
        let p = super::restore([0.4, 0.1, -0.2], false, 0.95);
        assert!((p[0] - 0.4 * 0.35 * 0.91).abs() < 1e-12 && p[1] == 0.0 && (p[2] + 0.2 * 0.35 * 0.91).abs() < 1e-12);
        assert_eq!(super::restore([0.4, 0.0, 0.0], true, 0.6), [0.0, 0.0, 0.0]);
    }
}

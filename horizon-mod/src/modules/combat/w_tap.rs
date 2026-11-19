//! WTap (`module/combat/WTap.java`; spec `combat/WTap.md`). Releases the forward key for a moment
//! after attacking a player so the sprint resets. The intended behaviour is ported (Chance, Select
//! hits and the pending checks apply), not the recovered always-true opaque predicate.
//!
//! The release is the shared `claims.forward` override (`Forward::Release`); the physical key is
//! never touched, so "re-press if W is still down" is simply dropping the override. The movement
//! hook in `lib.rs` must apply `claims.forward` (see the report).

use mod_api::{ClientAttackTargetEvent, ClientHost, Flow, Host};

use crate::core::control::Forward;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "WTap",
    category: Category::Combat,
    description: "",
    default_key: None,
    visible_by_default: true,
    // (int) -5147998889622254014L
    color: 0xFFF5_CE42,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Idle,
    Release,
    Press,
}

/// The pending flags and timers (ms).
#[derive(Default)]
pub struct Tap {
    release_pending: bool,
    repress_pending: bool,
    release_at: u64,
    repress_at: u64,
}

impl Tap {
    pub fn busy(&self) -> bool {
        self.release_pending || self.repress_pending
    }

    pub fn begin(&mut self, now: u64) {
        self.release_pending = true;
        self.release_at = now;
    }

    /// `handleRelease`.
    pub fn poll_release(&mut self, now: u64, delay: u64) -> Step {
        if self.release_pending && now.saturating_sub(self.release_at) >= delay {
            self.release_pending = false;
            self.repress_pending = true;
            self.repress_at = now;
            return Step::Release;
        }
        Step::Idle
    }

    /// `handleRePress`.
    pub fn poll_repress(&mut self, now: u64, delay: u64) -> Step {
        if self.repress_pending && now.saturating_sub(self.repress_at) >= delay {
            self.repress_pending = false;
            return Step::Press;
        }
        Step::Idle
    }

    /// `EventPreTick`: release first, else re-press.
    pub fn tick(&mut self, now: u64, release_delay: u64, repress_delay: u64) -> Step {
        if self.release_pending {
            return self.poll_release(now, release_delay);
        }
        self.poll_repress(now, repress_delay)
    }
}

pub struct WTap {
    chance: NumberValue,
    release_delay: NumberValue,
    repress_delay: NumberValue,
    select_hits: BoolValue,
    tap: Tap,
}

impl Default for WTap {
    fn default() -> Self {
        Self {
            chance: NumberValue::new("Chance", "Chance", 90.0, 0.0, 100.0, 1.0),
            release_delay: NumberValue::new("Release delay", "Release delay", 0.0, 0.0, 500.0, 50.0),
            repress_delay: NumberValue::new("Re-press delay", "Re-press delay", 0.0, 0.0, 500.0, 50.0),
            select_hits: BoolValue::new("Select hits", "Select hits", true),
            tap: Tap::default(),
        }
    }
}

impl WTap {
    fn apply(&mut self, step: Step, cx: &mut Cx) {
        match step {
            Step::Release => {
                if cx.claims.forward.is_none() {
                    cx.claims.forward = Some((INFO.name, Forward::Release));
                }
            }
            Step::Press => {
                if cx.claims.forward.is_some_and(|(o, _)| o == INFO.name) {
                    cx.claims.forward = None;
                }
            }
            Step::Idle => {}
        }
    }
}

impl Module for WTap {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Number(&mut self.chance),
            ValueRef::Number(&mut self.release_delay),
            ValueRef::Number(&mut self.repress_delay),
            ValueRef::Bool(&mut self.select_hits),
        ]
    }

    fn suffix(&self) -> Option<String> {
        Some(format!("{}", self.release_delay.get() as i64))
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.tap = Tap::default();
    }

    fn attack_target(&mut self, host: &dyn ClientHost, event: &mut ClientAttackTargetEvent<'_>, cx: &mut Cx) -> Flow {
        let h: &dyn Host = host;
        let Some(target) = event.targets.iter().copied().find(|t| {
            t.kind(h).map(|k| k.id(h)).is_some_and(|id| id == "minecraft:player")
        }) else {
            return Flow::Continue;
        };
        if self.tap.busy() {
            return Flow::Continue;
        }
        if self.select_hits.get() && crate::core::local::invulnerable_of(target) > 14 {
            return Flow::Continue;
        }
        if self.chance.get() >= cx.rng.below(101) as f64 {
            self.tap.begin(cx.now);
            let step = self.tap.poll_release(cx.now, self.release_delay.get() as u64);
            self.apply(step, cx);
        }
        Flow::Continue
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !host.playing() {
            return;
        }
        let step = self.tap.tick(cx.now, self.release_delay.get() as u64, self.repress_delay.get() as u64);
        self.apply(step, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_delays_release_at_once_and_press_next_tick() {
        let mut t = Tap::default();
        t.begin(1000);
        assert_eq!(t.poll_release(1000, 0), Step::Release);
        assert!(t.busy());
        assert_eq!(t.tick(1050, 0, 0), Step::Press);
        assert!(!t.busy());
        assert_eq!(t.tick(1100, 0, 0), Step::Idle);
    }

    #[test]
    fn delays_hold_the_steps_back() {
        let mut t = Tap::default();
        t.begin(0);
        assert_eq!(t.poll_release(0, 100), Step::Idle);
        assert_eq!(t.tick(50, 100, 150), Step::Idle);
        assert_eq!(t.tick(100, 100, 150), Step::Release);
        assert_eq!(t.tick(200, 100, 150), Step::Idle);
        assert_eq!(t.tick(250, 100, 150), Step::Press);
    }
}

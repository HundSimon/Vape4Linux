//! HitSelect (`module/combat/HitSelect.java` with its sub-modes `wtap/WTapRightClickUseCancelMode`
//! "Pause" and `wtap/WTapSprintResetMode` "Active"; spec `combat/HitSelect.md`). Drops attack
//! clicks that would be wasted.
//!
//! Horizon limits: `client_packet` carries only the packet id, so a velocity packet cannot be
//! matched to the local player; it is accepted when the player was just hurt (`invulnerable_time`).
//! `hurtTime` is not readable, so it is taken as `invulnerable_time - 10` (both count down together
//! from 10 and 20 after a hit). The click ray is the vanilla crosshair, not an extended-reach ray.
//! The cosmetic arm swing of `applyAttackEffects` is not ported (no client-side swing call).

use mod_api::{
    ClientHost, ClientPacketEvent, CrosshairTarget, EntityRef, Flow, Host, InteractionKey,
    InteractionKeyMappingTriggeredEvent,
};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rng::Rng;
use crate::core::targets::Me;
use crate::core::value::{ModeValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "HitSelect",
    category: Category::Combat,
    description: "",
    default_key: None,
    visible_by_default: true,
    // 82881230
    color: 0x04F0_AACE,
};

/// `COOLDOWN_TICKS`.
const COOLDOWN: i32 = 8;
/// `VELOCITY_RESET_TICKS`.
const VELOCITY_TICKS: i32 = 7;
/// Hurt-invulnerability counter above which a hit is wasted.
const WASTED_ABOVE: i32 = 12;

/// `HitSelect.shouldTrigger`: `Chance >= random(0..100)`.
pub fn roll_chance(rng: &mut Rng, chance: f64) -> bool {
    chance >= rng.below(101) as f64
}

/// Pause mode state (`WTapRightClickUseCancelMode`).
#[derive(Default)]
pub struct Pause {
    cooldown: i32,
    pub cancel: bool,
}

impl Pause {
    /// One pre-tick. `target` is `(invulnerable_time)` of the living entity under the crosshair.
    pub fn step(&mut self, target: Option<i32>, on_ground: bool, trigger: impl FnOnce() -> bool) {
        if self.cooldown > 0 {
            self.cooldown -= 1;
            self.cancel = false;
            return;
        }
        let Some(invulnerable) = target else {
            self.cancel = false;
            return;
        };
        if on_ground && invulnerable > WASTED_ABOVE {
            if !trigger() {
                self.cooldown = COOLDOWN;
            }
            self.cancel = true;
            return;
        }
        self.cancel = false;
    }
}

/// Mean of up to 19 hit delays under 500 ms (`AttackPacketTimingTracker`).
#[derive(Default)]
pub struct HitDelays {
    delays: Vec<f64>,
}

impl HitDelays {
    pub fn record(&mut self, ms: f64) {
        if !(0.0..500.0).contains(&ms) {
            return;
        }
        self.delays.push(ms);
        if self.delays.len() > 19 {
            self.delays.remove(0);
        }
    }

    pub fn average(&self) -> f64 {
        if self.delays.is_empty() { 0.0 } else { self.delays.iter().sum::<f64>() / self.delays.len() as f64 }
    }

    pub fn expected_hurt_ticks(&self) -> i32 {
        (self.average() / 50.0).floor() as i32
    }
}

/// `(target.pos - player.pos < 0) == (motion < 0)` on both horizontal axes.
pub fn moving_toward(me: [f64; 3], motion: [f64; 3], target: [f64; 3]) -> bool {
    ((target[0] - me[0] < 0.0) == (motion[0] < 0.0)) && ((target[2] - me[2] < 0.0) == (motion[2] < 0.0))
}

/// Everything `WTapSprintResetMode`'s click handler reads.
pub struct ClickInput {
    pub on_ground: bool,
    pub motion: [f64; 3],
    pub pos: [f64; 3],
    /// Position and `hurtTime` of the living entity under the crosshair.
    pub target: Option<([f64; 3], i32)>,
    pub prefer_kb_reduction: bool,
    pub expected_hurt: i32,
    pub average_delay: f64,
    pub now: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Allow,
    Cancel,
}

/// Active mode state (`WTapSprintResetMode`).
#[derive(Default)]
pub struct Active {
    pub velocity_ticks: i32,
    last_reset: u64,
    pending_stamp: bool,
}

impl Active {
    /// The pre-tick part: stamp `lastResetTime` for a click let through last tick.
    pub fn pre_tick(&mut self, now: u64) {
        if self.pending_stamp {
            self.last_reset = now;
            self.pending_stamp = false;
        }
    }

    /// The click handler after the chance roll passed.
    pub fn click(&mut self, i: &ClickInput) -> Verdict {
        let mut airborne_after_velocity = false;
        if self.velocity_ticks > 0 {
            self.velocity_ticks -= 1;
            if i.on_ground {
                self.velocity_ticks = 0;
            }
            if i.prefer_kb_reduction {
                return Verdict::Allow;
            }
            if i.motion[1] > 0.0 {
                airborne_after_velocity = true;
            } else if !i.on_ground {
                return Verdict::Allow;
            }
        }
        let Some((target_pos, hurt)) = i.target else { return Verdict::Allow };
        if !moving_toward(i.pos, i.motion, target_pos) {
            return Verdict::Allow;
        }
        if !airborne_after_velocity {
            let waited = i.now.saturating_sub(self.last_reset) as f64;
            if hurt <= i.expected_hurt && waited >= i.average_delay * 2.0 {
                self.pending_stamp = true;
                return Verdict::Allow;
            }
            if hurt > i.expected_hurt && hurt <= i.expected_hurt + 1 {
                return Verdict::Allow;
            }
        }
        Verdict::Cancel
    }
}

pub struct HitSelect {
    mode: ModeValue,
    chance: NumberValue,
    preference: ModeValue,

    pause: Pause,
    active: Active,
    delays: HitDelays,
    /// An entity-motion packet came in since the last tick.
    velocity_seen: bool,
    /// `cancelUse`: the other half of a cancelled click pair is cancelled too.
    cancel_use: bool,
    /// The entity we attacked and when, waiting for its damage to show.
    pending_hit: Option<(EntityRef, u64)>,
}

impl Default for HitSelect {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["Pause", "Active"], 0),
            chance: NumberValue::new("Chance", "Chance", 90.0, 0.0, 100.0, 1.0),
            preference: ModeValue::new("Active-Preference", "Preference", &["KB reduction", "Critical hits"], 0),
            pause: Pause { cooldown: -1, cancel: false },
            active: Active::default(),
            delays: HitDelays::default(),
            velocity_seen: false,
            cancel_use: false,
            pending_hit: None,
        }
    }
}

impl HitSelect {
    fn is_pause(&self) -> bool {
        self.mode.is("Pause")
    }

    /// The living entity under the crosshair.
    fn crosshair_living(host: &dyn ClientHost) -> Option<EntityRef> {
        match host.crosshair_target() {
            Some(CrosshairTarget::Entity { entity, .. }) => host.living(entity).map(|_| entity),
            _ => None,
        }
    }

    fn track_hits(&mut self, host: &dyn ClientHost, now: u64) {
        let Some((entity, at)) = self.pending_hit else { return };
        let h: &dyn Host = host;
        if entity.invulnerable_time(h).unwrap_or(0) > 15 {
            self.delays.record(now.saturating_sub(at) as f64);
            self.pending_hit = None;
        } else if now.saturating_sub(at) >= 500 {
            self.pending_hit = None;
        }
    }
}

impl Module for HitSelect {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Mode(&mut self.mode), ValueRef::Number(&mut self.chance), ValueRef::Mode(&mut self.preference)]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Active-Preference" || self.mode.is("Active")
    }

    fn suffix(&self) -> Option<String> {
        Some(format!("{} {}%", self.mode.get(), self.chance.get() as i64))
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.hit_select_pause = false;
        self.pause = Pause { cooldown: -1, cancel: false };
        self.active = Active::default();
        self.cancel_use = false;
        self.pending_hit = None;
        self.velocity_seen = false;
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else {
            self.pause.cancel = false;
            cx.claims.hit_select_pause = false;
            return;
        };
        let h: &dyn Host = host;
        self.cancel_use = false;
        self.track_hits(host, cx.now);
        if self.velocity_seen {
            self.velocity_seen = false;
            if me.entity.invulnerable_time(h).unwrap_or(0) > 10 {
                self.active.velocity_ticks = VELOCITY_TICKS;
            }
        }
        if self.is_pause() {
            let target = Self::crosshair_living(host).map(|e| e.invulnerable_time(h).unwrap_or(0));
            let chance = self.chance.get();
            let rng = &mut *cx.rng;
            self.pause.step(target, me.on_ground, || roll_chance(rng, chance));
        } else {
            self.pause.cancel = false;
            self.active.pre_tick(cx.now);
        }
        cx.claims.hit_select_pause = self.is_pause() && self.pause.cancel;
    }

    fn interaction(
        &mut self,
        host: &dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
        cx: &mut Cx,
    ) -> Flow {
        let attack = matches!(event.key, InteractionKey::Attack);
        if self.is_pause() {
            return if attack && self.pause.cancel { Flow::Cancel } else { Flow::Continue };
        }
        if self.cancel_use && matches!(event.key, InteractionKey::Attack | InteractionKey::Use) {
            return Flow::Cancel;
        }
        if !attack {
            return Flow::Continue;
        }
        let target = Self::crosshair_living(host);
        if target.is_none() || !roll_chance(cx.rng, self.chance.get()) {
            return Flow::Continue;
        }
        let Some(me) = Me::read(host) else { return Flow::Continue };
        let h: &dyn Host = host;
        let info = target.and_then(|e| {
            let pos = e.position(h)?;
            Some((pos, (e.invulnerable_time(h).unwrap_or(0) - 10).max(0)))
        });
        let verdict = self.active.click(&ClickInput {
            on_ground: me.on_ground,
            motion: me.velocity,
            pos: me.pos,
            target: info,
            prefer_kb_reduction: self.preference.is("KB reduction"),
            expected_hurt: self.delays.expected_hurt_ticks(),
            average_delay: self.delays.average(),
            now: cx.now,
        });
        match verdict {
            Verdict::Cancel => {
                self.cancel_use = true;
                Flow::Cancel
            }
            Verdict::Allow => {
                if let Some(e) = target {
                    self.pending_hit = Some((e, cx.now));
                }
                Flow::Continue
            }
        }
    }

    fn packet_receive(&mut self, _: &dyn ClientHost, event: &mut ClientPacketEvent<'_>, _: &mut Cx) {
        if matches!(event.packet.id.path(), "set_entity_motion" | "explode") {
            self.velocity_seen = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_cancels_in_the_window_and_cools_down_after_a_failed_roll() {
        let mut p = Pause { cooldown: -1, cancel: false };
        p.step(Some(15), true, || true);
        assert!(p.cancel);
        p.step(Some(15), true, || false);
        assert!(p.cancel);
        for _ in 0..8 {
            p.step(Some(15), true, || true);
            assert!(!p.cancel);
        }
        p.step(Some(15), true, || true);
        assert!(p.cancel);
        p.step(Some(15), false, || true);
        assert!(!p.cancel, "airborne: the click goes through");
        p.step(None, true, || true);
        assert!(!p.cancel);
    }

    #[test]
    fn delays_average_and_expected_ticks() {
        let mut d = HitDelays::default();
        assert_eq!(d.expected_hurt_ticks(), 0);
        d.record(120.0);
        d.record(180.0);
        d.record(900.0);
        assert_eq!(d.average(), 150.0);
        assert_eq!(d.expected_hurt_ticks(), 3);
        for _ in 0..30 {
            d.record(50.0);
        }
        assert_eq!(d.average(), 50.0);
    }

    #[test]
    fn toward_checks_both_axes() {
        assert!(moving_toward([0.0; 3], [0.1, 0.0, 0.1], [3.0, 0.0, 3.0]));
        assert!(!moving_toward([0.0; 3], [-0.1, 0.0, 0.1], [3.0, 0.0, 3.0]));
    }

    fn input() -> ClickInput {
        ClickInput {
            on_ground: true,
            motion: [0.1, 0.0, 0.1],
            pos: [0.0; 3],
            target: Some(([3.0, 0.0, 3.0], 0)),
            prefer_kb_reduction: true,
            expected_hurt: 2,
            average_delay: 100.0,
            now: 1000,
        }
    }

    #[test]
    fn active_lets_a_ready_hit_through_and_cancels_a_wasted_one() {
        let mut a = Active::default();
        assert_eq!(a.click(&input()), Verdict::Allow);
        a.pre_tick(1000);
        let mut i = input();
        i.now = 1100;
        assert_eq!(a.click(&i), Verdict::Cancel, "too soon after the last reset");
        i.target = Some(([3.0, 0.0, 3.0], 9));
        assert_eq!(a.click(&i), Verdict::Cancel);
        i.target = Some(([3.0, 0.0, 3.0], 3));
        assert_eq!(a.click(&i), Verdict::Allow);
    }

    #[test]
    fn active_knockback_window() {
        let mut a = Active { velocity_ticks: 3, ..Default::default() };
        let mut i = input();
        i.target = Some(([3.0, 0.0, 3.0], 9));
        assert_eq!(a.click(&i), Verdict::Allow, "KB reduction lets clicks through");
        assert_eq!(a.velocity_ticks, 0, "on the ground the window closes");
        a.velocity_ticks = 3;
        i.prefer_kb_reduction = false;
        i.on_ground = false;
        i.motion[1] = -0.2;
        assert_eq!(a.click(&i), Verdict::Allow, "falling after velocity: crit window");
        i.motion[1] = 0.3;
        assert_eq!(a.click(&i), Verdict::Cancel);
    }

    #[test]
    fn chance_extremes() {
        let mut r = Rng::seeded(3);
        assert!((0..200).all(|_| roll_chance(&mut r, 100.0)));
        assert!((0..200).filter(|_| roll_chance(&mut r, 0.0)).count() < 10);
    }
}

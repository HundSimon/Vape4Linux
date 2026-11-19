//! Triggerbot (`module/combat/Triggerbot.java`; spec `combat/Triggerbot.md`). Attacks when the
//! crosshair is on a valid target and the attack is charged. It never turns the view.
//!
//! The decision runs every rendered frame (the Java runs it every tick but keeps millisecond
//! timers); per-tick quantities (the Extra delay draw, hurt detection, fall distance) are sampled
//! in `tick_pre`.

use mod_api::{ClientHost, CrosshairTarget, EntityRef, Flow, Hand, Host, MouseButtonPreEvent};

use crate::core::actions::Action;
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Kind, Me};
use crate::core::value::{BoolValue, FilterValue, ListValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Triggerbot",
    category: Category::Combat,
    description: "",
    default_key: None,
    visible_by_default: true,
    // `(int) MODULE_ID`.
    color: 0xFFFF_0B11,
};

/// Minimum gap after an attack press (`attackTimer`), ms.
const ATTACK_GAP_MS: u64 = 50;
/// After our own attack the Java releases the key on the next tick, so it attacks at most every
/// second tick.
const SKIP_MS: u64 = 100;
/// `resetSelectState` grace: ms of not looking at a valid target before the target is forgotten.
const GRACE_MS: u64 = 1000;

/// Select first hit (`updateSelectFirstHit` and friends), generic over the entity id.
#[derive(Debug)]
struct SelectState<T> {
    target: Option<T>,
    waiting: bool,
    grace: bool,
    timer: u64,
}

impl<T> Default for SelectState<T> {
    fn default() -> Self {
        Self { target: None, waiting: false, grace: false, timer: 0 }
    }
}

impl<T: Copy + PartialEq> SelectState<T> {
    fn reset(&mut self, now: u64) {
        self.target = None;
        self.waiting = false;
        self.grace = false;
        self.timer = now;
    }

    fn update(&mut self, enabled: bool, id: T, just_hurt: bool, now: u64) -> bool {
        if !enabled {
            self.reset(now);
            return true;
        }
        if self.target != Some(id) {
            self.target = Some(id);
            self.waiting = true;
        }
        self.grace = false;
        self.timer = now;
        if self.waiting && just_hurt {
            self.waiting = false;
        }
        !self.waiting
    }

    fn satisfied(&self, enabled: bool) -> bool {
        !enabled || self.target.is_none() || !self.waiting
    }

    fn update_grace(&mut self, enabled: bool, now: u64) {
        if !enabled || self.target.is_none() {
            return;
        }
        if !self.grace {
            self.grace = true;
            self.timer = now;
            return;
        }
        if now.saturating_sub(self.timer) >= GRACE_MS {
            self.reset(now);
        }
    }
}

/// `hasMouseOverDelayElapsed` / `resetMouseOverState`.
#[derive(Debug)]
struct MouseOver<T> {
    target: Option<T>,
    delay_ms: u64,
    since: u64,
}

impl<T> Default for MouseOver<T> {
    fn default() -> Self {
        Self { target: None, delay_ms: 0, since: 0 }
    }
}

impl<T: Copy + PartialEq> MouseOver<T> {
    fn reset(&mut self, now: u64) {
        self.target = None;
        self.delay_ms = 0;
        self.since = now;
    }

    fn elapsed(&mut self, id: T, now: u64, pick: impl FnOnce() -> u64) -> bool {
        if self.target != Some(id) {
            self.target = Some(id);
            self.delay_ms = pick();
            self.since = now;
        }
        now.saturating_sub(self.since) >= self.delay_ms
    }
}

/// The cooldown offset in ticks: a positive Extra delay waits, early-hit ticks go sooner.
fn cooldown_offset(extra_delay_ticks: f64, early_ticks: u32) -> f64 {
    -extra_delay_ticks + f64::from(early_ticks)
}

/// `player.hurtTime` rising from 0, seen through `invulnerableTime` (20 on a hit, counting down).
fn just_hurt(last: i32, now: i32) -> bool {
    last <= 10 && now > 10
}

pub struct Triggerbot {
    target_filter: FilterValue,
    extra_delay: RangeValue,
    mouse_over_delay: RangeValue,
    require_mouse_down: BoolValue,
    ignore_activation: BoolValue,
    air_crits: BoolValue,
    shield_check: BoolValue,
    select_first_hit: BoolValue,
    miss_chance: NumberValue,
    early_chance: NumberValue,
    limit_items: BoolValue,
    allowed_items: ListValue,

    attack_at: u64,
    skip_until: u64,
    mouse_down: bool,
    select: SelectState<EntityRef>,
    mouse_over: MouseOver<EntityRef>,
    miss_pending: bool,
    early_ticks: u32,
    last_inv: i32,
    just_hurt: bool,
    last_y: Option<f64>,
    dy: f64,
    fall: f64,
    /// This tick's `Extra delay` draw.
    tick_extra: f64,
}

impl Default for Triggerbot {
    fn default() -> Self {
        Self {
            target_filter: FilterValue::new("Target Settings Triggerbot"),
            extra_delay: RangeValue::new("Extra delay", "Extra delay", (0.0, 0.0), -20.0, 20.0, 0.1),
            mouse_over_delay: RangeValue::new("Mouse over delay", "Mouse over delay", (0.0, 0.0), 0.0, 200.0, 10.0),
            require_mouse_down: BoolValue::new("Require mouse down", "Require mouse down", false),
            ignore_activation: BoolValue::new(
                "Require mouse down-Ignore activation click",
                "Ignore activation click",
                false,
            ),
            air_crits: BoolValue::new("Air crits", "Air crits", false),
            shield_check: BoolValue::new("Shield check", "Shield check", false),
            select_first_hit: BoolValue::new("Select first hit", "Select first hit", false),
            miss_chance: NumberValue::new("Target miss chance", "Target miss chance", 0.0, 0.0, 100.0, 1.0),
            early_chance: NumberValue::new("Early hit chance", "Early hit chance", 0.0, 0.0, 100.0, 1.0),
            limit_items: BoolValue::new("Limit to items", "Limit to items", false),
            allowed_items: ListValue::new("Limit to items-trigger-alloweditems", "Allowed Items", &[]),
            attack_at: 0,
            skip_until: 0,
            mouse_down: false,
            select: SelectState::default(),
            mouse_over: MouseOver::default(),
            miss_pending: false,
            early_ticks: 0,
            last_inv: 0,
            just_hurt: false,
            last_y: None,
            dy: 0.0,
            fall: 0.0,
            tick_extra: 0.0,
        }
    }
}

impl Triggerbot {
    fn reset_state(&mut self, now: u64) {
        self.mouse_down = false;
        self.miss_pending = false;
        self.early_ticks = 0;
        self.mouse_over.reset(now);
        self.select.reset(now);
    }

    fn can_attack(&self, host: &dyn ClientHost, me: &Me, require_activation: bool) -> bool {
        if !host.playing() || !host.window_focused() {
            return false;
        }
        if require_activation && self.require_mouse_down.get() && !self.mouse_down {
            return false;
        }
        if self.limit_items.get() && !items::held_matches(&self.allowed_items, host, me, false) {
            return false;
        }
        if self.air_crits.get() && !me.on_ground && self.dy >= 0.0 {
            return false;
        }
        true
    }

    /// `canBypassCooldown`: a falling mace smash ignores the cooldown (AutoMace/HitSwap are not ported).
    fn can_bypass_cooldown(&self, host: &dyn ClientHost, me: &Me) -> bool {
        if !(self.dy < 0.0 && self.fall >= 1.5) {
            return false;
        }
        let h: &dyn Host = host;
        me.living.hand_item(h, Hand::Main).is_some_and(|s| s.item().id(h).ends_with(":mace"))
    }

    fn attack_ready(&self, host: &dyn ClientHost, me: &Me, offset: f64) -> bool {
        if self.can_bypass_cooldown(host, me) {
            return true;
        }
        let h: &dyn Host = host;
        let scale = host.local_player().and_then(|p| p.attack_strength_scale(h, offset as f32));
        scale.unwrap_or_else(|| crate::core::local::attack_scale(offset as f32)) >= 1.0
    }

    fn valid_entity(&self, host: &dyn ClientHost, me: &Me, cx: &Cx, entity: EntityRef) -> bool {
        let Some(t) = targets::scan(host, me, 12.0).into_iter().find(|t| t.entity == entity) else {
            return false;
        };
        let h: &dyn Host = host;
        if self.shield_check.get() && t.kind == Kind::Player && t.living.and_then(|l| l.is_blocking(h)) == Some(true) {
            return false;
        }
        targets::is_valid(&self.target_filter, &t, me, host, cx.social)
    }

    fn hover_entity(host: &dyn ClientHost) -> Option<EntityRef> {
        match host.crosshair_target() {
            Some(CrosshairTarget::Entity { entity, .. }) => Some(entity),
            _ => None,
        }
    }

    /// `handleInput` for a press: restart the timer and roll the early-hit and miss chances.
    fn on_press(&mut self, host: &dyn ClientHost, me: &Me, cx: &mut Cx) {
        self.attack_at = cx.now;
        let early = self.early_chance.get();
        self.early_ticks = if early > 0.0 && (cx.rng.below(100) as f64) < early { 2 + cx.rng.below(2) as u32 } else { 0 };
        let hovering = Self::hover_entity(host).is_some_and(|e| self.valid_entity(host, me, cx, e));
        let miss = self.miss_chance.get();
        self.miss_pending = hovering && miss > 0.0 && (cx.rng.below(100) as f64) < miss;
    }

    fn fire(&mut self, host: &dyn ClientHost, me: &Me, cx: &mut Cx) {
        cx.actions.push(Action::Click("key.attack"));
        self.on_press(host, me, cx);
        self.skip_until = cx.now + SKIP_MS;
    }
}

impl Module for Triggerbot {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Filter(&mut self.target_filter),
            ValueRef::Range(&mut self.extra_delay),
            ValueRef::Range(&mut self.mouse_over_delay),
            ValueRef::Bool(&mut self.require_mouse_down),
            ValueRef::Bool(&mut self.ignore_activation),
            ValueRef::Bool(&mut self.air_crits),
            ValueRef::Bool(&mut self.shield_check),
            ValueRef::Bool(&mut self.select_first_hit),
            ValueRef::Number(&mut self.miss_chance),
            ValueRef::Number(&mut self.early_chance),
            ValueRef::Bool(&mut self.limit_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            "Require mouse down-Ignore activation click" => self.require_mouse_down.get(),
            "Limit to items-trigger-alloweditems" => self.limit_items.get(),
            _ => true,
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.reset_state(cx.now);
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        
        let y = me.pos[1];
        self.dy = self.last_y.map_or(0.0, |l| y - l);
        self.last_y = Some(y);
        if me.on_ground {
            self.fall = 0.0;
        } else if self.dy < 0.0 {
            self.fall -= self.dy;
        }
        let inv = me.invulnerable_time;
        self.just_hurt = just_hurt(self.last_inv, inv);
        self.last_inv = inv;
        self.tick_extra = self.extra_delay.pick(cx.rng.unit());
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let now = cx.now;
        if self.require_mouse_down.get() && self.mouse_down && !cx.mouse[0] {
            self.mouse_down = false;
            self.select.reset(now);
        }
        let select_on = self.select_first_hit.get();
        if select_on && self.select.waiting && self.select.target.is_some() && self.just_hurt {
            self.select.waiting = false;
        }
        if now.saturating_sub(self.attack_at) < ATTACK_GAP_MS || now < self.skip_until {
            return;
        }
        if !self.can_attack(host, &me, true) {
            return;
        }
        let offset = cooldown_offset(self.tick_extra, self.early_ticks);
        match Self::hover_entity(host) {
            Some(entity) => {
                if self.valid_entity(host, &me, cx, entity) {
                    let delay = self.mouse_over_delay.pick(cx.rng.unit()) as u64;
                    if self.select.update(select_on, entity, self.just_hurt, now)
                        && self.mouse_over.elapsed(entity, now, || delay)
                        && self.attack_ready(host, &me, offset)
                    {
                        self.fire(host, &me, cx);
                    }
                } else {
                    self.mouse_over.reset(now);
                    self.select.update_grace(select_on, now);
                }
            }
            None => {
                self.mouse_over.reset(now);
                self.select.update_grace(select_on, now);
                if self.miss_pending && self.select.satisfied(select_on) && self.attack_ready(host, &me, offset) {
                    self.fire(host, &me, cx);
                    self.miss_pending = false;
                }
            }
        }
    }

    fn debug(&self) -> String {
        format!(
            "mouse_down={} attack_scale={:.2} skip_until={} attack_at={} inv={}",
            self.mouse_down,
            crate::core::local::attack_scale(0.0),
            self.skip_until,
            self.attack_at,
            self.last_inv
        )
    }

    fn mouse_button(&mut self, host: &dyn ClientHost, event: &mut MouseButtonPreEvent, cx: &mut Cx) -> Flow {
        if event.button != 0 {
            return Flow::Continue;
        }
        let Some(me) = Me::read(host) else { return Flow::Continue };
        if self.require_mouse_down.get() && event.pressed && !self.mouse_down {
            self.mouse_down = true;
            if self.ignore_activation.get() && self.can_attack(host, &me, false) {
                let offset = -f64::from(self.extra_delay.low as i32);
                if !self.attack_ready(host, &me, offset) || host.crosshair_target().is_none() {
                    return Flow::Cancel;
                }
            }
            return Flow::Continue;
        }
        if event.pressed {
            self.on_press(host, &me, cx);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_first_hit_waits_for_damage() {
        let mut s = SelectState::<u32>::default();
        assert!(s.update(false, 1, false, 0), "disabled never waits");
        assert!(!s.update(true, 1, false, 0));
        assert!(!s.satisfied(true));
        assert!(s.update(true, 1, true, 10), "being hit releases the wait");
        assert!(!s.update(true, 2, false, 20), "a new target waits again");
    }

    #[test]
    fn select_grace_forgets_after_a_second() {
        let mut s = SelectState::<u32>::default();
        s.update(true, 1, false, 0);
        s.update_grace(true, 100);
        s.update_grace(true, 1099);
        assert_eq!(s.target, Some(1));
        s.update_grace(true, 1100);
        assert_eq!(s.target, None);
        assert!(s.satisfied(true));
    }

    #[test]
    fn mouse_over_delay_counts_from_first_hover() {
        let mut m = MouseOver::<u32>::default();
        assert!(!m.elapsed(7, 100, || 50));
        assert!(!m.elapsed(7, 149, || 999));
        assert!(m.elapsed(7, 150, || 999));
        m.reset(200);
        assert!(!m.elapsed(7, 200, || 10));
        assert!(!m.elapsed(8, 205, || 10), "a new target restarts the delay");
    }

    #[test]
    fn offsets_and_hurt() {
        assert_eq!(cooldown_offset(2.0, 0), -2.0);
        assert_eq!(cooldown_offset(-1.5, 3), 4.5);
        assert!(just_hurt(0, 20));
        assert!(!just_hurt(19, 18));
        assert!(!just_hurt(20, 20));
    }
}

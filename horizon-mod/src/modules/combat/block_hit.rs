//! BlockHit (`module/combat/BlockHit.java`, modes in `module/combat/blockhit/`). Blocks with the
//! sword between hits. Sword blocking only exists on servers that speak an old protocol (1.8
//! through a version bridge); a modern server ignores it.
//!
//! - Manual: each left click blocks for 50 ms, by chance (with LeftClicker on, LeftClicker presses
//!   use with its clicks through `claims.block_hit`).
//! - Predict: blocks shortly before the player can be hurt again, from the rhythm of past hits.
//! - Auto: LeftClicker blocks on one click in three while the crosshair is on an entity.
//! - Lag: blocks and unblocks once per hit window against a player facing you.
//!
//! Horizon gaps: Lag mode also held back every outgoing packet after the release-use packet for
//! `Delay` ms; `client_packet_send` gives only the packet id and cannot re-send a held packet, so
//! that buffering is left out. Vape's hit timing (`AttackPacketTimingTracker`) is replaced by the
//! player's ping.

use mod_api::{ClientHost, Flow, Hand, Host, MouseButtonPreEvent};

use crate::core::actions::Action;
use crate::core::inventory::yaw_angle;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Kind, Me};
use crate::core::value::{BoolValue, ModeValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "BlockHit",
    category: Category::Combat,
    description: "Automatically blockhit",
    default_key: None,
    visible_by_default: true,
    // (int) -1033271949203766542L
    color: 0xFF55_82F2,
};

const ID_CHANCE: &str = "Mode-Manual-Chance";
const ID_MAX_HURT: &str = "Mode-Predict-Maximum hurt time";
const ID_PING: &str = "Mode-Predict-Include ping";
const ID_HOLD: &str = "Mode-Predict-Hold after";
const ID_LAG_DELAY: &str = "Mode-Lag-Delay";
const ID_IGNORE: &str = "Mode-Ignore manual block";
const ID_ANGLE: &str = "Mode-Angle";
const ID_DISTANCE: &str = "Mode-Distance";

/// Ticks of `invulnerableTime` during which a hit does no damage (20 down to 10).
const HURT_RESISTANT: i32 = 10;
const TICK_MS: u64 = 50;

pub struct BlockHitMod {
    mode: ModeValue,
    chance: RangeValue,
    max_hurt: NumberValue,
    include_ping: BoolValue,
    hold_after: NumberValue,
    lag_delay: RangeValue,
    require_mouse: BoolValue,
    ignore_manual: BoolValue,
    angle: NumberValue,
    distance: NumberValue,
    /// `key.use` is held by this module.
    blocking: bool,
    release_at: u64,
    streak: u32,
    cycle_done: bool,
    predict: Predictor,
    last_invulnerable: i32,
    ping_ms: u64,
    /// Blocks started, for `.debug`.
    blocks: u32,
}

impl Default for BlockHitMod {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["Manual", "Predict", "Auto", "Lag"], 0),
            chance: RangeValue::new(ID_CHANCE, "Chance", (70.0, 90.0), 0.0, 100.0, 1.0),
            max_hurt: NumberValue::new(ID_MAX_HURT, "Maximum hurt time", 50.0, 0.0, 500.0, 10.0),
            include_ping: BoolValue::new(ID_PING, "Include ping", true),
            hold_after: NumberValue::new(ID_HOLD, "Hold after", 2.0, 0.0, 10.0, 1.0),
            lag_delay: RangeValue::new(ID_LAG_DELAY, "Delay", (50.0, 100.0), 0.0, 500.0, 1.0),
            require_mouse: BoolValue::new("Require mouse down", "Require mouse down", true),
            ignore_manual: BoolValue::new(ID_IGNORE, "Ignore manual block", true),
            angle: NumberValue::new(ID_ANGLE, "Angle", 90.0, 0.0, 360.0, 1.0),
            distance: NumberValue::new(ID_DISTANCE, "Distance", 5.0, 0.0, 6.0, 0.1),
            blocking: false,
            release_at: 0,
            streak: 1,
            cycle_done: false,
            predict: Predictor::default(),
            last_invulnerable: 0,
            ping_ms: 0,
            blocks: 0,
        }
    }
}

/// Damage intervals of the last hits, for Predict.
#[derive(Default)]
pub struct Predictor {
    intervals: [u64; 8],
    count: usize,
    next: usize,
    pub last_damage: u64,
    pub observed: bool,
    hold_started: bool,
    hold_until: u64,
}

impl Predictor {
    const SAMPLES: usize = 3;

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The player was hurt at `now`: an interval of 250 to 1500 ms is kept, anything else
    /// starts the pattern again.
    pub fn record(&mut self, now: u64) {
        self.observed = true;
        self.hold_started = false;
        self.hold_until = 0;
        if self.last_damage > 0 {
            let interval = now.saturating_sub(self.last_damage);
            if (250..=1500).contains(&interval) {
                self.intervals[self.next] = interval;
                self.next = (self.next + 1) % self.intervals.len();
                self.count = (self.count + 1).min(self.intervals.len());
            } else {
                (self.count, self.next) = (0, 0);
            }
        }
        self.last_damage = now;
    }

    /// The mean of the last three intervals.
    pub fn average(&self) -> u64 {
        let n = self.count.min(Self::SAMPLES);
        if n == 0 {
            return 0;
        }
        let len = self.intervals.len();
        (0..n).map(|o| self.intervals[(self.next + len - 1 - o) % len]).sum::<u64>() / n as u64
    }

    pub fn stable(&self) -> bool {
        self.count >= Self::SAMPLES && self.last_damage > 0
    }

    /// Whether to block now. `early` is the window before a hit can land, in ms.
    pub fn decide(&mut self, now: u64, invulnerable: i32, early: u64, hold_ticks: u64, blocking: bool) -> bool {
        let early_ticks = early.div_ceil(TICK_MS) as i32;
        if self.observed && self.stable() {
            let expected = self.last_damage + self.average();
            let inside = now + early >= expected && now <= expected + hold_ticks * TICK_MS;
            return inside && invulnerable <= HURT_RESISTANT + early_ticks;
        }
        if invulnerable > HURT_RESISTANT {
            self.hold_started = false;
            self.hold_until = 0;
            return invulnerable <= HURT_RESISTANT + early_ticks;
        }
        if !blocking || hold_ticks == 0 {
            return false;
        }
        if !self.hold_started {
            self.hold_started = true;
            self.hold_until = now + hold_ticks * TICK_MS;
        }
        now < self.hold_until
    }
}

/// Auto mode's rhythm: block on the first of every three clicks at an entity. Returns the
/// decision and the next streak.
pub fn auto_block(streak: u32, on_entity: bool) -> (bool, u32) {
    let block = streak == 1 && on_entity;
    let streak = if !block && streak >= 3 { 0 } else { streak };
    (block, if on_entity { streak + 1 } else { 1 })
}

impl BlockHitMod {
    fn holding_sword(&self, host: &dyn ClientHost, me: &Me) -> bool {
        let h: &dyn Host = host;
        host.observed_screen_id().is_none()
            && me.living.hand_item(h, Hand::Main).is_some_and(|s| s.item().id(h).ends_with("_sword"))
    }

    fn mouse_ok(&self, cx: &Cx) -> bool {
        !self.require_mouse.get() || cx.mouse[1]
    }

    /// `findTarget`: a valid player within `distance` and half of `angle` of the view, who is
    /// also facing the local player within that angle.
    fn has_target(&self, host: &dyn ClientHost, me: &Me, cx: &Cx, angle: f64, distance: f64) -> bool {
        let h: &dyn Host = host;
        targets::scan(host, me, distance + 1.0).iter().any(|t| {
            t.kind == Kind::Player
                && t.distance < distance
                && targets::is_valid_default(t, host, cx.social, false)
                && yaw_angle(me.pos, me.rotation.0, t.pos) < angle / 2.0
                && t.entity.rotation(h).is_some_and(|[yaw, _]| yaw_angle(t.pos, yaw, me.pos) < angle / 2.0)
        })
    }

    fn set_blocking(&mut self, on: bool, cx: &mut Cx) {
        if self.blocking != on {
            self.blocking = on;
            self.release_at = 0;
            self.blocks += u32::from(on);
            cx.actions.push(Action::Hold { key: "key.use", down: on });
        }
    }

    fn expected_hurt_ticks(&self) -> i32 {
        (self.ping_ms / TICK_MS) as i32
    }

    fn manual_tick(&mut self, me: &Me, cx: &mut Cx) {
        if cx.claims.left_clicker_on {
            return;
        }
        let released = self.release_at > 0 && cx.now >= self.release_at;
        if me.hurt_time > self.expected_hurt_ticks() + 1 || released {
            self.set_blocking(false, cx);
        }
    }

    fn manual_roll(&self, cx: &mut Cx) -> bool {
        self.chance.pick(cx.rng.unit()) >= cx.rng.unit() * 100.0
    }

    fn predict_tick(&mut self, host: &dyn ClientHost, me: &Me, cx: &mut Cx) {
        if !self.holding_sword(host, me) || !self.mouse_ok(cx) || !self.has_target(host, me, cx, 90.0, 5.0) {
            self.predict.reset();
            self.set_blocking(false, cx);
            return;
        }
        if me.invulnerable_time == 20 && self.last_invulnerable < 20 {
            self.predict.record(cx.now);
            self.set_blocking(false, cx);
            return;
        }
        let mut early = self.max_hurt.get().round() as u64;
        if self.include_ping.get() {
            early += self.ping_ms;
        }
        let on = self.predict.decide(cx.now, me.invulnerable_time, early + TICK_MS, self.hold_after.get() as u64, self.blocking);
        self.set_blocking(on, cx);
    }

    fn lag_tick(&mut self, host: &dyn ClientHost, me: &Me, cx: &mut Cx) {
        if !host.window_focused() {
            return;
        }
        let h: &dyn Host = host;
        let using = me.living.used_item_hand(h).is_some();
        let hurt = me.hurt_time > self.expected_hurt_ticks() + 1;
        let sword = self.holding_sword(host, me);
        if self.has_target(host, me, cx, self.angle.get(), self.distance.get()) {
            if hurt {
                self.set_blocking(false, cx);
                self.cycle_done = false;
            } else if sword && self.mouse_ok(cx) {
                if !self.cycle_done {
                    let on = !self.blocking;
                    self.set_blocking(on, cx);
                    self.cycle_done = !on;
                } else if !self.blocking && !using {
                    self.cycle_done = false;
                }
            } else if self.blocking {
                self.set_blocking(false, cx);
                self.cycle_done = false;
            }
            return;
        }
        if sword && self.require_mouse.get() && self.ignore_manual.get() && cx.mouse[1] && using {
            cx.actions.push(Action::Hold { key: "key.use", down: false });
            self.blocking = false;
            self.cycle_done = false;
            return;
        }
        if hurt || self.blocking {
            self.set_blocking(false, cx);
            self.cycle_done = false;
        }
    }
}

impl Module for BlockHitMod {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.mode),
            ValueRef::Range(&mut self.chance),
            ValueRef::Number(&mut self.max_hurt),
            ValueRef::Bool(&mut self.include_ping),
            ValueRef::Number(&mut self.hold_after),
            ValueRef::Range(&mut self.lag_delay),
            ValueRef::Bool(&mut self.require_mouse),
            ValueRef::Bool(&mut self.ignore_manual),
            ValueRef::Number(&mut self.angle),
            ValueRef::Number(&mut self.distance),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            ID_CHANCE => self.mode.is("Manual"),
            ID_MAX_HURT | ID_PING | ID_HOLD => self.mode.is("Predict"),
            ID_LAG_DELAY | ID_ANGLE | ID_DISTANCE => self.mode.is("Lag"),
            ID_IGNORE => self.mode.is("Lag") && self.require_mouse.get(),
            _ => true,
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().to_string())
    }

    fn detailed_suffix(&self) -> Option<String> {
        Some(match self.mode.get() {
            "Manual" => format!("{}-{}", self.chance.low as i64, self.chance.high as i64),
            "Lag" => format!("Lag {}-{}ms", self.lag_delay.low as i64, self.lag_delay.high as i64),
            m => m.to_string(),
        })
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.blocking {
            cx.actions.push(Action::Hold { key: "key.use", down: false });
        }
        self.blocking = false;
        self.cycle_done = false;
        self.streak = 1;
        self.predict.reset();
        cx.claims.block_hit = false;
    }

    fn mouse_button(&mut self, host: &dyn ClientHost, event: &mut MouseButtonPreEvent, cx: &mut Cx) -> Flow {
        if !event.pressed {
            return Flow::Continue;
        }
        let Some(me) = Me::read(host) else { return Flow::Continue };
        match self.mode.get() {
            // A right click while attacking is the module's to make.
            "Auto" | "Predict" if event.button == 1 => {
                if self.holding_sword(host, &me) && self.require_mouse.get() && cx.mouse[0] {
                    return Flow::Cancel;
                }
            }
            "Manual" if event.button == 0 && !cx.claims.left_clicker_on => {
                let h: &dyn Host = host;
                let ok = self.holding_sword(host, &me) && self.mouse_ok(cx) && self.manual_roll(cx);
                if ok && !self.blocking && me.living.used_item_hand(h).is_none() {
                    self.set_blocking(true, cx);
                    self.release_at = cx.now + 50;
                }
            }
            _ => {}
        }
        Flow::Continue
    }

    fn debug(&self) -> String {
        format!("blocking {} blocks {} streak {} ping {}", self.blocking, self.blocks, self.streak, self.ping_ms)
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        self.ping_ms = host.local_player().and_then(|p| p.latency(h)).map_or(0, |l| l.max(0) as u64);
        let sword = self.holding_sword(host, &me);
        cx.claims.block_hit = match self.mode.get() {
            "Manual" => {
                self.manual_tick(&me, cx);
                sword && self.mouse_ok(cx) && self.manual_roll(cx)
            }
            "Predict" => {
                self.predict_tick(host, &me, cx);
                false
            }
            "Auto" => {
                let on_entity = matches!(host.crosshair_target(), Some(mod_api::CrosshairTarget::Entity { .. }));
                let (block, streak) = auto_block(self.streak, on_entity);
                self.streak = streak;
                sword && self.mouse_ok(cx) && block
            }
            _ => {
                self.lag_tick(host, &me, cx);
                false
            }
        };
        self.last_invulnerable = me.invulnerable_time;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_rhythm() {
        let mut streak = 1;
        let mut out = Vec::new();
        for _ in 0..6 {
            let (b, s) = auto_block(streak, true);
            out.push(b);
            streak = s;
        }
        assert_eq!(out, [true, false, false, true, false, false]);
        assert_eq!(auto_block(2, false), (false, 1));
    }

    #[test]
    fn predicts() {
        let mut p = Predictor::default();
        for t in [1000, 1500, 2000, 2500] {
            p.record(t);
        }
        assert!(p.stable());
        assert_eq!(p.average(), 500);
        // Next hit due at 3000; a 100 ms early window opens at 2900.
        assert!(!p.decide(2850, 10, 100, 2, false));
        assert!(p.decide(2950, 10, 100, 2, false));
        assert!(!p.decide(3150, 10, 100, 2, true));
        // A gap outside 250..1500 ms starts the pattern again.
        p.record(9000);
        assert!(!p.stable());
    }

    #[test]
    fn reactive_hold() {
        let mut p = Predictor::default();
        // Hurt 12 ticks ago with a two-tick early window: block.
        assert!(p.decide(0, 12, 100, 2, false));
        assert!(!p.decide(0, 13, 100, 2, false));
        // Once the window passes, hold for two ticks.
        assert!(p.decide(1000, 9, 100, 2, true));
        assert!(p.decide(1050, 8, 100, 2, true));
        assert!(!p.decide(1100, 7, 100, 2, true));
    }
}

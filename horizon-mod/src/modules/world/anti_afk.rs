//! Anti-AFK (`module/world/AntiAFK.java`). After the player has stood still for the start
//! delay, walks a short way in a random direction now and then and turns the view a little.
//! "Keep close" walks and turns back once it strays from where it started.
//!
//! Walking holds movement keys towards a point (`TargetPositionMovementTask`): each of forward,
//! left, back and right is pressed when it brings the player closer. Horizon has no
//! outgoing-rotation override, so "Silent aim" turns the real view.

use mod_api::{ClientHost, MovementInputEvent};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{wrap, Accel, Driver, Fixed};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Anti-AFK",
    category: Category::World,
    description: "",
    default_key: None,
    visible_by_default: true,
    // (int) -1750558580268514572L is 0x009542F4; text is drawn opaque.
    color: 0xFF95_42F4,
};

const ID_SILENT: &str = "Rotation-Silent aim";
const ID_MAX_YAW: &str = "Rotation-Max yaw change";
const ID_MAX_PITCH: &str = "Rotation-Max pitch change";

pub struct AntiAfk {
    start_delay: RangeValue,
    frequency: NumberValue,
    keep_close: BoolValue,
    rotation: BoolValue,
    silent_aim: BoolValue,
    max_yaw: NumberValue,
    max_pitch: NumberValue,
    idle_since: u64,
    next_rotation: u64,
    next_move: u64,
    rotation_at: u64,
    move_at: u64,
    move_for: u64,
    ref_pos: Option<[f64; 3]>,
    ref_rot: Option<(f32, f32)>,
    ctrl: Option<Fixed>,
    driver: Driver,
    /// Where the current walk goes.
    walk: Option<[f64; 2]>,
    /// The keys to hold this tick: forward, left, back, right.
    keys: [bool; 4],
    /// A movement key was physically down at the last input update.
    physical: bool,
}

impl Default for AntiAfk {
    fn default() -> Self {
        Self {
            start_delay: RangeValue::new("Start delay", "Start delay", (30.0, 40.0), 10.0, 200.0, 1.0),
            frequency: NumberValue::new("Frequency", "Frequency", 0.2, 0.1, 20.0, 0.1),
            keep_close: BoolValue::new("Keep close", "Keep close", false),
            rotation: BoolValue::new("Rotation", "Rotation", true),
            silent_aim: BoolValue::new(ID_SILENT, "Silent aim", false),
            max_yaw: NumberValue::new(ID_MAX_YAW, "Max yaw change", 10.0, 1.0, 180.0, 1.0),
            max_pitch: NumberValue::new(ID_MAX_PITCH, "Max pitch change", 5.0, 1.0, 90.0, 1.0),
            idle_since: 0,
            next_rotation: 0,
            next_move: 0,
            rotation_at: 0,
            move_at: 0,
            move_for: 0,
            ref_pos: None,
            ref_rot: None,
            ctrl: None,
            driver: Driver::default(),
            walk: None,
            keys: [false; 4],
            physical: false,
        }
    }
}

/// `applyMovementToward`: which of forward, left, back and right to hold to get from `pos`
/// closer to `target`, trying each in turn with a step of `step` blocks. Yaw 0 faces +z and
/// left is then +x.
pub fn keys_toward(yaw: f32, pos: [f64; 2], target: [f64; 2], step: f64) -> [bool; 4] {
    let r = f64::from(yaw).to_radians();
    let forward = [-r.sin(), r.cos()];
    let left = [r.cos(), r.sin()];
    let dirs = [forward, left, [-forward[0], -forward[1]], [-left[0], -left[1]]];
    let dist = |p: [f64; 2]| (target[0] - p[0]).hypot(target[1] - p[1]);
    let mut at = pos;
    let mut best = dist(at);
    let mut out = [false; 4];
    for (i, d) in dirs.iter().enumerate() {
        let next = [at[0] + d[0] * step, at[1] + d[1] * step];
        let n = dist(next);
        if n < best {
            (out[i], at, best) = (true, next, n);
        }
    }
    out
}

/// `updateRandomRotation`'s target: a random turn of up to the limits (left more often than
/// right), or back to `reference` once the view is that far from it.
pub fn random_turn(cur: (f32, f32), reference: Option<(f32, f32)>, max: (f64, f64), r: [f64; 4]) -> (f32, f32) {
    let away = reference.map_or(0.0, |(ry, rp)| {
        let (dy, dp) = (wrap(cur.0 - ry), wrap(cur.1 - rp));
        f64::from((dy * dy + dp * dp).sqrt())
    });
    if let Some(reference) = reference.filter(|_| away >= max.0.hypot(max.1)) {
        return reference;
    }
    let yaw = if r[2] > 0.6 { -r[0] * max.0 } else { r[0] * max.0 };
    let pitch = if r[3] > 0.5 { -r[1] * max.1 } else { r[1] * max.1 };
    ((f64::from(cur.0) + yaw) as f32 % 360.0, (f64::from(cur.1) + pitch) as f32 % 90.0)
}

impl AntiAfk {
    fn reset_timers(&mut self, cx: &mut Cx) {
        let now = cx.now;
        self.idle_since = now;
        self.next_move = (self.start_delay.pick(cx.rng.unit()) as u64) * 1000;
        self.next_rotation = (self.start_delay.pick(cx.rng.unit()) as u64) * 1000;
        (self.ref_pos, self.ref_rot) = (None, None);
        (self.move_at, self.rotation_at) = (now, now);
    }

    fn stop_rotation(&mut self, cx: &mut Cx) {
        self.ctrl = None;
        cx.claims.rotation.release(INFO.name);
    }

    fn stop_walk(&mut self, cx: &mut Cx) {
        if self.walk.take().is_some() {
            cx.claims.movement_input.unlock(INFO.name);
        }
        self.keys = [false; 4];
    }

    fn capture(&mut self, me: &Me) {
        self.ref_pos.get_or_insert(me.pos);
        self.ref_rot.get_or_insert(me.rotation);
    }

    fn keep_close_value(&self) -> bool {
        self.keep_close.get()
    }
}

impl Module for AntiAfk {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Range(&mut self.start_delay),
            ValueRef::Number(&mut self.frequency),
            ValueRef::Bool(&mut self.keep_close),
            ValueRef::Bool(&mut self.rotation),
            ValueRef::Bool(&mut self.silent_aim),
            ValueRef::Number(&mut self.max_yaw),
            ValueRef::Number(&mut self.max_pitch),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        !matches!(id, ID_SILENT | ID_MAX_YAW | ID_MAX_PITCH) || self.rotation.get()
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.stop_rotation(cx);
        self.reset_timers(cx);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.stop_rotation(cx);
        self.stop_walk(cx);
    }

    fn movement_input(&mut self, _: &dyn ClientHost, e: &mut MovementInputEvent) {
        self.physical = e.forward_key || e.backward_key || e.left_key || e.right_key;
        if self.walk.is_none() {
            return;
        }
        let [f, l, b, r] = self.keys;
        (e.forward_key, e.left_key, e.backward_key, e.right_key) = (f, l, b, r);
        e.forward = f32::from(u8::from(f)) - f32::from(u8::from(b));
        e.strafe = f32::from(u8::from(l)) - f32::from(u8::from(r));
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let now = cx.now;
        // Own keys are not the player's: only count input while not walking.
        let player_moving = self.physical && self.walk.is_none() && host.window_focused();
        if player_moving || cx.claims.rotation.is_blocked_for(INFO.name) {
            self.reset_timers(cx);
            self.stop_rotation(cx);
            self.stop_walk(cx);
            return;
        }
        let wait = (self.start_delay.pick(cx.rng.unit()) as u64) * 1000;
        if now.saturating_sub(self.idle_since) < wait {
            return;
        }
        let range = (1000.0 / self.frequency.get().max(0.1)) as i64;
        if self.ctrl.as_ref().is_some_and(|c| c.complete) {
            self.stop_rotation(cx);
        }
        let screen = host.observed_screen_id().is_some();
        if self.rotation.get() && !screen && cx.claims.rotation.acquire(INFO.name) && now.saturating_sub(self.rotation_at) >= self.next_rotation {
            self.capture(&me);
            self.next_rotation = cx.rng.below(1000 + range) as u64;
            let r = [cx.rng.unit(), cx.rng.unit(), cx.rng.unit(), cx.rng.unit()];
            let reference = self.ref_rot.filter(|_| self.keep_close_value());
            let (yaw, pitch) = random_turn(me.rotation, reference, (self.max_yaw.get(), self.max_pitch.get()), r);
            let mut ctrl = Fixed::new(yaw, pitch);
            ctrl.speed = (cx.rng.unit() * 10.0).trunc() as f32;
            ctrl.scale_axes_proportionally = true;
            ctrl.accel = Accel::AngleBased;
            self.ctrl = Some(ctrl);
            self.driver.reset();
            self.rotation_at = now;
        } else if self.ctrl.is_none() {
            cx.claims.rotation.release(INFO.name);
        }
        match self.walk {
            None => {
                if !cx.claims.movement_input.is_locked() && !screen && now.saturating_sub(self.move_at) >= self.next_move {
                    self.capture(&me);
                    self.next_move = cx.rng.below(1000 + range) as u64;
                    cx.claims.movement_input.lock(INFO.name);
                    let mut to = [me.pos[0] + cx.rng.unit() * 2.0 - 1.0, me.pos[2] + cx.rng.unit() * 2.0 - 1.0];
                    if let Some(p) = self.ref_pos.filter(|_| self.keep_close_value()) {
                        if (p[0] - me.pos[0]).hypot(p[2] - me.pos[2]) >= 0.75 {
                            to = [p[0], p[2]];
                        }
                    }
                    self.walk = Some(to);
                    self.move_at = now;
                    self.move_for = 100 + cx.rng.below(100) as u64;
                }
            }
            Some(to) => {
                let (dx, dz) = (to[0] - me.pos[0], to[1] - me.pos[2]);
                if now.saturating_sub(self.move_at) >= self.move_for || (dx.abs() <= 0.2 && dz.abs() <= 0.2) {
                    self.stop_walk(cx);
                } else {
                    self.keys = keys_toward(me.rotation.0, [me.pos[0], me.pos[2]], to, 0.1);
                }
            }
        }
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !cx.claims.rotation.is_owned_by(INFO.name) {
            return;
        }
        let (Some(me), Some(ctrl)) = (Me::read(host), self.ctrl.as_mut()) else { return };
        let sens = host.input_options().sensitivity;
        if let Some((yaw, pitch)) = self.driver.run(ctrl, me.rotation, sens, cx.now) {
            cx.actions.push(Action::Rotate { yaw, pitch });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steers() {
        // Facing +z: a point ahead is forward, one at +x is left.
        assert_eq!(keys_toward(0.0, [0.0, 0.0], [0.0, 1.0], 0.1), [true, false, false, false]);
        assert_eq!(keys_toward(0.0, [0.0, 0.0], [1.0, 0.0], 0.1), [false, true, false, false]);
        assert_eq!(keys_toward(0.0, [0.0, 0.0], [-1.0, -1.0], 0.1), [false, false, true, true]);
        // Facing +x (yaw -90): +x is forward.
        assert_eq!(keys_toward(-90.0, [0.0, 0.0], [1.0, 0.0], 0.1), [true, false, false, false]);
    }

    #[test]
    fn turns() {
        let t = random_turn((0.0, 0.0), None, (10.0, 5.0), [0.5, 0.5, 0.0, 0.0]);
        assert_eq!(t, (5.0, 2.5));
        let t = random_turn((0.0, 0.0), None, (10.0, 5.0), [0.5, 0.5, 0.9, 0.9]);
        assert_eq!(t, (-5.0, -2.5));
        // Far from the reference: back to it.
        assert_eq!(random_turn((30.0, 0.0), Some((0.0, 0.0)), (10.0, 5.0), [0.5; 4]), (0.0, 0.0));
    }
}

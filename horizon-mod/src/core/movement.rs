//! Movement keys a module presses for the player (`MovementInputHelper`, `PlayerMovementTask`).
//!
//! The Java pressed the vanilla key bindings and let the game read them. Here a module keeps a
//! [`Keys`] override, decides it in `tick_pre`, and applies it to the tick's input in its
//! `movement_input` hook, so the physical keys (`host.mapping(..).down`) stay readable.
//! [`MoveTask`] is `TargetPositionMovementTask`: walk to an x/z point without turning, choosing
//! keys with `applyMovementToward`'s greedy step; walk keys are numbered forward, right, back, left.

use mod_api::{ClientHost, MovementInputEvent};


/// Keys forced up or down; `None` leaves the player's own input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Keys {
    pub forward: Option<bool>,
    pub back: Option<bool>,
    pub left: Option<bool>,
    pub right: Option<bool>,
    pub jump: Option<bool>,
    pub sneak: Option<bool>,
    pub sprint: Option<bool>,
}

impl Keys {
    /// `restorePhysicalInput`: let every key go back to the player.
    pub fn restore(&mut self) {
        *self = Self::default();
    }

    /// `releaseMovementKeys`: the four walk keys up.
    pub fn release_walk(&mut self) {
        self.forward = Some(false);
        self.back = Some(false);
        self.left = Some(false);
        self.right = Some(false);
    }

    /// `releaseAllInput`: walk keys, sprint, sneak and jump up.
    pub fn release_all(&mut self) {
        self.release_walk();
        self.sprint = Some(false);
        self.sneak = Some(false);
        self.jump = Some(false);
    }

    /// Sets a walk key by its `WALK` index.
    pub fn set_walk(&mut self, index: usize, down: bool) {
        match index {
            0 => self.forward = Some(down),
            1 => self.right = Some(down),
            2 => self.back = Some(down),
            _ => self.left = Some(down),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Writes the override into the tick's input and recomputes the move vector from the keys.
    pub fn apply(&self, e: &mut MovementInputEvent) {
        if self.is_empty() {
            return;
        }
        let set = |slot: &mut bool, v: Option<bool>| {
            if let Some(v) = v {
                *slot = v;
            }
        };
        let walk_forced = self.forward.is_some() || self.back.is_some() || self.left.is_some() || self.right.is_some();
        set(&mut e.forward_key, self.forward);
        set(&mut e.backward_key, self.back);
        set(&mut e.left_key, self.left);
        set(&mut e.right_key, self.right);
        set(&mut e.jump, self.jump);
        set(&mut e.sneak, self.sneak);
        set(&mut e.sprint, self.sprint);
        if walk_forced {
            let axis = |a: bool, b: bool| f32::from(i8::from(a) - i8::from(b));
            e.forward = axis(e.forward_key, e.backward_key);
            e.strafe = axis(e.left_key, e.right_key);
        }
    }
}

/// Whether the player is physically holding a key mapping.
pub fn down(host: &dyn ClientHost, key: &str) -> bool {
    host.mapping(key).ok().flatten().is_some_and(|m| m.down)
}

/// `getMovementStep`: a rough blocks-per-tick for one key.
pub fn step(sneaking: bool, sprinting: bool, on_ground: bool, forward_key: bool) -> f64 {
    let mut s = 0.2;
    if sneaking && on_ground {
        s = 0.06;
    } else if sprinting && forward_key {
        s = 0.3;
    }
    if !on_ground {
        s *= 0.02;
    }
    s
}

/// What `applyMovementToward` reads of the player.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// x, z.
    pub pos: [f64; 2],
    pub vel: [f64; 2],
    pub yaw: f32,
    pub sneaking: bool,
    pub sprinting: bool,
    pub on_ground: bool,
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// `applyMovementToward`: the walk keys (in `WALK` order) that bring the player closest to `target`,
/// trying each key in turn on top of the ones already chosen.
pub fn toward(body: &Body, target: [f64; 2], excluded: &[usize]) -> [bool; 4] {
    let yaw = f64::from(body.yaw);
    let mut projected = [body.pos[0] + body.vel[0], body.pos[1] + body.vel[1]];
    let mut best = dist(target, projected);
    let mut out = [false; 4];
    for (i, chosen) in out.iter_mut().enumerate() {
        if excluded.contains(&i) {
            continue;
        }
        let heading = (yaw + 90.0 * i as f64).to_radians();
        let s = step(body.sneaking, body.sprinting, body.on_ground, i == 0);
        let delta = [s * -heading.sin(), s * heading.cos()];
        let candidate = [projected[0] + delta[0], projected[1] + delta[1]];
        let d = dist(target, candidate);
        if d < best {
            *chosen = true;
            projected = candidate;
            best = d;
        }
    }
    out
}

/// `TargetPositionMovementTask`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveTask {
    pub target: [f64; 2],
    pub tolerance: f64,
    pub wait_for_ground: bool,
    /// `restoreInputOnCompletion`: on finishing, give the keys back (else hold the walk keys up).
    pub restore_on_done: bool,
    reached: bool,
    pub completed: bool,
}

impl MoveTask {
    pub fn new(target: [f64; 2]) -> Self {
        Self { target, tolerance: 0.2, wait_for_ground: false, restore_on_done: true, reached: false, completed: false }
    }

    /// A task that is already done (`new TargetPositionMovementTask(0, 0)` set completed).
    pub fn done() -> Self {
        Self { completed: true, ..Self::new([0.0, 0.0]) }
    }

    /// `updateCompletion`, once a tick before the keys are chosen. Returns true when it just finished.
    pub fn update(&mut self, pos: [f64; 2], on_ground: bool) -> bool {
        if self.completed {
            return false;
        }
        let rx = self.target[0] - pos[0];
        let rz = self.target[1] - pos[1];
        if rx.abs() <= self.tolerance && rz.abs() <= self.tolerance {
            self.reached = true;
            self.completed = true;
        } else if self.reached && (!self.wait_for_ground || on_ground) {
            self.completed = true;
        }
        self.completed
    }

    /// The task's keys for this tick (`applyMovementInput`), or what to leave once it is done.
    pub fn drive(&self, body: &Body, keys: &mut Keys) {
        if self.completed {
            if self.restore_on_done {
                keys.forward = None;
                keys.back = None;
                keys.left = None;
                keys.right = None;
            } else {
                keys.release_walk();
            }
            return;
        }
        for (i, d) in toward(body, self.target, &[]).into_iter().enumerate() {
            keys.set_walk(i, d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(yaw: f32) -> Body {
        Body { pos: [0.0, 0.0], vel: [0.0, 0.0], yaw, sneaking: false, sprinting: false, on_ground: true }
    }

    #[test]
    fn picks_keys_toward_target() {
        // Yaw 0 faces +Z: a target ahead is the forward key, one at -X is the right key.
        assert_eq!(toward(&body(0.0), [0.0, 2.0], &[]), [true, false, false, false]);
        assert_eq!(toward(&body(0.0), [-2.0, 0.0], &[]), [false, true, false, false]);
        assert_eq!(toward(&body(0.0), [2.0, -2.0], &[]), [false, false, true, true]);
        assert_eq!(toward(&body(0.0), [0.0, 0.05], &[]), [false; 4], "already close");
    }

    #[test]
    fn task_finishes_within_tolerance() {
        let mut t = MoveTask::new([1.0, 1.0]);
        assert!(!t.update([0.0, 0.0], true));
        assert!(t.update([0.9, 1.1], true));
        let mut keys = Keys::default();
        t.drive(&body(0.0), &mut keys);
        assert!(keys.is_empty(), "restores the keys");
        let mut t = MoveTask { restore_on_done: false, ..MoveTask::done() };
        t.update([0.0, 0.0], true);
        t.drive(&body(0.0), &mut keys);
        assert_eq!(keys.back, Some(false));
    }

    #[test]
    fn apply_rebuilds_vector() {
        let mut e = MovementInputEvent {
            forward: 1.0,
            strafe: 0.0,
            jump: false,
            sneak: false,
            forward_key: true,
            backward_key: false,
            left_key: false,
            right_key: false,
            sprint: false,
        };
        let keys = Keys { forward: Some(false), back: Some(true), right: Some(true), sneak: Some(true), ..Keys::default() };
        keys.apply(&mut e);
        assert_eq!((e.forward, e.strafe, e.sneak), (-1.0, -1.0, true));
    }
}

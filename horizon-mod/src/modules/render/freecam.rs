//! Freecam (`module/render/Freecam.java`, `freecam/FreecamModernController`; spec
//! `render/Freecam.md`, category World): a detached camera. The camera pose is overridden in
//! `camera_pose`; the real player stands still (movement keys are zeroed) and keeps the rotation
//! it had, so the mouse turns only the camera. The rotation claim is held at priority 100.
//! Not ported: the fake body, `Move Fake`, view-bobbing suppression and the disable-on-death
//! check (the host has no client entity spawn, key polling or self-disable).

use mod_api::{CameraPoseEvent, ClientHost, MovementInputEvent};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, NumberValue, ValueRef};

const NAME: &str = "Freecam";

static INFO: ModuleInfo = ModuleInfo {
    name: NAME,
    category: Category::World,
    description: "Lets you fly and clip through walls freely\nwithout moving your player server-sided.",
    default_key: None,
    visible_by_default: true,
    // (int) MODULE_ID
    color: 0xFF31_935A,
};

/// Movement keys as the last `movement_input` saw them.
#[derive(Clone, Copy, Default, Debug)]
struct Keys {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    jump: bool,
    sneak: bool,
    sprint: bool,
}

pub struct Freecam {
    speed: NumberValue,
    vertical_speed: NumberValue,
    spawn_fake: BoolValue,
    move_fake: BoolValue,
    active: bool,
    pos: [f64; 3],
    prev_pos: [f64; 3],
    cam_yaw: f32,
    cam_pitch: f32,
    /// The player's real rotation, put back after every frame.
    body: (f32, f32),
    keys: Keys,
}

impl Default for Freecam {
    fn default() -> Self {
        Self {
            speed: NumberValue::new("Speed", "Speed", 3.0, 1.0, 5.0, 0.1),
            vertical_speed: NumberValue::new("Vertical Speed", "Vertical Speed", 3.0, 1.0, 5.0, 0.1),
            spawn_fake: BoolValue::new("Spawn Fake", "Spawn Fake", true),
            move_fake: BoolValue::new("Spawn Fake-Move Fake", "Move Fake", false),
            active: false,
            pos: [0.0; 3],
            prev_pos: [0.0; 3],
            cam_yaw: 0.0,
            cam_pitch: 0.0,
            body: (0.0, 0.0),
            keys: Keys::default(),
        }
    }
}

fn axis(plus: bool, minus: bool) -> f64 {
    f64::from(i32::from(plus) - i32::from(minus))
}

/// The camera's displacement for one tick (`handleMovement`): blocks per tick, `speed`
/// and `vertical_speed` being the module's values.
pub fn camera_step(yaw: f32, keys: [f64; 3], sprint: bool, speed: f64, vertical_speed: f64) -> [f64; 3] {
    let [mut forward, mut strafe, vertical] = keys;
    let mut out = [0.0; 3];
    if forward != 0.0 || strafe != 0.0 {
        let len = forward.hypot(strafe);
        forward /= len;
        strafe /= len;
        let step = speed / 5.0 * if sprint { 2.0 } else { 1.0 };
        let a = (f64::from(yaw) + 90.0).to_radians();
        out[0] = (forward * a.cos() + strafe * a.sin()) * step;
        out[2] = (forward * a.sin() - strafe * a.cos()) * step;
    }
    if vertical != 0.0 {
        out[1] = vertical * vertical_speed / 5.0 * 0.42 * if sprint { 2.0 } else { 1.0 };
    }
    out
}

impl Freecam {
    fn capture(&mut self, me: &Me) {
        self.body = me.rotation;
        self.cam_yaw = me.rotation.0;
        self.cam_pitch = me.rotation.1;
        self.pos = me.eye;
        self.prev_pos = me.eye;
        self.active = true;
    }
}

impl Module for Freecam {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Number(&mut self.speed),
            ValueRef::Number(&mut self.vertical_speed),
            ValueRef::Bool(&mut self.spawn_fake),
            ValueRef::Bool(&mut self.move_fake),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Spawn Fake-Move Fake" || self.spawn_fake.get()
    }

    fn on_enable(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(NAME, 100);
        cx.claims.rotation.acquire(NAME);
        self.keys = Keys::default();
        match Me::read(host) {
            Some(me) => self.capture(&me),
            None => self.active = false,
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.active {
            cx.actions.push(Action::Rotate { yaw: self.body.0, pitch: self.body.1 });
        }
        self.active = false;
        self.keys = Keys::default();
        cx.claims.rotation.release(NAME);
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.active = false;
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.acquire(NAME);
        let Some(me) = Me::read(host) else {
            self.active = false;
            return;
        };
        if !self.active {
            self.capture(&me);
        }
        self.prev_pos = self.pos;
        if !host.playing() {
            return;
        }
        let k = self.keys;
        let step = camera_step(
            self.cam_yaw,
            [axis(k.forward, k.back), axis(k.left, k.right), axis(k.jump, k.sneak)],
            k.sprint,
            self.speed.get(),
            self.vertical_speed.get(),
        );
        for i in 0..3 {
            self.pos[i] += step[i];
        }
    }

    /// The mouse turns the real player; the turn is moved to the camera and the player's own
    /// rotation put back, so no packet ever carries the camera's look.
    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !self.active {
            return;
        }
        let Some(me) = Me::read(host) else { return };
        let (dyaw, dpitch) = (me.rotation.0 - self.body.0, me.rotation.1 - self.body.1);
        if dyaw != 0.0 || dpitch != 0.0 {
            self.cam_yaw += dyaw;
            self.cam_pitch = (self.cam_pitch + dpitch).clamp(-90.0, 90.0);
            cx.actions.push(Action::Rotate { yaw: self.body.0, pitch: self.body.1 });
        }
    }

    fn movement_input(&mut self, _: &dyn ClientHost, event: &mut MovementInputEvent) {
        if !self.active {
            return;
        }
        self.keys = Keys {
            forward: event.forward_key,
            back: event.backward_key,
            left: event.left_key,
            right: event.right_key,
            jump: event.jump,
            sneak: event.sneak,
            sprint: event.sprint,
        };
        event.forward = 0.0;
        event.strafe = 0.0;
        event.jump = false;
        event.sneak = false;
        event.sprint = false;
    }

    fn camera_pose(&mut self, _: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        if !self.active {
            return;
        }
        let t = f64::from(event.partial);
        for i in 0..3 {
            event.position[i] = self.prev_pos[i] + (self.pos[i] - self.prev_pos[i]) * t;
        }
        event.yaw = self.cam_yaw;
        event.pitch = self.cam_pitch;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_follows_the_camera_yaw() {
        // Yaw 0 faces +Z.
        let s = camera_step(0.0, [1.0, 0.0, 0.0], false, 3.0, 3.0);
        assert!(s[0].abs() < 1e-9 && (s[2] - 0.6).abs() < 1e-9);
        let sprint = camera_step(0.0, [1.0, 0.0, 0.0], true, 3.0, 3.0);
        assert!((sprint[2] - 1.2).abs() < 1e-9);
    }

    #[test]
    fn diagonals_are_normalised_and_vertical_is_slower() {
        let d = camera_step(0.0, [1.0, 1.0, 0.0], false, 3.0, 3.0);
        assert!((d[0].hypot(d[2]) - 0.6).abs() < 1e-9);
        let up = camera_step(0.0, [0.0, 0.0, 1.0], false, 3.0, 3.0);
        assert!((up[1] - 0.252).abs() < 1e-9);
        assert_eq!(camera_step(0.0, [0.0; 3], true, 3.0, 3.0), [0.0; 3]);
    }
}

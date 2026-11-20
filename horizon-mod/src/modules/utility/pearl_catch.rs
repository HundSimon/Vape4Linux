//! PearlCatch (`module/utility/PearlCatch.java`). A one-shot: throws an ender pearl, then a
//! wind charge timed and aimed to meet it in the air. "Upward" throws the pearl about straight
//! up and the charge after it; "Current aim" keeps the charge where the player looks and searches
//! a pearl throw that crosses it.
//!
//! Horizon has no outgoing-rotation override, so "Silent aim" turns the real view as well.

use mod_api::ClientHost;

use crate::core::actions::Action;
use crate::core::inventory::{Inv, HOTBAR};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{self, Accel, Driver, Fixed};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ModeValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "PearlCatch",
    category: Category::Utility,
    description: "Throws a pearl, then throws a wind charge to catch it",
    default_key: None,
    visible_by_default: true,
    color: 0,
};

const SPEED: f64 = 1.5;
const DRAG: f64 = 0.99;
const GRAVITY: f64 = 0.03;
const MAX_MISS_SQ: f64 = 0.36;
const FLIGHT_TICKS: u32 = 30;
const MAX_AIM_TICKS: u32 = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    AimPearl,
    ThrowPearl,
    AimCharge,
    WaitCharge,
    Finished,
}

/// Where both throws go and when the charge leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    pub pearl: (f32, f32),
    pub charge: (f32, f32),
    pub charge_tick: u32,
    pub miss_sq: f64,
    /// The charge tick counts from the pearl throw, not from the charge being aimed.
    pub absolute: bool,
}

/// The player at the moment of planning.
#[derive(Clone, Copy, Debug)]
pub struct Launch {
    pub eye: [f64; 3],
    pub motion: [f64; 3],
    pub rotation: (f32, f32),
}

fn direction(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

fn wrap(a: f32) -> f32 {
    let mut a = a % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// `evaluatePlan`: flies the pearl and, `charge_tick` ticks later, the charge; returns the plan
/// when they pass within 0.6 blocks.
pub fn evaluate(l: &Launch, pearl: (f32, f32), charge: (f32, f32), charge_tick: u32, absolute: bool) -> Option<Plan> {
    let (pd, cd) = (direction(pearl.0, pearl.1), direction(charge.0, charge.1));
    let m = l.motion;
    let mut p = [l.eye[0], l.eye[1] - 0.1, l.eye[2]];
    let mut pv = [pd[0] * SPEED + m[0], pd[1] * SPEED + m[1], pd[2] * SPEED + m[2]];
    let t = f64::from(charge_tick);
    let mut c = [l.eye[0] + m[0] * t, l.eye[1] + m[1] * t, l.eye[2] + m[2] * t];
    let cv = [cd[0] * SPEED + m[0], cd[1] * SPEED + m[1], cd[2] * SPEED + m[2]];
    let mut closest = f64::MAX;
    for tick in 1..=charge_tick + FLIGHT_TICKS {
        pv = [pv[0] * DRAG, (pv[1] - GRAVITY) * DRAG, pv[2] * DRAG];
        p = [p[0] + pv[0], p[1] + pv[1], p[2] + pv[2]];
        if tick <= charge_tick {
            continue;
        }
        c = [c[0] + cv[0], c[1] + cv[1], c[2] + cv[2]];
        let d = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
        closest = closest.min(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
    }
    (closest <= MAX_MISS_SQ).then_some(Plan { pearl, charge, charge_tick, miss_sq: closest, absolute })
}

fn steps(from: f32, to: f32, step: f32) -> impl Iterator<Item = f32> {
    let n = ((to - from) / step).round() as i32;
    (0..=n).map(move |i| from + i as f32 * step)
}

/// `findUpwardPlan`: the pearl near straight up (toward the movement when moving), the charge
/// straight up after it.
pub fn upward_plan(l: &Launch, delay: u32) -> Option<Plan> {
    let r = l.rotation.0;
    let mut yaws = vec![r];
    if l.motion[0] * l.motion[0] + l.motion[2] * l.motion[2] >= 0.003 {
        let moving = (-l.motion[0]).atan2(l.motion[2]).to_degrees() as f32;
        if wrap(moving - r).abs() >= 20.0 {
            yaws.push(moving);
        }
    }
    let mut best: Option<(Plan, f64)> = None;
    for pp in steps(-90.0, -76.0, 0.5) {
        for &base in &yaws {
            for po in steps(-20.0, 20.0, 2.5) {
                let py = base + po;
                for cp in steps(-90.0, -86.0, 1.0) {
                    for co in steps(-20.0, 20.0, 5.0) {
                        let cy = r + co;
                        let Some(plan) = evaluate(l, (py, pp), (cy, cp), delay, false) else { continue };
                        let score = plan.miss_sq
                            + f64::from(wrap(cy - r).abs()) * 0.01
                            + f64::from(wrap(py - r).abs()) * 0.003
                            + f64::from((cp + 90.0).abs()) * 0.03;
                        if best.is_none_or(|(_, s)| score < s) {
                            best = Some((plan, score));
                        }
                    }
                }
            }
        }
    }
    best.map(|b| b.0)
}

/// `findCurrentAimPlan`: the charge where the player looks, a pearl throw and delay that meet it.
pub fn current_aim_plan(l: &Launch, delay: u32) -> Option<Plan> {
    let charge = l.rotation;
    let start = delay.max(3);
    let mut best: Option<(Plan, f64)> = None;
    for d in start..=start + 12 {
        for pitch in steps(-90.0, 60.0, 2.5) {
            for yo in steps(-180.0, 175.0, 5.0) {
                let py = charge.0 + yo;
                let Some(plan) = evaluate(l, (py, pitch), charge, d, true) else { continue };
                let score = plan.miss_sq + f64::from(wrap(py - charge.0).abs()) * 0.0005 + f64::from(d) * 0.0001;
                if best.is_none_or(|(_, s)| score < s) {
                    best = Some((plan, score));
                }
            }
        }
    }
    best.map(|b| b.0)
}

fn find(inv: &Inv, id: &str) -> Option<u8> {
    (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| s.id == id)).map(|i| i as u8)
}

pub struct PearlCatch {
    aim_mode: ModeValue,
    aim_speed: NumberValue,
    silent_aim: BoolValue,
    charge_delay: NumberValue,
    state: State,
    plan: Option<Plan>,
    pearl_slot: u8,
    charge_slot: u8,
    saved: Option<u8>,
    state_ticks: u32,
    since_pearl: u32,
    ctrl: Option<Fixed>,
    driver: Driver,
}

impl Default for PearlCatch {
    fn default() -> Self {
        Self {
            aim_mode: ModeValue::new("Aim mode", "Aim mode", &["Upward", "Current aim"], 0),
            aim_speed: NumberValue::new("Aim speed", "Aim speed", 10.0, 1.0, 10.0, 0.1),
            silent_aim: BoolValue::new("Silent aim", "Silent aim", true),
            charge_delay: NumberValue::new("Charge delay", "Charge delay", 0.0, 0.0, 10.0, 1.0),
            state: State::Idle,
            plan: None,
            pearl_slot: 0,
            charge_slot: 0,
            saved: None,
            state_ticks: 0,
            since_pearl: 0,
            ctrl: None,
            driver: Driver::default(),
        }
    }
}

impl PearlCatch {
    fn set_rotation(&mut self, me: &Me, (yaw, pitch): (f32, f32)) {
        let mut c = Fixed::new(rotation::continue_yaw(me.rotation.0, yaw), pitch);
        c.speed = self.aim_speed.get() as f32;
        c.tolerance = 0.35;
        c.scale_axes_proportionally = true;
        c.accel = Accel::Linear;
        c.clamp_step_to_remaining = true;
        self.ctrl = Some(c);
        self.driver.reset();
    }

    fn ready(&self, cx: &Cx) -> bool {
        cx.claims.rotation.is_owned_by(INFO.name) && self.ctrl.as_ref().is_some_and(|c| c.complete)
    }

    fn throw(&self, slot: u8, cx: &mut Cx) {
        cx.actions.push(Action::SelectSlot(slot));
        cx.actions.push(Action::Click("key.use"));
    }

    fn finish(&mut self, cx: &mut Cx) {
        cx.claims.rotation.release(INFO.name);
        if let Some(s) = self.saved.take() {
            cx.actions.push(Action::SelectSlot(s));
        }
        (self.state, self.plan, self.ctrl) = (State::Finished, None, None);
    }
}

impl Module for PearlCatch {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.aim_mode),
            ValueRef::Number(&mut self.aim_speed),
            ValueRef::Bool(&mut self.silent_aim),
            ValueRef::Number(&mut self.charge_delay),
        ]
    }

    fn on_enable(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 7);
        self.state = State::Finished;
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
        let (Some(pearl), Some(charge)) = (find(&inv, "minecraft:ender_pearl"), find(&inv, "minecraft:wind_charge")) else {
            return;
        };
        let vy = if me.on_ground { 0.0 } else { me.velocity[1] };
        let launch = Launch { eye: me.eye, motion: [me.velocity[0], vy, me.velocity[2]], rotation: me.rotation };
        let delay = self.charge_delay.get() as u32;
        let plan = if self.aim_mode.is("Current aim") { current_aim_plan(&launch, delay.max(2)) } else { upward_plan(&launch, delay) };
        let Some(plan) = plan else { return };
        (self.pearl_slot, self.charge_slot, self.saved) = (pearl, charge, Some(inv.selected as u8));
        (self.state, self.state_ticks, self.since_pearl, self.plan) = (State::AimPearl, 0, 0, Some(plan));
        self.set_rotation(&me, plan.pearl);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.state != State::Finished || self.saved.is_some() {
            self.finish(cx);
        }
    }

    fn wants_disable(&self) -> bool {
        self.state == State::Finished
    }

    fn debug(&self) -> String {
        format!("{:?} ticks {} since pearl {} plan {:?}", self.state, self.state_ticks, self.since_pearl, self.plan)
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (Some(plan), Some(me)) = (self.plan, Me::read(host)) else {
            if self.state != State::Finished {
                self.finish(cx);
            }
            return;
        };
        self.state_ticks += 1;
        if matches!(self.state, State::AimCharge | State::WaitCharge) {
            self.since_pearl += 1;
        }
        if self.state_ticks > MAX_AIM_TICKS && self.state != State::WaitCharge {
            return self.finish(cx);
        }
        match self.state {
            State::AimPearl => {
                if cx.claims.rotation.acquire(INFO.name) && self.ready(cx) {
                    self.state = State::ThrowPearl;
                }
            }
            State::ThrowPearl => {
                self.throw(self.pearl_slot, cx);
                (self.state, self.state_ticks, self.since_pearl) = (State::AimCharge, 0, 0);
                self.set_rotation(&me, plan.charge);
            }
            State::AimCharge => {
                if !cx.claims.rotation.acquire(INFO.name) {
                    return;
                }
                if self.ready(cx) {
                    (self.state, self.state_ticks) = (State::WaitCharge, 0);
                } else if plan.absolute && self.since_pearl >= plan.charge_tick {
                    self.finish(cx);
                }
            }
            State::WaitCharge => {
                let go = if plan.absolute { self.since_pearl >= plan.charge_tick } else { self.state_ticks >= plan.charge_tick };
                if go {
                    self.throw(self.charge_slot, cx);
                    // The slot goes back next tick, after the throw has used the charge.
                    cx.claims.rotation.release(INFO.name);
                    (self.state, self.plan) = (State::Idle, None);
                }
            }
            State::Idle | State::Finished => {}
        }
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !matches!(self.state, State::AimPearl | State::AimCharge | State::WaitCharge) || !cx.claims.rotation.is_owned_by(INFO.name) {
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
    fn plans() {
        let still = Launch { eye: [0.0, 65.62, 0.0], motion: [0.0, 0.0, 0.0], rotation: (0.0, 0.0) };
        let up = upward_plan(&still, 0).expect("upward plan");
        assert!(up.pearl.1 <= -76.0 && up.charge.1 <= -86.0 && up.miss_sq <= MAX_MISS_SQ, "{up:?}");
        // Straight up both ways: the charge thrown later passes the pearl as it slows.
        assert!(evaluate(&still, (0.0, -90.0), (0.0, -90.0), 5, false).is_some());
        let aim = current_aim_plan(&Launch { rotation: (0.0, -45.0), ..still }, 2);
        assert!(aim.is_some_and(|p| p.absolute && p.charge == (0.0, -45.0)), "{aim:?}");
    }
}

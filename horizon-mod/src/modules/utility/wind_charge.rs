//! WindCharge (`module/utility/WindCharge.java`). A one-shot: while standing on the ground,
//! holds the wind charge from the hotbar, looks straight down, throws it, and goes back to the
//! slot it started on.
//!
//! Horizon has no outgoing-rotation override, so "Silent aim" turns the real view as well.

use mod_api::ClientHost;

use crate::core::actions::Action;
use crate::core::inventory::{Inv, HOTBAR};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{Accel, Driver, Fixed, UNSET};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "WindCharge",
    category: Category::Utility,
    description: "Automatically uses a wind charge",
    default_key: None,
    visible_by_default: true,
    color: 0,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Select,
    Aim,
    Thrown,
    Done,
}

pub struct WindCharge {
    aim_speed: NumberValue,
    silent_aim: BoolValue,
    state: State,
    saved: Option<u8>,
    ctrl: Option<Fixed>,
    driver: Driver,
}

impl Default for WindCharge {
    fn default() -> Self {
        Self {
            aim_speed: NumberValue::new("Aim speed", "Aim speed", 7.0, 1.0, 10.0, 0.1),
            silent_aim: BoolValue::new("Silent aim", "Silent aim", true),
            state: State::Done,
            saved: None,
            ctrl: None,
            driver: Driver::default(),
        }
    }
}

fn find_slot(inv: &Inv) -> Option<u8> {
    (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| s.id == "minecraft:wind_charge")).map(|i| i as u8)
}

impl WindCharge {
    fn finish(&mut self, cx: &mut Cx) {
        cx.claims.rotation.release(INFO.name);
        self.ctrl = None;
        if let Some(s) = self.saved.take() {
            cx.actions.push(Action::SelectSlot(s));
        }
        self.state = State::Done;
    }
}

impl Module for WindCharge {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Number(&mut self.aim_speed), ValueRef::Bool(&mut self.silent_aim)]
    }

    fn on_enable(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 6);
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else {
            self.state = State::Done;
            return;
        };
        if find_slot(&inv).is_some() && me.on_ground {
            self.saved = Some(inv.selected as u8);
            self.state = State::Select;
        } else {
            self.state = State::Done;
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.state != State::Done {
            self.finish(cx);
        }
    }

    fn wants_disable(&self) -> bool {
        self.state == State::Done
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        match self.state {
            State::Select => {
                let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
                let Some(slot) = find_slot(&inv).filter(|_| me.on_ground) else { return };
                cx.actions.push(Action::SelectSlot(slot));
                if !cx.claims.rotation.acquire(INFO.name) {
                    return;
                }
                let mut ctrl = Fixed::new(UNSET, 90.0);
                ctrl.speed = self.aim_speed.get().trunc() as f32;
                ctrl.scale_axes_proportionally = false;
                ctrl.accel = Accel::Linear;
                ctrl.tolerance = 5.0;
                self.ctrl = Some(ctrl);
                self.driver.reset();
                self.state = State::Aim;
            }
            State::Aim => {
                let Some(me) = Me::read(host) else { return };
                let done = self.ctrl.as_ref().is_none_or(|c| c.complete);
                if done || me.rotation.1 > 80.0 {
                    cx.actions.push(Action::Click("key.use"));
                    self.state = State::Thrown;
                }
            }
            State::Thrown => self.finish(cx),
            State::Done => {}
        }
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if self.state != State::Aim || !cx.claims.rotation.is_owned_by(INFO.name) {
            return;
        }
        let (Some(me), Some(ctrl)) = (Me::read(host), self.ctrl.as_mut()) else { return };
        let sens = host.input_options().sensitivity;
        if let Some((yaw, pitch)) = self.driver.run(ctrl, me.rotation, sens, cx.now) {
            cx.actions.push(Action::Rotate { yaw, pitch });
        }
    }
}

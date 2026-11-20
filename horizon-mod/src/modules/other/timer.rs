//! Timer (`module/blatant/Timer.java`). Speeds up or slows down the client's tick clock through the
//! `tick_target_millis` hook, which reads `native::TIMER`. The server still ticks at its own rate.

use mod_api::ClientHost;

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{NumberValue, ValueRef};
use crate::native;

static INFO: ModuleInfo = ModuleInfo {
    name: "Timer",
    category: Category::Other,
    description: "Modifies game timer",
    default_key: None,
    visible_by_default: false,
    // (int) 853958073918623760L
    color: 0x00FF_1010,
};

pub struct Timer {
    speed: NumberValue,
}

impl Default for Timer {
    fn default() -> Self {
        Self { speed: NumberValue::new("Speed", "Speed", 1.07, 0.1, 2.0, 0.01) }
    }
}

impl Module for Timer {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Number(&mut self.speed)]
    }

    fn tick_pre(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        native::TIMER.set(self.speed.get());
    }

    fn on_enable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        native::TIMER.set(self.speed.get());
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        native::TIMER.set(1.0);
    }
}

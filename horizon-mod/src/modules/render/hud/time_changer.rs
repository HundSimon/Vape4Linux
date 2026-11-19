//! Time Changer (`TimeChangerHudModule`, spec `render/hud/TimeChanger.md`): a fixed time of day.
//!
//! Horizon has no client-side write of the level clock (`set_weather`-like writes exist for servers only),
//! so `ticks` is the value a render hook would write.

// Called by a hook the `Module` trait lacks (see the module doc); unused until it is added.
#![allow(dead_code)]

use crate::core::registry::{Category, Module, ModuleInfo};
use crate::core::value::{NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Time Changer",
    category: Category::Render,
    description: "Sets the in-game world time",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct TimeChangerHudModule {
    time: NumberValue,
}

impl Default for TimeChangerHudModule {
    fn default() -> Self {
        Self { time: NumberValue::new("Time", "Time", 12.0, 0.0, 24.0, 1.0) }
    }
}

/// Hours (0..24, 6 = sunrise = tick 0) to the day time in ticks.
pub fn ticks_for(hours: f64) -> i64 {
    let mut h = hours - 6.0;
    if h < 0.0 {
        h += 24.0;
    }
    (h * 1000.0).round() as i64
}

impl TimeChangerHudModule {
    /// The game and day time to force each render tick.
    pub fn ticks(&self) -> i64 {
        ticks_for(self.time.get())
    }
}

impl Module for TimeChangerHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Number(&mut self.time)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_to_ticks() {
        assert_eq!(ticks_for(6.0), 0);
        assert_eq!(ticks_for(12.0), 6000);
        assert_eq!(ticks_for(0.0), 18000);
        assert_eq!(ticks_for(24.0), 18000);
    }
}

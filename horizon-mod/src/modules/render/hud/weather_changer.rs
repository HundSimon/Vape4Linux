//! Weather (`WeatherChangerHudModule`, spec `render/hud/WeatherChanger.md`): clear or rainy sky, client only.
//!
//! Horizon's weather setters are server-side (`set_weather_levels` takes a `ServerHost`), so `levels` is the
//! `(rain, thunder)` a render hook would force; `None` leaves thunder untouched.

// Called by a hook the `Module` trait lacks (see the module doc); unused until it is added.
#![allow(dead_code)]

use crate::core::registry::{Category, Module, ModuleInfo};
use crate::core::value::{ModeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Weather",
    category: Category::Render,
    description: "Change the weather",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct WeatherChangerHudModule {
    mode: ModeValue,
}

impl Default for WeatherChangerHudModule {
    fn default() -> Self {
        Self { mode: ModeValue::new("Weather", "Weather", &["Clear", "Raining"], 0) }
    }
}

impl WeatherChangerHudModule {
    /// `(rain, thunder)` levels to force; thunder is `None` when the mode leaves it alone.
    pub fn levels(&self) -> (f32, Option<f32>) {
        if self.mode.is("Raining") {
            (1.0, None)
        } else {
            (0.0, Some(0.0))
        }
    }
}

impl Module for WeatherChangerHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Mode(&mut self.mode)]
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes() {
        let mut m = WeatherChangerHudModule::default();
        assert_eq!(m.levels(), (0.0, Some(0.0)));
        m.mode.set("Raining");
        assert_eq!(m.levels(), (1.0, None));
    }
}

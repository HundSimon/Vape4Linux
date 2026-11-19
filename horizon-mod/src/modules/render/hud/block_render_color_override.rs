//! Hit Color (`BlockRenderColorOverrideHudModule`, spec `render/hud/BlockRenderColorOverride.md`): the
//! colour of the hurt tint on damaged entities.
//!
//! Horizon has no hook for the hurt overlay colour (`render_living_pre` only hides parts), so the value
//! is kept and `overlay` is the plain method such a hook would call.

// Called by a hook the `Module` trait lacks (see the module doc); unused until it is added.
#![allow(dead_code)]

use crate::core::registry::{Category, Module, ModuleInfo};
use crate::core::value::{ColorValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Hit Color",
    category: Category::Hidden,
    description: "Changes the color of damaged entities",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct BlockRenderColorOverrideHudModule {
    color: ColorValue,
}

impl Default for BlockRenderColorOverrideHudModule {
    fn default() -> Self {
        // Color(255, 0, 0, 127)
        Self { color: ColorValue::new("Color", "Color", 0.0, 1.0, 1.0, 127.0 / 255.0) }
    }
}

impl BlockRenderColorOverrideHudModule {
    /// The overlay colour as `(r, g, b, a)` in 0..1.
    pub fn overlay(&self, now: u64) -> [f32; 4] {
        let c = self.color.argb(now);
        let f = |shift: u32| ((c >> shift) & 0xFF) as f32 / 255.0;
        [f(16), f(8), f(0), f(24)]
    }
}

impl Module for BlockRenderColorOverrideHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Color(&mut self.color)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_translucent_red() {
        let [r, g, b, a] = BlockRenderColorOverrideHudModule::default().overlay(0);
        assert_eq!((r, g, b), (1.0, 0.0, 0.0));
        assert!((a - 127.0 / 255.0).abs() < 0.01);
    }
}

//! Inventory Blur (`InventoryBlurHudModule`, spec `render/hud/InventoryBlur.md`): vanilla's menu blur behind
//! screens.
//!
//! Runs on the `menu_background` hook (`None` there disables the blur). The excluded screens (`qo`, `Fl`,
//! `zL`) are unresolved: any open screen gets the blur.

use mod_api::ClientHost;

use crate::core::registry::{Category, Module, ModuleInfo};

static INFO: ModuleInfo = ModuleInfo {
    name: "Inventory Blur",
    category: Category::Render,
    description: "Blurs the background while in an inventory",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

#[derive(Default)]
pub struct InventoryBlurHudModule;

/// Vanilla's default menu blurriness, used when blur is off in the options.
const DEFAULT_RADIUS: f32 = 5.0;

fn keep_blur(radius: &mut Option<f32>, default: f32) {
    radius.get_or_insert(default);
}

impl Module for InventoryBlurHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    /// Keep a blur radius: vanilla's, or the default when it had none.
    fn menu_background(&mut self, _: &dyn ClientHost, radius: &mut Option<f32>) {
        keep_blur(radius, DEFAULT_RADIUS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enables_missing_blur() {
        let mut r = None;
        keep_blur(&mut r, 8.0);
        assert_eq!(r, Some(8.0));
        keep_blur(&mut r, 2.0);
        assert_eq!(r, Some(8.0));
    }
}

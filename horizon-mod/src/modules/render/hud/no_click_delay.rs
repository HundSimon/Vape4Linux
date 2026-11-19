//! NoClickDelay (`NoClickDelayHudModule`, spec `render/hud/NoClickDelay.md`).
//!
//! Needs a write of the client's attack miss-delay counter each tick while attack is held and no screen is open;
//! Horizon has no such host call or hook, so the module is a toggle with no effect yet.

use crate::core::registry::{Category, Module, ModuleInfo};

static INFO: ModuleInfo = ModuleInfo {
    name: "NoClickDelay",
    category: Category::Render,
    description: "Removes the click delay that normally occurs after missing an attack",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

#[derive(Default)]
pub struct NoClickDelayHudModule;

impl Module for NoClickDelayHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }
}

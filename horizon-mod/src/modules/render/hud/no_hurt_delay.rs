//! NoJumpDelay (`NoHurtDelayHudModule`, spec `render/hud/NoHurtDelay.md`).
//!
//! Needs the local player's jump cooldown (`jumpTicks`) zeroed each tick. Horizon has no write for it, so the
//! module is a toggle with no effect yet.

use crate::core::registry::{Category, Module, ModuleInfo};

static INFO: ModuleInfo = ModuleInfo {
    name: "NoJumpDelay",
    category: Category::Render,
    description: "Removes the delay between jumps when hitting a block above you",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

#[derive(Default)]
pub struct NoHurtDelayHudModule;

impl Module for NoHurtDelayHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }
}

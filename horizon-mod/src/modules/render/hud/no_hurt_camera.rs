//! NoHurtCam (`NoHurtCameraHudModule`, spec `render/hud/NoHurtCamera.md`).
//!
//! Needs the hurt-tilt roll of the camera removed (`hurt_time` zeroed for the render). `camera_pose` carries no
//! roll and `camera_shake` only adds, so there is no hook for it yet: a toggle with no effect.

use crate::core::registry::{Category, Module, ModuleInfo};

static INFO: ModuleInfo = ModuleInfo {
    name: "NoHurtCam",
    category: Category::Render,
    description: "Disables the hurt camera shaking effect",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

#[derive(Default)]
pub struct NoHurtCameraHudModule;

impl Module for NoHurtCameraHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }
}

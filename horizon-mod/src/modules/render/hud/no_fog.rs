//! Clear Water (`NoFogHudModule`, spec `render/hud/NoFog.md`): clear fog while the camera is under water.

use mod_api::{ClientHost, RenderFogEvent};
use mod_api::client::fog::FogType;

use crate::core::registry::{Category, Module, ModuleInfo};

static INFO: ModuleInfo = ModuleInfo {
    name: "Clear Water",
    category: Category::Render,
    description: "Makes water clear when under water",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

/// Vape sets the fog density to 0.01, a visibility of about 100 blocks.
const CLEAR_END: f32 = 100.0;

#[derive(Default)]
pub struct NoFogHudModule;

impl Module for NoFogHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn render_fog(&mut self, _: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        if event.fog_type == FogType::Water {
            event.fog.environmental_start = 0.0;
            event.fog.environmental_end = event.fog.environmental_end.max(CLEAR_END);
        }
    }
}

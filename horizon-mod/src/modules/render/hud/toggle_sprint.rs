//! Toggle Sprint (`HudModuleVisibilityEntry`, spec `render/hud/ToggleSprint.md`): the Java class is an empty
//! shell. This one keeps sprint on while moving forward (new behaviour, as the spec allows).

use mod_api::{ClientHost, MovementInputEvent};

use crate::core::registry::{Category, Module, ModuleInfo};

static INFO: ModuleInfo = ModuleInfo {
    name: "Toggle Sprint",
    category: Category::Render,
    description: "",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

#[derive(Default)]
pub struct HudModuleVisibilityEntry;

impl Module for HudModuleVisibilityEntry {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn movement_input(&mut self, _: &dyn ClientHost, event: &mut MovementInputEvent) {
        if event.forward > 0.0 && !event.sneak {
            event.sprint = true;
        }
    }
}

//! Cooldown (`module/render/hud/HudModuleCategoryEntry.java`, spec `render/hud/Cooldown.md`): a
//! placeholder frame. The recovered frame draws nothing but the optional background.

use mod_api::{ClientHost, DrawContext};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ValueRef};

const FRAME: &str = "CooldownFrame";
const SIZE: [f32; 2] = [55.0, 55.0];

static INFO: ModuleInfo = ModuleInfo {
    name: "Cooldown",
    category: Category::Render,
    description: "",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct CooldownHud {
    background: BoolValue,
}

impl Default for CooldownHud {
    fn default() -> Self {
        Self { background: BoolValue::new("Render background", "Render background", true) }
    }
}

impl Module for CooldownHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.background)]
    }

    fn hud(&mut self, _host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [4.0, screen[1] * 0.5 + 60.0], SIZE, screen);
        cx.frames.background(draw, [p[0], p[1], SIZE[0], SIZE[1]], self.background.get());
    }
}

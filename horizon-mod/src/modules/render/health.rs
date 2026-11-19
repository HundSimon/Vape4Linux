//! Health (`module/render/Health.java`; spec `render/Health.md`): your health in the middle of
//! the screen. The Java shares one centre-screen stack with other modules; this module draws its
//! own line (the shared stack belongs to `ui/`).

use mod_api::{ClientHost, DrawContext, Host};

use super::entity_kit::{fmt1, half_round, rich_text};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};

static INFO: ModuleInfo = ModuleInfo {
    name: "Health",
    category: Category::Render,
    description: "Displays your health in the center of your screen.",
    default_key: None,
    visible_by_default: true,
    // -21075
    color: 0xFFFF_ADAD,
};

/// Vape's smooth font at scale 1.0, drawn with the vanilla font.
const K: f32 = 16.0 / 9.0;

#[derive(Default)]
pub struct Health;

/// `(label, colour)` for `health` and `absorption` in half hearts (`getModuleDisplayInfo`).
pub fn display(health: f32, absorption: f32) -> (String, String, u32) {
    let mut hearts = health / 2.0;
    let code = if absorption > 0.0 {
        hearts += absorption / 2.0;
        "§6"
    } else {
        "§c"
    };
    let text = fmt1(half_round(hearts));
    let color = if hearts >= 7.0 {
        0xFF02_BE3A
    } else if hearts > 4.0 {
        0xFFFF_F912
    } else {
        0xFFFF_1414
    };
    (text.clone(), format!("{text} {code}❤"), color)
}

impl Module for Health {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, _: &mut Cx) {
        let h: &dyn Host = host;
        let Some(living) = host.local_player().and_then(|p| host.living(p.entity())) else { return };
        let Some(health) = living.health(h) else { return };
        let (text, label, color) = display(health, living.absorption(h).unwrap_or(0.0));
        let size = draw.size();
        let x = size[0] / 2.0 - (draw.text_width(&text) * K / 2.0).ceil();
        rich_text(draw, &label, [x + 1.0, size[1] / 2.0 + 10.0], K, color, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_colours() {
        assert_eq!(display(20.0, 0.0), ("10".to_owned(), "10 §c❤".to_owned(), 0xFF02_BE3A));
        let (t, l, c) = display(7.0, 4.0);
        assert_eq!((t.as_str(), l.as_str(), c), ("5.5", "5.5 §6❤", 0xFFFF_F912));
        assert_eq!(display(4.0, 0.0).2, 0xFFFF_1414);
    }
}

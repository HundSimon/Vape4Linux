//! Chams (`module/render/Chams.java`; spec `render/Chams.md`): players through walls.
//!
//! Horizon cannot re-submit a player model with another depth function or tint, so the effect is
//! approximated with the glowing outline (`entity_outline`), which the game draws through walls:
//! white for the see-through variant, and the visible / occluded colours when `Colored` is on.

use std::collections::HashSet;

use mod_api::{ClientHost, EntityOutlineEvent, EntityRef, Host};

use super::entity_kit::rgba;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Kind, Me};
use crate::core::value::{BoolValue, ColorValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Chams",
    category: Category::Render,
    description: "Render players through walls.",
    default_key: None,
    visible_by_default: true,
    color: 0xFF00_FF00,
};

pub struct Chams {
    hide_bots: BoolValue,
    colored: BoolValue,
    visible_color: ColorValue,
    behind_walls: BoolValue,
    invisible_color: ColorValue,
    /// Players the local player has line of sight to, as of the last tick.
    visible: HashSet<EntityRef>,
    tracked: HashSet<EntityRef>,
}

impl Default for Chams {
    fn default() -> Self {
        Self {
            hide_bots: BoolValue::new("Hide Bots", "Hide Bots", false),
            colored: BoolValue::new("Colored", "Colored", false),
            visible_color: rgba("Colored-Visible Color", "Visible Color", [255, 0, 0], 255),
            behind_walls: BoolValue::new("Colored-Color Behind Walls", "Color Behind Walls", true),
            invisible_color: rgba("Colored-Color Behind Walls-Invisible Color", "Invisible Color", [255, 255, 0], 255),
            visible: HashSet::new(),
            tracked: HashSet::new(),
        }
    }
}

/// The outline colour (`0xRRGGBB`) for a player: `visible` says whether it is in line of sight.
pub fn outline_rgb(colored: bool, behind_walls: bool, visible: bool, visible_color: u32, hidden_color: u32) -> u32 {
    let argb = if !colored {
        0xFFFF_FFFF
    } else if behind_walls && !visible {
        hidden_color
    } else {
        visible_color
    };
    argb & 0x00FF_FFFF
}

impl Module for Chams {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.hide_bots),
            ValueRef::Bool(&mut self.colored),
            ValueRef::Color(&mut self.visible_color),
            ValueRef::Bool(&mut self.behind_walls),
            ValueRef::Color(&mut self.invisible_color),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            "Colored-Visible Color" | "Colored-Color Behind Walls" => self.colored.get(),
            "Colored-Color Behind Walls-Invisible Color" => self.colored.get() && self.behind_walls.get(),
            _ => true,
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.visible.clear();
        self.tracked.clear();
    }

    fn tick_post(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        self.visible.clear();
        self.tracked.clear();
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        let need_los = self.colored.get() && self.behind_walls.get();
        for t in cx.positions.living.iter().filter(|t| t.kind == Kind::Player) {
            if self.hide_bots.get() && targets::is_bot(t) {
                continue;
            }
            self.tracked.insert(t.entity);
            if need_los && me.living.has_line_of_sight(h, t.entity) != Some(false) {
                self.visible.insert(t.entity);
            }
        }
    }

    fn entity_outline(&mut self, host: &dyn ClientHost, event: &mut EntityOutlineEvent<'_>) {
        if event.kind != "minecraft:player" {
            return;
        }
        let Some(entity) = host.entity(event.entity_id) else { return };
        if !self.tracked.contains(&entity) {
            return;
        }
        let rgb = outline_rgb(
            self.colored.get(),
            self.behind_walls.get(),
            self.visible.contains(&entity),
            self.visible_color.argb(0),
            self.invisible_color.argb(0),
        );
        *event.outline = Some(rgb);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_colours() {
        assert_eq!(outline_rgb(false, true, false, 0xFFFF_0000, 0xFFFF_FF00), 0x00FF_FFFF);
        assert_eq!(outline_rgb(true, true, false, 0xFFFF_0000, 0xFFFF_FF00), 0x00FF_FF00);
        assert_eq!(outline_rgb(true, true, true, 0xFFFF_0000, 0xFFFF_FF00), 0x00FF_0000);
        assert_eq!(outline_rgb(true, false, false, 0xFFFF_0000, 0xFFFF_FF00), 0x00FF_0000);
    }
}

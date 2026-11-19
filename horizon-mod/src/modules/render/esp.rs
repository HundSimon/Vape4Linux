//! ESP (`module/render/ESP.java`, `module/render/esp/`; spec `render/ESP.md`): boxes around players,
//! as 3D outlines in the world or 2D rectangles with a health bar and name on the HUD.
//!
//! Reference module for rendering: the world hook with interpolated boxes, the HUD hook with
//! projection, and hiding vanilla name tags of entities the module draws.

use std::collections::HashSet;

use mod_api::{
    ClientHost, DrawContext, EntityRef, RenderLevelStage, RenderNameTagEvent, WorldDepth, WorldDrawContext,
    WorldRenderView,
};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::social::Social;
use crate::core::targets::{self, Kind, Target};
use crate::core::value::{BoolValue, ColorValue, ModeValue, ValueRef};
use crate::render::world::{self, Aabb};
use crate::render::{gui, screen, with_alpha};

static INFO: ModuleInfo = ModuleInfo {
    name: "ESP",
    category: Category::Render,
    description: "Extra Sensory Perception\nRenders an ESP on players.",
    default_key: None,
    visible_by_default: true,
    color: 0xFF00_FF00,
};

pub struct Esp {
    color: ColorValue,
    mode: ModeValue,
    hitbox: BoolValue,
    show_normal: BoolValue,
    bounding_box: BoolValue,
    priority_only: BoolValue,
    health_bar: BoolValue,
    name: BoolValue,
    use_display_name: BoolValue,
    show_background: BoolValue,
    invisibles: BoolValue,
    hide_bots: BoolValue,
    /// Entities the 2D mode drew a name for this frame: their vanilla name tag is hidden.
    named: HashSet<EntityRef>,
}

impl Default for Esp {
    fn default() -> Self {
        Self {
            // rgb(36, 191, 100)
            color: ColorValue::new("Player Color", "Player Color", 0.402_150_5, 0.811_518_3, 0.749_019_6, 1.0),
            mode: ModeValue::new("Mode", "Mode", &["3D", "2D"], 0),
            hitbox: BoolValue::new("Mode-Hitbox", "Hitbox", false),
            show_normal: BoolValue::new("Mode-Show Normal", "Show Normal", false),
            bounding_box: BoolValue::new("Mode-Bounding Box", "Bounding Box", true),
            priority_only: BoolValue::new("Mode-Priority Only", "Priority Only", false),
            health_bar: BoolValue::new("Mode-Health Bar", "Health Bar", false),
            name: BoolValue::new("Mode-Name", "Name", false),
            use_display_name: BoolValue::new("Mode-Use Displayname", "Use Displayname", false),
            show_background: BoolValue::new("Mode-Show Background", "Show Background", false),
            invisibles: BoolValue::new("Invisibles", "Invisibles", false),
            hide_bots: BoolValue::new("Hide Bots", "Hide Bots", false),
            named: HashSet::new(),
        }
    }
}

impl Esp {
    /// `resolveEntityColor`: the colour to draw `t` with, or None to skip it.
    fn color_for(&self, t: &Target, social: &Social, now: u64) -> Option<u32> {
        if t.kind != Kind::Player {
            return None;
        }
        if self.hide_bots.get() && targets::is_bot(t) {
            return None;
        }
        if !self.invisibles.get() && t.invisible_without_equipment() {
            return None;
        }
        Some(social.color_for(&t.name).unwrap_or_else(|| self.color.argb(now)))
    }
}

/// The HitBoxes module's expansion; that module is not ported yet.
const HITBOX_EXPANSION: f64 = 0.0;

fn health_color(f: f32) -> u32 {
    match f {
        f if f >= 0.9 => 0xFF00_FF00,
        f if f >= 0.75 => 0xFFE5_FF00,
        f if f >= 0.5 => 0xFFFF_FF00,
        f if f >= 0.25 => 0xFFFF_7F00,
        _ => 0xFFFF_0000,
    }
}

/// Inverted colour at alpha 70 (the "Show Normal" box).
fn inverse(argb: u32) -> u32 {
    (!argb & 0x00FF_FFFF) | (70 << 24)
}

impl Module for Esp {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Color(&mut self.color),
            ValueRef::Mode(&mut self.mode),
            ValueRef::Bool(&mut self.hitbox),
            ValueRef::Bool(&mut self.show_normal),
            ValueRef::Bool(&mut self.bounding_box),
            ValueRef::Bool(&mut self.priority_only),
            ValueRef::Bool(&mut self.health_bar),
            ValueRef::Bool(&mut self.name),
            ValueRef::Bool(&mut self.use_display_name),
            ValueRef::Bool(&mut self.show_background),
            ValueRef::Bool(&mut self.invisibles),
            ValueRef::Bool(&mut self.hide_bots),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        let three_d = self.mode.is("3D");
        match id {
            "Mode-Hitbox" => three_d,
            "Mode-Show Normal" => three_d && self.hitbox.get(),
            "Mode-Bounding Box" | "Mode-Health Bar" | "Mode-Name" => !three_d,
            "Mode-Priority Only" => !three_d && self.bounding_box.get(),
            "Mode-Use Displayname" | "Mode-Show Background" => !three_d && self.name.get(),
            _ => true,
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().to_owned())
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.named.clear();
    }

    fn world(
        &mut self,
        _host: &dyn ClientHost,
        stage: RenderLevelStage,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel || !self.mode.is("3D") {
            return;
        }
        let extra = if self.hitbox.get() { HITBOX_EXPANSION } else { 0.0 };
        let mut lines = Vec::new();
        for t in &cx.positions.living {
            let Some(color) = self.color_for(t, cx.social, cx.now) else { continue };
            let bbox: Aabb = cx.positions.lerp_box(t.entity, t.bbox, view.partial_tick);
            world::box_lines(world::expand(bbox, extra), color, 1.5, WorldDepth::ThroughWalls, &mut lines);
            if self.hitbox.get() && self.show_normal.get() && HITBOX_EXPANSION > 0.0 {
                world::box_lines(bbox, inverse(color), 1.5, WorldDepth::ThroughWalls, &mut lines);
            }
        }
        world::flush(draw, &lines, &[]);
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        self.named.clear();
        if !self.mode.is("2D") {
            return;
        }
        let size = draw.size();
        let partial = screen::partial_tick(host);
        for t in &cx.positions.living {
            let Some(color) = self.color_for(t, cx.social, cx.now) else { continue };
            let bbox = cx.positions.lerp_box(t.entity, t.bbox, partial);
            let Some([mut left, mut top, mut right, mut bottom]) = screen::box_rect(host, bbox, size) else { continue };
            let priority = cx.social.is_friend(&t.name) || cx.social.is_enemy(&t.name);
            let alpha = ((color >> 24) & 0xFF) as f32 / 255.0;
            let shade = with_alpha(0, (0.4 * alpha * 255.0) as u8);

            if self.bounding_box.get() && (!self.priority_only.get() || priority) {
                gui::outline(draw, [left, top, right - left, bottom - top], 1.0, shade);
                gui::outline(draw, [left + 1.0, top + 1.0, right - left - 2.0, bottom - top - 2.0], 1.0, shade);
                gui::outline(draw, [left + 0.5, top + 0.5, right - left - 1.0, bottom - top - 1.0], 1.0, color);
                (left, top, right, bottom) = (left + 0.5, top + 0.5, right - 0.5, bottom - 0.5);
            }
            if self.health_bar.get() && t.max_health > 0.0 {
                let f = (t.health / t.max_health).min(1.0);
                draw.fill([left - 4.0, top + 0.5, 2.0, bottom - top - 1.0], 0x6600_0000);
                let fill_h = (bottom - top - 1.0) * f - 1.0;
                draw.fill([left - 3.5, top + 1.0, 1.0, fill_h.max(0.0)], health_color(f));
            }
            if self.name.get() {
                let text = if self.use_display_name.get() && !priority {
                    // The tab-list display name is not read yet; the plain name stands in.
                    t.name.chars().filter(|c| c.is_ascii() || *c == '§').collect()
                } else {
                    t.name.clone()
                };
                let w = draw.text_width(&text) * 0.9;
                let mid = (left + right) / 2.0;
                if self.show_background.get() {
                    let bg = [mid - w / 2.0 - 1.5, top - 10.0, w + 3.0, 9.0];
                    draw.fill(bg, if priority { color } else { 0x5F00_0000 });
                    gui::outline(draw, bg, 0.5, 0x6600_0000);
                }
                draw.text(&text, [mid - w / 2.0, top - 8.0], if priority { 0xFFFF_FFFF } else { color }, true);
                self.named.insert(t.entity);
            }
        }
    }

    fn name_tag(&mut self, host: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {
        if self.named.is_empty() {
            return;
        }
        if host.entity(event.entity_id).is_some_and(|e| self.named.contains(&e)) {
            event.visible = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_colours_and_inverse() {
        assert_eq!(health_color(1.0), 0xFF00_FF00);
        assert_eq!(health_color(0.3), 0xFFFF_7F00);
        assert_eq!(inverse(0xFF24_BF64), 0x46DB_409B);
    }
}

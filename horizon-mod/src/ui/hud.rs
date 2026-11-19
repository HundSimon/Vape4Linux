//! The array list: Vape's "Text GUI" settings module (`module/none/TextGuiSettings.java`,
//! spec `specs/none/TextGui.md`), drawn top-right with vanilla's font.

use std::collections::HashMap;

use mod_api::client::hud_layout::PoseOp;
use mod_api::{ClientHost, DrawContext, GuiDraw, Text};

use crate::core::registry::{Category, Module, ModuleInfo, Registry};
use crate::core::value::{BoolValue, ColorValue, ListValue, ModeValue, NumberValue, TextValue, ValueRef};
use crate::render::{lerp_color, with_alpha};

pub struct TextGui {
    pub sort: ModeValue,
    pub color_mode: ModeValue,
    pub color: ColorValue,
    pub suffix_mode: ModeValue,
    pub click_disable: BoolValue,
    pub shadow: BoolValue,
    pub animations: BoolValue,
    pub watermark: BoolValue,
    pub background: BoolValue,
    pub hide_modules: BoolValue,
    pub hidden: ListValue,
    pub rescale: BoolValue,
    pub scale: NumberValue,
    pub add_custom_text: BoolValue,
    pub custom_text: TextValue,
    pub custom_text_colored: BoolValue,
    pub custom_text_color: ColorValue,
    pub smooth_font: BoolValue,
}

static INFO: ModuleInfo = ModuleInfo {
    name: "Text GUI",
    category: Category::None,
    description: "The list of enabled modules",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

// (206, 7, 7) as hue/saturation/brightness.
const RED: (f32, f32, f32) = (0.0, 0.966, 0.808);

impl Default for TextGui {
    fn default() -> Self {
        Self {
            sort: ModeValue::new("Sort", "Sort", &["Length", "Alphabetical"], 0),
            color_mode: ModeValue::new("Color Mode", "Color Mode", &["Module color", "Match GUI color", "Custom color"], 0),
            color: ColorValue::new("Text GUI color", "Text GUI color", RED.0, RED.1, RED.2, 1.0),
            suffix_mode: ModeValue::new("Suffix mode", "Suffix mode", &["Basic", "Extended", "None"], 0),
            click_disable: BoolValue::new("Click disable", "Click disable", false),
            shadow: BoolValue::new("Shadow", "Shadow", true),
            animations: BoolValue::new("Animations", "Animations", true),
            watermark: BoolValue::new("Watermark", "Watermark", false),
            background: BoolValue::new("Render background", "Render background", true),
            hide_modules: BoolValue::new("Hide modules", "Hide modules", false),
            hidden: ListValue::new("module-show-blacklist", "Hidden Modules", &["ESP", "NameTags", "StorageESP"]),
            rescale: BoolValue::new("Rescale", "Rescale", true),
            scale: NumberValue::new("Scale", "Scale", 1.0, 0.1, 2.0, 0.1),
            add_custom_text: BoolValue::new("Add custom text", "Add custom text", false),
            custom_text: TextValue::new("Custom text", "Custom text", "").base64(),
            custom_text_colored: BoolValue::new("Set custom text color", "Set custom text color", false),
            custom_text_color: ColorValue::new("Color of custom text", "Color of custom text", RED.0, RED.1, RED.2, 1.0),
            smooth_font: BoolValue::new("Smooth font", "Smooth font", true),
        }
    }
}

impl Module for TextGui {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.sort),
            ValueRef::Mode(&mut self.color_mode),
            ValueRef::Color(&mut self.color),
            ValueRef::Mode(&mut self.suffix_mode),
            ValueRef::Bool(&mut self.click_disable),
            ValueRef::Bool(&mut self.shadow),
            ValueRef::Bool(&mut self.animations),
            ValueRef::Bool(&mut self.watermark),
            ValueRef::Bool(&mut self.background),
            ValueRef::Bool(&mut self.hide_modules),
            ValueRef::List(&mut self.hidden),
            ValueRef::Bool(&mut self.rescale),
            ValueRef::Number(&mut self.scale),
            ValueRef::Bool(&mut self.add_custom_text),
            ValueRef::Text(&mut self.custom_text),
            ValueRef::Bool(&mut self.custom_text_colored),
            ValueRef::Color(&mut self.custom_text_color),
            ValueRef::Bool(&mut self.smooth_font),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            "Text GUI color" => self.color_mode.is("Custom color"),
            "module-show-blacklist" => self.hide_modules.get(),
            "Custom text" | "Set custom text color" => self.add_custom_text.get(),
            "Color of custom text" => self.add_custom_text.get() && self.custom_text_colored.get(),
            _ => true,
        }
    }

    fn as_text_gui(&self) -> Option<&TextGui> {
        Some(self)
    }
}

/// Per-module enter/leave animation (0..1), stepped every 10 ms by 0.08.
#[derive(Default)]
pub struct ListAnimation {
    progress: HashMap<&'static str, (f32, bool)>,
    last_step: u64,
}

const ROW_H: i32 = 11;

struct Row {
    name: &'static str,
    suffix: String,
    color: u32,
    progress: f32,
}

pub fn draw_array_list(registry: &mut Registry, anim: &mut ListAnimation, draw: &mut dyn DrawContext, now: u64) {
    let Some(cfg) = registry.text_gui() else { return };
    let gui_color = registry.gui_settings().map(|g| g.color.argb(now));
    let animate = cfg.animations.get();
    let scale = cfg.scale.get() as f32;

    // Which modules are listed now.
    let mut rows: Vec<Row> = Vec::new();
    for slot in &registry.slots {
        let info = slot.info();
        if !slot.enabled || info.color == 0 || matches!(info.category, Category::None | Category::Hud) || !slot.visible {
            continue;
        }
        if cfg.hide_modules.get() && cfg.hidden.contains(info.name) {
            continue;
        }
        let suffix = match cfg.suffix_mode.index {
            0 => slot.module.suffix(),
            1 => slot.module.detailed_suffix(),
            _ => None,
        }
        .unwrap_or_default();
        let color = match cfg.color_mode.index {
            1 => gui_color.unwrap_or(info.color),
            2 => cfg.color.argb(now),
            _ => info.color,
        };
        rows.push(Row { name: info.name, suffix, color, progress: 1.0 });
    }

    // Enter/leave animation state.
    for row in &rows {
        anim.progress.entry(row.name).or_insert((if animate { 0.0 } else { 1.0 }, true)).1 = true;
    }
    let listed: Vec<&'static str> = rows.iter().map(|r| r.name).collect();
    for (name, (_, entering)) in anim.progress.iter_mut() {
        if !listed.contains(name) {
            *entering = false;
        }
    }
    if !animate || now.saturating_sub(anim.last_step) >= 10 {
        anim.last_step = now;
        for (p, entering) in anim.progress.values_mut() {
            *p = if !animate {
                if *entering { 1.0 } else { 0.0 }
            } else if *entering {
                (*p + 0.08).min(1.0)
            } else {
                (*p - 0.08).max(0.0)
            };
        }
    }
    anim.progress.retain(|_, (p, entering)| *entering || *p > 0.0);
    for row in &mut rows {
        row.progress = anim.progress.get(row.name).map_or(1.0, |(p, _)| *p);
    }
    // Leaving modules stay until their animation ends.
    for (name, (p, entering)) in &anim.progress {
        if !*entering {
            if let Some(slot) = registry.slots.iter().find(|s| s.info().name == *name) {
                rows.push(Row { name, suffix: String::new(), color: slot.info().color, progress: *p });
            }
        }
    }

    let width = |r: &Row, draw: &dyn DrawContext| -> f32 {
        let suffix = if r.suffix.is_empty() { 0.0 } else { draw.text_width(&format!(" {}", r.suffix)) };
        draw.text_width(r.name) + suffix
    };
    if cfg.sort.index == 0 {
        rows.sort_by(|a, b| width(b, draw).total_cmp(&width(a, draw)));
    } else {
        rows.sort_by(|a, b| a.name.cmp(b.name));
    }

    let [screen_w, _] = draw.size();
    let right = (screen_w / scale).floor() as i32 - 2;
    let mut ops = vec![GuiDraw::Push(vec![PoseOp::Scale(scale, scale)])];
    let mut y = 2;
    if cfg.add_custom_text.get() && !cfg.custom_text.value.is_empty() {
        let text = cfg.custom_text.value.replace('&', "§");
        let w = draw.text_width(&text).ceil() as i32;
        let color = if cfg.custom_text_colored.get() { cfg.custom_text_color.argb(now) } else { 0xFFFF_FFFF };
        ops.push(GuiDraw::Text { text: Text::literal(text), x: right - w, y, color, shadow: cfg.shadow.get() });
        y += ROW_H + 1;
    }
    let rainbow_base = now as f32 / 40.0;
    for (i, row) in rows.iter().enumerate() {
        let w = width(row, draw).ceil() as i32;
        let slide = ((1.0 - row.progress) * (w + 6) as f32) as i32;
        let x = right - w + slide;
        if cfg.background.get() {
            ops.push(GuiDraw::Fill { x0: x - 3, y0: y, x1: right + 2 + slide, y1: y + ROW_H, color: 0x6E00_0000 });
            ops.push(GuiDraw::Fill { x0: right + 2 + slide - 1, y0: y, x1: right + 2 + slide, y1: y + ROW_H, color: row.color });
        }
        let color = if cfg.color_mode.index == 1 && gui_color.is_none() {
            lerp_color(row.color, 0xFFFF_FFFF, ((rainbow_base + i as f32 * 8.0) % 100.0) / 400.0)
        } else {
            row.color
        };
        ops.push(GuiDraw::Text { text: Text::literal(row.name), x, y: y + 2, color, shadow: cfg.shadow.get() });
        if !row.suffix.is_empty() {
            let nx = x + draw.text_width(&format!("{} ", row.name)).ceil() as i32;
            ops.push(GuiDraw::Text {
                text: Text::literal(row.suffix.clone()),
                x: nx,
                y: y + 2,
                color: with_alpha(0xFFAA_AAAA, 0xFF),
                shadow: cfg.shadow.get(),
            });
        }
        y += ROW_H;
    }
    ops.push(GuiDraw::Pop);
    let _ = draw.gui_paint(&ops);
}

/// The HUD layer: the array list, then each enabled module's own HUD.
pub fn draw(state: &mut crate::core::State, host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let now = host.millis();
    draw_array_list(&mut state.registry, &mut state.list_anim, draw, now);
    state.frames.drawn.clear();
    state.frames.editing = state.gui.is_open;
    let (registry, mut cx) = state.cx(now);
    for m in registry.enabled() {
        m.hud(host, draw, &mut cx);
    }
    state.notify.draw(draw, now);
}

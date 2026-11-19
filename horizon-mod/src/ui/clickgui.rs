//! The click GUI: one draggable panel per category. Left click toggles a module, right click shows
//! its values, middle click (or shift + left) binds it. The "GUI" settings module holds the
//! colour and the open key (`module/none/ClientSettings.java`, spec `specs/none/ClientSettings.md`).

use mod_api::{ClientHost, DrawContext, Flow, ScreenRenderPostEvent};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo, Registry};
use crate::core::value::{BoolValue, ColorValue, FILTER_LABELS, ModeValue, NumberValue, ValueRef};
use crate::core::State;
use crate::render::{gui, with_alpha};

pub struct GuiSettings {
    pub blur: BoolValue,
    pub multi_keybinding: BoolValue,
    pub bind_indicator: BoolValue,
    pub tooltips: BoolValue,
    pub rainbow_speed: NumberValue,
    pub search_style: ModeValue,
    pub notifications: BoolValue,
    pub toggle_alert: BoolValue,
    /// `Gui Color`, (5, 134, 105) by default.
    pub color: ColorValue,
}

static INFO: ModuleInfo = ModuleInfo {
    name: "GUI",
    category: Category::None,
    description: "Shift click any module button to bind it to a key.",
    default_key: Some("key.keyboard.right.shift"),
    visible_by_default: false,
    color: 0,
};

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            blur: BoolValue::new("Blur background", "Blur background", true),
            multi_keybinding: BoolValue::new("Enable Multi-Keybinding", "Enable Multi-Keybinding", false),
            bind_indicator: BoolValue::new("GUI bind indicator", "GUI bind indicator", true),
            tooltips: BoolValue::new("Show tooltips", "Show tooltips", true),
            rainbow_speed: NumberValue::new("Rainbow speed", "Rainbow speed", 1.0, 0.1, 10.0, 0.1),
            search_style: ModeValue::new("Search bar style", "Search bar style", &["Integrated", "None", "Floating"], 2),
            notifications: BoolValue::new("Notifications", "Notifications", true),
            toggle_alert: BoolValue::new("Toggle alert", "Toggle alert", false),
            color: ColorValue::new("Gui Color", "Gui Color", 0.4625, 0.963, 0.525, 1.0),
        }
    }
}

impl Module for GuiSettings {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }
    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.blur),
            ValueRef::Bool(&mut self.multi_keybinding),
            ValueRef::Bool(&mut self.bind_indicator),
            ValueRef::Bool(&mut self.tooltips),
            ValueRef::Number(&mut self.rainbow_speed),
            ValueRef::Mode(&mut self.search_style),
            ValueRef::Bool(&mut self.notifications),
            ValueRef::Bool(&mut self.toggle_alert),
            ValueRef::Color(&mut self.color),
        ]
    }
    fn value_visible(&self, id: &str) -> bool {
        id != "Toggle alert" || self.notifications.get()
    }
    fn as_gui_settings(&self) -> Option<&GuiSettings> {
        Some(self)
    }
}

const PANEL_W: f32 = 112.0;
const HEADER_H: f32 = 16.0;
const ROW_H: f32 = 14.0;
const VALUE_H: f32 = 12.0;

struct Panel {
    category: Category,
    pos: [f32; 2],
    open: bool,
}

#[derive(Clone, Copy)]
enum Target {
    Header(usize),
    Module(usize),
    /// Slot, index into its `values()`.
    Value(usize, usize),
    BindRow(usize),
    /// The settings panel's own rows: a settings slot's value.
    Settings(usize, usize),
    /// One flag row of a target filter value: slot, value, flag.
    Flag(usize, usize, usize),
}

enum Drag {
    Panel { panel: usize, grab: [f32; 2] },
    Slider { slot: usize, value: usize, rect: [f32; 4], high: Option<bool> },
    /// A HUD frame, by id, grabbed at an offset from its corner.
    Frame { id: &'static str, grab: [f32; 2] },
}

pub struct ClickGui {
    panels: Vec<Panel>,
    expanded: Vec<usize>,
    binding: Option<usize>,
    drag: Option<Drag>,
    hits: Vec<([f32; 4], Target)>,
    want_open: bool,
    pub is_open: bool,
}

impl Default for ClickGui {
    fn default() -> Self {
        let mut panels: Vec<Panel> = Category::GUI
            .iter()
            .enumerate()
            .map(|(i, c)| Panel { category: *c, pos: [8.0 + i as f32 * (PANEL_W + 6.0), 8.0], open: true })
            .collect();
        panels.push(Panel { category: Category::None, pos: [8.0, 200.0], open: false });
        Self { panels, expanded: Vec::new(), binding: None, drag: None, hits: Vec::new(), want_open: false, is_open: false }
    }
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

pub fn is_open_key(state: &State, key: &str) -> bool {
    state.registry.slots.iter().any(|s| s.module.as_gui_settings().is_some() && s.bind.keys.iter().any(|k| k == key))
}

pub fn open(state: &mut State) {
    state.gui.want_open = true;
}

/// Opens the screen on the client tick after the key, where writes are allowed.
pub fn tick(state: &mut State, host: &dyn ClientHost) {
    if state.gui.want_open {
        state.gui.want_open = false;
        state.actions.push(Action::OpenModScreen);
    }
    state.gui.is_open = host.mod_screen() == Some(crate::core::MOD_ID);
    if !state.gui.is_open {
        state.gui.binding = None;
        state.gui.drag = None;
    }
}

fn accent(registry: &Registry, now: u64) -> u32 {
    registry.gui_settings().map_or(0xFF05_8669, |g| g.color.argb(now))
}

pub fn draw(state: &mut State, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let now = host.millis();
    let draw: &mut dyn DrawContext = &mut *event.draw;
    let mouse = event.screen.mouse;
    let accent = accent(&state.registry, now);
    let gui = &mut state.gui;
    gui.hits.clear();
    let [sw, sh] = draw.size();
    draw.fill([0.0, 0.0, sw, sh], 0x5000_0000);

    for (pi, panel) in gui.panels.iter().enumerate() {
        let [x, mut y] = panel.pos;
        let title = if panel.category == Category::None { "Settings" } else { panel.category.name() };
        gui::rounded_rect(draw, [x, y, PANEL_W, HEADER_H], 3.0, 0xF018_1818);
        draw.fill([x, y + HEADER_H - 1.0, PANEL_W, 1.0], accent);
        draw.text(title, [x + 5.0, y + 4.0], 0xFFFF_FFFF, true);
        draw.text(if panel.open { "-" } else { "+" }, [x + PANEL_W - 10.0, y + 4.0], 0xFFAA_AAAA, false);
        gui.hits.push(([x, y, PANEL_W, HEADER_H], Target::Header(pi)));
        y += HEADER_H;
        if !panel.open {
            continue;
        }
        for (si, slot) in state.registry.slots.iter_mut().enumerate() {
            let info = slot.info();
            if info.category != panel.category {
                continue;
            }
            let expanded = gui.expanded.contains(&si) || panel.category == Category::None;
            if panel.category != Category::None {
                let rect = [x, y, PANEL_W, ROW_H];
                let hover = inside(rect, mouse);
                let bg = if slot.enabled { with_alpha(accent, 0xE0) } else if hover { 0xF02A_2A2A } else { 0xF020_2020 };
                draw.fill(rect, bg);
                let label = if gui.binding == Some(si) { "Press a key...".to_owned() } else { info.name.to_owned() };
                draw.text(&label, [x + 5.0, y + 3.0], 0xFFFF_FFFF, true);
                if !slot.bind.keys.is_empty() {
                    let b = slot.bind.label();
                    let w = draw.text_width(&b);
                    draw.text(&b, [x + PANEL_W - w - 4.0, y + 3.0], 0xFF90_9090, false);
                }
                gui.hits.push((rect, Target::Module(si)));
                y += ROW_H;
            } else {
                draw.fill([x, y, PANEL_W, ROW_H], 0xF014_1414);
                draw.text(info.name, [x + 5.0, y + 3.0], accent, true);
                y += ROW_H;
            }
            if !expanded {
                continue;
            }
            let visible: Vec<bool> = {
                let ids: Vec<&'static str> = slot.module.values().iter().map(|v| v.meta().id).collect();
                ids.iter().map(|id| slot.module.value_visible(id)).collect()
            };
            let mut values = slot.module.values();
            for (vi, v) in values.iter_mut().enumerate() {
                if !visible.get(vi).copied().unwrap_or(true) {
                    continue;
                }
                if let ValueRef::Filter(f) = v {
                    // A filter shows as a header and one checkbox row per flag.
                    draw.fill([x, y, PANEL_W, VALUE_H], 0xF010_1010);
                    draw.text(f.meta.name, [x + 8.0, y + 2.0], 0xFFDD_DDDD, false);
                    y += VALUE_H;
                    for (fi, label) in FILTER_LABELS.iter().enumerate() {
                        let rect = [x, y, PANEL_W, VALUE_H];
                        draw.fill(rect, 0xF010_1010);
                        checkbox(draw, label, f.flags[fi], [x + 6.0, y, PANEL_W - 6.0, VALUE_H], accent);
                        gui.hits.push((rect, Target::Flag(si, vi, fi)));
                        y += VALUE_H;
                    }
                    continue;
                }
                let rect = [x, y, PANEL_W, VALUE_H];
                draw.fill(rect, 0xF010_1010);
                draw_value(draw, v, rect, accent, now);
                let target = if panel.category == Category::None { Target::Settings(si, vi) } else { Target::Value(si, vi) };
                gui.hits.push((rect, target));
                y += VALUE_H;
            }
            if panel.category != Category::None {
                let rect = [x, y, PANEL_W, VALUE_H];
                draw.fill(rect, 0xF010_1010);
                let text = format!("Bind: {} ({})", if slot.bind.keys.is_empty() { "none".into() } else { slot.bind.label() }, slot.bind.mode.json_name());
                draw.text(&text, [x + 8.0, y + 2.0], 0xFF90_9090, false);
                gui.hits.push((rect, Target::BindRow(si)));
                y += VALUE_H;
            }
        }
        draw.fill([x, y, PANEL_W, 2.0], with_alpha(accent, 0xC0));
    }
}

fn checkbox(draw: &mut dyn DrawContext, name: &str, on: bool, rect: [f32; 4], accent: u32) {
    let [x, y, w, _] = rect;
    draw.text(name, [x + 8.0, y + 2.0], 0xFFDD_DDDD, false);
    let bx = [x + w - 12.0, y + 2.0, 8.0, 8.0];
    gui::outline(draw, bx, 1.0, 0xFF60_6060);
    if on {
        draw.fill([bx[0] + 2.0, bx[1] + 2.0, 4.0, 4.0], accent);
    }
}

fn draw_value(draw: &mut dyn DrawContext, v: &mut ValueRef<'_>, rect: [f32; 4], accent: u32, now: u64) {
    let [x, y, w, h] = rect;
    let name = v.meta().name;
    let text_y = y + 2.0;
    match v {
        ValueRef::Bool(b) => checkbox(draw, name, b.value, rect, accent),
        ValueRef::Number(n) => {
            let t = ((n.value - n.min) / (n.max - n.min).max(f64::EPSILON)) as f32;
            draw.fill([x + 4.0, y + h - 2.0, (w - 8.0) * t, 1.5], accent);
            draw.text(name, [x + 8.0, text_y], 0xFFDD_DDDD, false);
            let s = v.display();
            let sw = draw.text_width(&s);
            draw.text(&s, [x + w - sw - 4.0, text_y], 0xFFAA_AAAA, false);
        }
        ValueRef::Range(r) => {
            let span = (r.max - r.min).max(f64::EPSILON);
            let (a, b) = (((r.low - r.min) / span) as f32, ((r.high - r.min) / span) as f32);
            draw.fill([x + 4.0 + (w - 8.0) * a, y + h - 2.0, (w - 8.0) * (b - a).max(0.02), 1.5], accent);
            draw.text(name, [x + 8.0, text_y], 0xFFDD_DDDD, false);
            let s = v.display();
            let sw = draw.text_width(&s);
            draw.text(&s, [x + w - sw - 4.0, text_y], 0xFFAA_AAAA, false);
        }
        ValueRef::Color(c) => {
            draw.text(name, [x + 8.0, text_y], 0xFFDD_DDDD, false);
            draw.fill([x + w - 14.0, y + 2.0, 10.0, 8.0], c.argb(now));
        }
        other => {
            let s = format!("{name}: {}", other.display());
            draw.text(&s, [x + 8.0, text_y], 0xFFDD_DDDD, false);
        }
    }
}

fn hit(state: &State, at: [f32; 2]) -> Option<Target> {
    state.gui.hits.iter().rev().find(|(r, _)| inside(*r, at)).map(|(_, t)| *t)
}

pub fn mouse_pressed(state: &mut State, host: &dyn ClientHost, at: [f32; 2], button: i32) -> Flow {
    let Some(target) = hit(state, at) else {
        // Not on a panel: a left press on a HUD frame starts moving it.
        let frame = state.frames.drawn.iter().rev().find(|(_, r)| inside(*r, at)).copied();
        if let (0, Some((id, r))) = (button, frame) {
            state.gui.drag = Some(Drag::Frame { id, grab: [at[0] - r[0], at[1] - r[1]] });
            return Flow::Cancel;
        }
        return Flow::Continue;
    };
    let now = host.millis();
    let shift = host.modifiers().shift();
    match target {
        Target::Header(p) => {
            if button == 1 {
                state.gui.panels[p].open = !state.gui.panels[p].open;
            } else if button == 0 {
                let pos = state.gui.panels[p].pos;
                state.gui.drag = Some(Drag::Panel { panel: p, grab: [at[0] - pos[0], at[1] - pos[1]] });
            }
        }
        Target::Module(si) => match button {
            0 if shift => state.gui.binding = Some(si),
            0 => {
                let (registry, mut cx) = state.cx(now);
                let slot = &mut registry.slots[si];
                let on = !slot.enabled;
                Registry::set_enabled(slot, on, host, &mut cx);
            }
            1 => {
                if let Some(i) = state.gui.expanded.iter().position(|e| *e == si) {
                    state.gui.expanded.remove(i);
                } else {
                    state.gui.expanded.push(si);
                }
            }
            2 => state.gui.binding = Some(si),
            _ => {}
        },
        Target::BindRow(si) => {
            if button == 1 {
                let b = &mut state.registry.slots[si].bind;
                b.mode = if b.mode == crate::core::bind::BindMode::Toggle {
                    crate::core::bind::BindMode::Held
                } else {
                    crate::core::bind::BindMode::Toggle
                };
            } else {
                state.gui.binding = Some(si);
            }
        }
        Target::Flag(si, vi, fi) => {
            if let Some(ValueRef::Filter(f)) = state.registry.slots[si].module.values().get_mut(vi) {
                if let Some(flag) = f.flags.get_mut(fi) {
                    *flag = !*flag;
                }
            }
        }
        Target::Value(si, vi) | Target::Settings(si, vi) => {
            let rect = state.gui.hits.iter().find(|(_, t)| matches!(t, Target::Value(a, b) | Target::Settings(a, b) if *a == si && *b == vi)).map(|(r, _)| *r);
            let mut values = state.registry.slots[si].module.values();
            let Some(v) = values.get_mut(vi) else { return Flow::Cancel };
            match v {
                ValueRef::Bool(b) => b.value = !b.value,
                ValueRef::Mode(m) => m.cycle(button == 0),
                ValueRef::Color(c) if button == 1 => c.rainbow = !c.rainbow,
                ValueRef::Number(_) | ValueRef::Range(_) | ValueRef::Color(_) => {
                    if let Some(rect) = rect {
                        let high = if let ValueRef::Range(r) = v {
                            let t = slider_t(rect, at[0]) as f64 * (r.max - r.min) + r.min;
                            Some((t - r.high).abs() < (t - r.low).abs())
                        } else {
                            None
                        };
                        drop(values);
                        state.gui.drag = Some(Drag::Slider { slot: si, value: vi, rect, high });
                        slide(state, at);
                    }
                }
                _ => {}
            }
        }
    }
    state.dirty_since.get_or_insert(now);
    Flow::Cancel
}

fn slider_t(rect: [f32; 4], x: f32) -> f32 {
    ((x - rect[0] - 4.0) / (rect[2] - 8.0)).clamp(0.0, 1.0)
}

fn slide(state: &mut State, at: [f32; 2]) {
    let Some(Drag::Slider { slot, value, rect, high }) = state.gui.drag else { return };
    let t = slider_t(rect, at[0]);
    let mut values = state.registry.slots[slot].module.values();
    match values.get_mut(value) {
        Some(ValueRef::Number(n)) => n.set(n.min + (n.max - n.min) * f64::from(t)),
        Some(ValueRef::Range(r)) => {
            let v = r.min + (r.max - r.min) * f64::from(t);
            if high == Some(true) { r.set(r.low, v) } else { r.set(v, r.high) }
        }
        Some(ValueRef::Color(c)) => c.hue = t,
        _ => {}
    }
}

pub fn mouse_released(state: &mut State, _button: i32) -> Flow {
    if state.gui.drag.take().is_some() { Flow::Cancel } else { Flow::Continue }
}

pub fn mouse_dragged(state: &mut State, at: [f32; 2]) -> Flow {
    match state.gui.drag {
        Some(Drag::Panel { panel, grab }) => {
            state.gui.panels[panel].pos = [at[0] - grab[0], at[1] - grab[1]];
            Flow::Cancel
        }
        Some(Drag::Slider { .. }) => {
            slide(state, at);
            Flow::Cancel
        }
        Some(Drag::Frame { id, grab }) => {
            state.frames.set(id, [at[0] - grab[0], at[1] - grab[1]]);
            state.dirty_since.get_or_insert(0);
            Flow::Cancel
        }
        None => Flow::Continue,
    }
}

pub fn mouse_scrolled(state: &mut State, _at: [f32; 2], amount: f64) -> Flow {
    let dy = (amount * 12.0) as f32;
    for p in &mut state.gui.panels {
        p.pos[1] += dy;
    }
    Flow::Cancel
}

pub fn key_pressed(state: &mut State, host: &dyn ClientHost, key: &str) -> Flow {
    if let Some(si) = state.gui.binding.take() {
        let bind = &mut state.registry.slots[si].bind;
        if key == "key.keyboard.escape" || key == "key.keyboard.backspace" || key == "key.keyboard.delete" {
            bind.keys.clear();
        } else {
            bind.keys = vec![key.to_owned()];
        }
        state.dirty_since.get_or_insert(host.millis());
        return Flow::Cancel;
    }
    if is_open_key(state, key) {
        state.actions.push(Action::CloseModScreen);
        state.dirty_since.get_or_insert(host.millis());
        return Flow::Cancel;
    }
    Flow::Continue
}

pub fn char_typed(_state: &mut State, _c: char) -> Flow {
    Flow::Continue
}

/// Unused for now: the settings modules toggle nothing.
#[allow(dead_code)]
fn _cx_unused(_: &mut Cx) {}

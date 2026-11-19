//! The click GUI, drawn as Vape v4 draws it: the main panel (categories, MISC, quick actions), one
//! frame per opened category with module rows that expand into their settings, the search bar,
//! the settings panel and the HUD editor. Layout and colours were measured from the real client
//! at 1280x720, GUI scale 2; all coordinates here are physical pixels at that scale ("design
//! pixels", see `vape::paint`).
//!
//! The "GUI" settings module holds the colour and the open key (`module/none/ClientSettings.java`,
//! spec `specs/none/ClientSettings.md`).

use mod_api::{ClientHost, DrawContext, Flow, ScreenRenderPostEvent};

use super::vape::font::{self, FontData};
use super::vape::icon_data as ic;
use super::vape::paint::{alpha, rgb, Painter, DESIGN};
use crate::core::actions::Action;
use crate::core::registry::{Category, Module, ModuleInfo, Registry};
use crate::core::value::{BoolValue, ColorValue, FILTER_LABELS, ModeValue, NumberValue, ValueRef};
use crate::core::State;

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

// Colours of the dark theme.
const PANEL: u32 = rgb(20, 20, 20);
const ROW: u32 = rgb(26, 25, 26);
const SELECTED: u32 = rgb(31, 30, 31);
const BORDER: u32 = rgb(37, 37, 37);
const TRACK: u32 = rgb(37, 37, 37);
const TOGGLE_OFF: u32 = rgb(54, 53, 54);
const BIND_BG: u32 = rgb(46, 45, 46);
const PILL: u32 = rgb(32, 31, 32);
const TEXT: u32 = rgb(149, 149, 149);
const TEXT_MAIN: u32 = rgb(153, 153, 153);
const TITLE: u32 = rgb(185, 185, 185);
const VALUE_TEXT: u32 = rgb(153, 153, 153);
const SLIDER_TEXT: u32 = rgb(148, 148, 148);
const DIM: u32 = rgb(118, 118, 118);
const CHEVRON: u32 = rgb(103, 104, 103);
const MISC: u32 = rgb(75, 74, 75);
const WHITE: u32 = rgb(255, 255, 255);
const STAR: u32 = rgb(237, 129, 43);

const FRAME_W: i32 = 220;
const HEADER_H: i32 = 37;
const ROW_H: i32 = 40;
/// Fourteen rows show before a frame scrolls.
const LIST_MAX: i32 = 14 * ROW_H;
const MAIN_H: i32 = 418;

fn r26() -> &'static FontData {
    font::regular(26)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Panel {
    Category(Category),
    Favorites,
    Friends,
    Profiles,
    Macros,
    Search,
}

impl Panel {
    fn title(self) -> &'static str {
        match self {
            Panel::Category(c) => c.name(),
            Panel::Favorites => "Favorites",
            Panel::Friends => "Friends",
            Panel::Profiles => "Profiles",
            Panel::Macros => "Macros",
            Panel::Search => "Search",
        }
    }
}

struct Frame {
    panel: Panel,
    pos: [i32; 2],
    collapsed: bool,
    scroll: i32,
    expanded: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Main,
    Hud,
}

#[derive(Clone, Copy, Debug)]
enum Target {
    MainHeader,
    MainRow(usize),
    Misc(Panel),
    Gear,
    Sync,
    Favorites,
    HudSwitch,
    SearchBox,
    Header(usize),
    Collapse(usize),
    Module(usize, usize),
    Dots(usize, usize),
    Star(usize),
    Bind(usize),
    Value(usize, usize),
    /// A dropdown entry: slot, value, option (a filter's flag for a filter value).
    Option(usize, usize, usize),
    SettingsBack,
    Rebind,
    HudTab(usize),
    HudToggle(usize),
    HudDots(usize),
    /// Swallows clicks on a panel's background.
    Block,
}

enum Drag {
    Frame { frame: usize, grab: [i32; 2] },
    Main { grab: [i32; 2] },
    Slider { slot: usize, value: usize, x0: i32, high: Option<bool> },
    HudFrame { id: &'static str, grab: [f32; 2] },
}

pub struct ClickGui {
    frames: Vec<Frame>,
    main_pos: [i32; 2],
    search: String,
    binding: Option<usize>,
    drag: Option<Drag>,
    hits: Vec<([i32; 4], Target)>,
    /// An open dropdown: slot and value.
    dropdown: Option<(usize, usize)>,
    /// A text or list value taking typed text.
    editing: Option<(usize, usize, String)>,
    settings_open: bool,
    layer: Layer,
    hud_tab: usize,
    hud_config: Option<usize>,
    hud_scroll: i32,
    mouse: [i32; 2],
    want_open: bool,
    pub is_open: bool,
}

impl Default for ClickGui {
    fn default() -> Self {
        Self {
            frames: Vec::new(),
            main_pos: [64, 63],
            search: String::new(),
            binding: None,
            drag: None,
            hits: Vec::new(),
            dropdown: None,
            editing: None,
            settings_open: false,
            layer: Layer::Main,
            hud_tab: 1,
            hud_config: None,
            hud_scroll: 0,
            mouse: [0, 0],
            want_open: false,
            is_open: false,
        }
    }
}

fn inside(r: [i32; 4], p: [i32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

fn design(at: [f32; 2]) -> [i32; 2] {
    [(at[0] * DESIGN).floor() as i32, (at[1] * DESIGN).floor() as i32]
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
        state.gui.dropdown = None;
        state.gui.editing = None;
    }
}

fn accent(registry: &Registry, now: u64) -> u32 {
    registry.gui_settings().map_or(0xFF05_8669, |g| g.color.argb(now) | 0xFF00_0000)
}

/// The modules a frame lists, in Vape's order (by name).
fn modules(state: &State, panel: Panel) -> Vec<usize> {
    let search = state.gui.search.to_lowercase();
    let mut out: Vec<usize> = state
        .registry
        .slots
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let c = s.info().category;
            match panel {
                Panel::Category(want) => c == want,
                Panel::Favorites => s.favorite && Category::GUI.contains(&c),
                Panel::Search => {
                    !search.is_empty()
                        && (Category::GUI.contains(&c) || c == Category::Hud)
                        && s.info().name.to_lowercase().contains(&search)
                }
                _ => false,
            }
        })
        .map(|(i, _)| i)
        .collect();
    out.sort_by_key(|i| state.registry.slots[*i].info().name.to_lowercase());
    out
}

/// The values of a slot shown now, with their indices.
fn shown_values(state: &mut State, slot: usize) -> Vec<usize> {
    let module = &mut state.registry.slots[slot].module;
    let ids: Vec<&'static str> = module.values().iter().map(|v| v.meta().id).collect();
    ids.iter().enumerate().filter(|(_, id)| module.value_visible(id)).map(|(i, _)| i).collect()
}

fn widget_height(v: &ValueRef<'_>) -> i32 {
    match v {
        ValueRef::Bool(_) => 30,
        ValueRef::Number(_) | ValueRef::Range(_) | ValueRef::Color(_) | ValueRef::Filter(_) => 50,
        ValueRef::Mode(_) | ValueRef::Text(_) | ValueRef::List(_) => 40,
    }
}

fn settings_height(state: &mut State, slot: usize) -> i32 {
    let shown = shown_values(state, slot);
    let values = state.registry.slots[slot].module.values();
    shown.iter().map(|i| widget_height(&values[*i])).sum()
}

fn module_height(state: &mut State, frame: usize, slot: usize) -> i32 {
    if state.gui.frames[frame].expanded == Some(slot) {
        36 + settings_height(state, slot)
    } else {
        ROW_H
    }
}

/// Where a newly opened frame goes: the first free column, then under the main panel.
fn free_slot(gui: &ClickGui) -> [i32; 2] {
    let spots = [[296, 63], [528, 63], [760, 63], [992, 63], [68, 487], [296, 487], [528, 487], [760, 487]];
    for s in spots {
        if !gui.frames.iter().any(|f| (f.pos[0] - s[0]).abs() < 100 && (f.pos[1] - s[1]).abs() < 100) {
            return s;
        }
    }
    [296 + 16 * gui.frames.len() as i32, 63 + 16 * gui.frames.len() as i32]
}

fn toggle_frame(gui: &mut ClickGui, panel: Panel) {
    if let Some(i) = gui.frames.iter().position(|f| f.panel == panel) {
        gui.frames.remove(i);
        gui.dropdown = None;
    } else {
        let pos = free_slot(gui);
        gui.frames.push(Frame { panel, pos, collapsed: false, scroll: 0, expanded: None });
    }
}

struct Ctx {
    accent: u32,
    now: u64,
    mouse: [i32; 2],
}

pub fn draw(state: &mut State, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    let now = host.millis();
    let draw: &mut dyn DrawContext = &mut *event.draw;
    if state.registry.gui_settings().is_none_or(|g| g.blur.get()) {
        host.apply_screen_blur();
    }
    let size = draw.size();
    let screen = [(size[0] * DESIGN) as i32, (size[1] * DESIGN) as i32];
    state.gui.mouse = design(event.screen.mouse);
    let cx = Ctx { accent: accent(&state.registry, now), now, mouse: state.gui.mouse };
    state.gui.hits.clear();
    let mut p = Painter::default();
    match state.gui.layer {
        Layer::Main => {
            state.frames.editing = false;
            draw_search(&mut p, state, &cx, screen);
            if state.gui.settings_open {
                draw_settings(&mut p, state, &cx);
            } else {
                draw_main(&mut p, state, &cx);
            }
            for fi in 0..state.gui.frames.len() {
                draw_frame(&mut p, state, &cx, fi);
            }
            draw_dropdown(&mut p, state, &cx);
        }
        Layer::Hud => {
            state.frames.editing = true;
            draw_hud_editor(&mut p, state, &cx, screen);
        }
    }
    p.flush(draw);
}

fn hit(gui: &mut ClickGui, r: [i32; 4], t: Target) {
    gui.hits.push((r, t));
}

fn draw_search(p: &mut Painter, state: &mut State, cx: &Ctx, screen: [i32; 2]) {
    let x = screen[0] / 2 - 110;
    let (y, w, h) = (13, 220, 36);
    p.shadow(x, y, w, h);
    p.rrect(x, y, w, h, 4, PANEL, 15);
    p.icon(&ic::HUD_SWITCH, x + 8, y + 11, cx.accent);
    hit(&mut state.gui, [x + 4, y, 34, h], Target::HudSwitch);
    let text = &state.gui.search;
    let end = p.text(r26(), text, (x + 43) as f32, y + 11, TEXT);
    if (cx.now / 530) % 2 == 0 {
        p.fill(end.round() as i32, y + 11, 1, 14, rgb(100, 100, 100));
    }
    p.icon(&ic::SEARCH, x + 195, y + 11, rgb(106, 106, 106));
    hit(&mut state.gui, [x + 38, y, w - 38, h], Target::SearchBox);
}

fn draw_main(p: &mut Painter, state: &mut State, cx: &Ctx) {
    let [x, y] = state.gui.main_pos;
    p.shadow(x, y, FRAME_W, MAIN_H);
    p.rrect(x, y, FRAME_W, MAIN_H, 4, PANEL, 15);
    hit(&mut state.gui, [x, y, FRAME_W, MAIN_H], Target::Block);
    p.icon(&ic::LOGO, x + 12, y + 11, WHITE);
    p.icon(&ic::V4, x + 65, y + 10, cx.accent);
    hit(&mut state.gui, [x, y, 160, HEADER_H], Target::MainHeader);
    p.icon(&ic::GEAR, x + 168, y + 11, rgb(112, 112, 112));
    hit(&mut state.gui, [x + 164, y + 6, 24, 26], Target::Gear);
    p.icon(&ic::SYNC, x + 194, y + 11, rgb(110, 110, 110));
    hit(&mut state.gui, [x + 190, y + 6, 24, 26], Target::Sync);
    let icons = [ic::MAIN_COMBAT, ic::MAIN_RENDER, ic::MAIN_UTILITY, ic::MAIN_WORLD, ic::MAIN_INVENTORY];
    let icon_at = [[15, 13], [16, 14], [16, 14], [16, 14], [16, 12]];
    for (i, c) in Category::GUI.iter().enumerate() {
        let ry = y + HEADER_H + i as i32 * ROW_H;
        let open = state.gui.frames.iter().any(|f| f.panel == Panel::Category(*c));
        let hover = inside([x, ry, FRAME_W, ROW_H], cx.mouse);
        p.fill(x, ry, FRAME_W, ROW_H + 1, if open || hover { SELECTED } else { ROW });
        let (ic_col, text_col) = if open { (cx.accent, cx.accent) } else { (rgb(141, 141, 141), TEXT_MAIN) };
        p.icon(&icons[i], x + icon_at[i][0], ry + icon_at[i][1], ic_col);
        p.text(r26(), c.name(), (x + 39) as f32 + 0.5, ry + 12, text_col);
        p.icon(&ic::CHEVRON, x + if open { 206 } else { 200 }, ry + 17, CHEVRON);
        hit(&mut state.gui, [x, ry, FRAME_W, ROW_H], Target::MainRow(i));
    }
    // MISC
    let my = y + HEADER_H + 5 * ROW_H + 1;
    p.text(font::regular(18), "MISC", (x + 15) as f32, my + 4, MISC);
    p.fill(x, my + 19, FRAME_W, 1, SELECTED);
    let profile = state.profile.clone();
    for (i, panel) in [Panel::Friends, Panel::Profiles, Panel::Macros].into_iter().enumerate() {
        let ry = my + 20 + i as i32 * ROW_H;
        let open = state.gui.frames.iter().any(|f| f.panel == panel);
        let hover = inside([x, ry, FRAME_W, ROW_H], cx.mouse);
        p.fill(x, ry, FRAME_W, ROW_H, if open || hover { SELECTED } else { ROW });
        p.text(r26(), panel.title(), (x + 16) as f32, ry + 12, if open { brighten(cx.accent) } else { rgb(145, 145, 145) });
        if panel == Panel::Profiles {
            let b = font::bold(22);
            let w = (b.width(&profile).ceil() as i32 + 16).max(40);
            p.rrect(x + 184 - w, ry + 6, w, 25, 3, PILL, 15);
            p.text(b, &profile, (x + 192 - w) as f32, ry + 14, rgb(106, 104, 106));
        }
        p.icon(&ic::CHEVRON, x + 200, ry + 17, CHEVRON);
        hit(&mut state.gui, [x, ry, FRAME_W, ROW_H], Target::Misc(panel));
    }
    let fy = my + 20 + 3 * ROW_H;
    p.fill(x, fy, FRAME_W, 1, SELECTED);
    p.fill(x, fy + 1, FRAME_W, 36, ROW);
    p.icon(&ic::USER, x + 13, fy + 14, rgb(100, 100, 100));
    let fav_open = state.gui.frames.iter().any(|f| f.panel == Panel::Favorites);
    p.icon(&ic::FAVORITES, x + 162, fy + 12, if fav_open { cx.accent } else { rgb(115, 115, 115) });
    hit(&mut state.gui, [x + 156, fy + 1, 26, 36], Target::Favorites);
    p.icon(&ic::OVERLAYS, x + 192, fy + 13, rgb(112, 112, 112));
}

/// The accent as Vape draws text in it: a little lighter.
fn brighten(argb: u32) -> u32 {
    let ch = |s: u32| -> u32 {
        let c = (argb >> s) & 0xFF;
        (c + (255 - c) * 11 / 100).min(255)
    };
    0xFF00_0000 | ch(16) << 16 | ch(8) << 8 | ch(0)
}

/// The settings panel the gear opens, in place of the main panel.
fn draw_settings(p: &mut Painter, state: &mut State, cx: &Ctx) {
    let [x, y] = state.gui.main_pos;
    let Some(si) = state.registry.slots.iter().position(|s| s.module.as_gui_settings().is_some()) else {
        state.gui.settings_open = false;
        return;
    };
    let body = settings_height(state, si) + ROW_H + 12;
    let h = HEADER_H + body;
    p.shadow(x, y, FRAME_W, h);
    p.rrect(x, y, FRAME_W, h, 4, PANEL, 15);
    hit(&mut state.gui, [x, y, FRAME_W, h], Target::Block);
    p.rrect(x + 12, y + 13, 12, 12, 6, rgb(70, 70, 70), 15);
    p.icon(&ic::CHEVRON, x + 16, y + 15, rgb(20, 20, 20));
    p.text(r26(), "Settings", (x + 36) as f32, y + 12, TITLE);
    p.text(r26(), "x", (x + 198) as f32, y + 11, DIM);
    hit(&mut state.gui, [x, y, FRAME_W, HEADER_H], Target::SettingsBack);
    p.fill(x, y + HEADER_H, FRAME_W, 1, SELECTED);
    let mut wy = y + HEADER_H + 4;
    for vi in shown_values(state, si) {
        wy += draw_widget(p, state, cx, si, vi, x, wy, [x, y, FRAME_W, h]);
    }
    let bind = state.registry.slots[si].bind.label();
    p.text(r26(), "Rebind GUI", (x + 10) as f32, wy + 12, VALUE_TEXT);
    let label = if state.gui.binding == Some(si) { "...".to_owned() } else if bind.is_empty() { "None".into() } else { format!("Key {bind}") };
    let f = font::regular(20);
    let w = f.width(&label).ceil() as i32 + 12;
    p.rrect(x + 210 - w, wy + 8, w, 21, 3, PILL, 15);
    p.text(f, &label, (x + 216 - w) as f32, wy + 14, DIM);
    hit(&mut state.gui, [x, wy, FRAME_W, ROW_H], Target::Rebind);
}

fn draw_frame(p: &mut Painter, state: &mut State, cx: &Ctx, fi: usize) {
    let (panel, [x, y], collapsed, scroll) = {
        let f = &state.gui.frames[fi];
        (f.panel, f.pos, f.collapsed, f.scroll)
    };
    // Content height first.
    let list: Vec<usize> = modules(state, panel);
    let extra: Vec<String> = match panel {
        Panel::Friends => state.social.friends.iter().map(|f| f.name.clone()).collect(),
        Panel::Profiles => vec![state.profile.clone()],
        Panel::Macros => Vec::new(),
        _ => Vec::new(),
    };
    let mut content = 0;
    for si in &list {
        content += module_height(state, fi, *si);
    }
    content += extra.len() as i32 * ROW_H;
    if matches!(panel, Panel::Macros | Panel::Friends) && extra.is_empty() {
        content += ROW_H;
    }
    let visible = if collapsed { 0 } else { content.min(LIST_MAX) };
    let scroll = scroll.clamp(0, (content - visible).max(0));
    state.gui.frames[fi].scroll = scroll;
    let h = HEADER_H + visible + if collapsed { 0 } else { 6 };
    p.shadow(x, y, FRAME_W, h);
    p.rrect(x, y, FRAME_W, h, 4, ROW, 15);
    hit(&mut state.gui, [x, y, FRAME_W, h], Target::Block);
    // Header.
    let head_icon = match panel {
        Panel::Category(Category::Combat) => Some(ic::HEAD_COMBAT),
        Panel::Category(Category::Render) => Some(ic::HEAD_RENDER),
        Panel::Category(Category::Utility) => Some(ic::HEAD_UTILITY),
        Panel::Category(Category::World) => Some(ic::HEAD_WORLD),
        Panel::Category(Category::Inventory) => Some(ic::HEAD_INVENTORY),
        _ => None,
    };
    let title_x = if let Some(icon) = head_icon {
        p.icon(&icon, x + 12, y + 14, rgb(197, 197, 197));
        x + 33
    } else {
        x + 12
    };
    p.text(r26(), panel.title(), title_x as f32, y + 13, TITLE);
    p.icon(&ic::COLLAPSE, x + 200, y + 16, DIM);
    hit(&mut state.gui, [x, y, FRAME_W - 30, HEADER_H], Target::Header(fi));
    hit(&mut state.gui, [x + FRAME_W - 30, y, 30, HEADER_H], Target::Collapse(fi));
    if collapsed {
        return;
    }
    let area = [x, y + HEADER_H, FRAME_W, visible];
    p.clip(area[0], area[1], area[2], area[3]);
    let mut ry = y + HEADER_H - scroll;
    let expanded = state.gui.frames[fi].expanded;
    for si in list {
        let rh = module_height(state, fi, si);
        if ry + rh > area[1] && ry < area[1] + area[3] {
            draw_module(p, state, cx, fi, si, x, ry, expanded == Some(si), area);
        }
        ry += rh;
    }
    for name in &extra {
        p.text(r26(), name, (x + 12) as f32, ry + 12, TEXT);
        ry += ROW_H;
    }
    if extra.is_empty() && matches!(panel, Panel::Macros | Panel::Friends) {
        let empty = if panel == Panel::Macros { "No macros" } else { "No friends" };
        p.text(r26(), empty, (x + 12) as f32, ry + 12, DIM);
    }
    if content > visible && inside([x, y, FRAME_W, h], cx.mouse) {
        let bar = (visible * visible / content).max(20);
        let by = area[1] + (visible - bar) * scroll / (content - visible).max(1);
        p.fill(x + 215, by, 3, bar, alpha(rgb(110, 110, 110), 0.15));
    }
    p.unclip();
}

/// Records a hit cut to the visible list `area`.
fn hit_in(gui: &mut ClickGui, r: [i32; 4], area: [i32; 4], t: Target) {
    let x0 = r[0].max(area[0]);
    let y0 = r[1].max(area[1]);
    let x1 = (r[0] + r[2]).min(area[0] + area[2]);
    let y1 = (r[1] + r[3]).min(area[1] + area[3]);
    if x1 > x0 && y1 > y0 {
        gui.hits.push(([x0, y0, x1 - x0, y1 - y0], t));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_module(p: &mut Painter, state: &mut State, cx: &Ctx, fi: usize, si: usize, x: i32, y: i32, expanded: bool, area: [i32; 4]) {
    let (enabled, favorite, name, bind) = {
        let s = &state.registry.slots[si];
        (s.enabled, s.favorite, s.info().name, s.bind.label())
    };
    let head = if expanded { 36 } else { ROW_H };
    let hover = inside([x, y, FRAME_W, head], cx.mouse) && inside(area, cx.mouse);
    if enabled {
        p.fill(x, y, FRAME_W, head, cx.accent);
    } else if hover || expanded {
        p.fill(x, y, FRAME_W, head, SELECTED);
    }
    let ty = if expanded { y + 8 } else { y + 12 };
    let label = if state.gui.binding == Some(si) { "Press a key..." } else { name };
    p.text(r26(), label, (x + 12) as f32, ty, if enabled { WHITE } else if expanded { rgb(200, 200, 200) } else { TEXT });
    hit_in(&mut state.gui, [x, y, FRAME_W - 30, head], area, Target::Module(fi, si));
    if expanded {
        p.icon(&ic::STAR, x + 138, y + 8, if favorite { STAR } else { DIM });
        hit_in(&mut state.gui, [x + 134, y, 24, head], area, Target::Star(si));
    }
    if expanded || hover || !bind.is_empty() {
        let (bx, by) = (x + 164, if expanded { y + 5 } else { y + 10 });
        if bind.is_empty() {
            if expanded || hover {
                p.rrect(bx, by, 20, 20, 3, if enabled { alpha(WHITE, 0.2) } else { BIND_BG }, 15);
                bind_glyph(p, bx, by, if enabled { WHITE } else { rgb(88, 87, 88) });
                hit_in(&mut state.gui, [bx, by, 20, 20], area, Target::Bind(si));
            }
        } else {
            let f = font::regular(18);
            let w = f.width(&bind).ceil() as i32 + 10;
            let bx = bx + 20 - w;
            p.rrect(bx, by, w, 20, 3, if enabled { alpha(WHITE, 0.2) } else { BIND_BG }, 15);
            p.text(f, &bind, (bx + 5) as f32, by + 6, if enabled { WHITE } else { DIM });
            hit_in(&mut state.gui, [bx, by, w, 20], area, Target::Bind(si));
        }
    }
    p.icon(&ic::DOTS, x + 199, ty, if enabled { WHITE } else { DIM });
    hit_in(&mut state.gui, [x + FRAME_W - 30, y, 30, head], area, Target::Dots(fi, si));
    if !expanded {
        return;
    }
    let total = settings_height(state, si);
    p.fill(x, y + head, FRAME_W, total, PANEL);
    let mut wy = y + head;
    for vi in shown_values(state, si) {
        wy += draw_widget(p, state, cx, si, vi, x, wy, area);
    }
}

/// Vape's bind icon, in the empty bind box.
fn bind_glyph(p: &mut Painter, bx: i32, by: i32, c: u32) {
    p.icon(&ic::BIND, bx + 5, by + 5, c);
}

/// Draws one value's widget at `(x, y)` in a 220 wide panel; returns its height.
#[allow(clippy::too_many_arguments)]
fn draw_widget(p: &mut Painter, state: &mut State, cx: &Ctx, si: usize, vi: usize, x: i32, y: i32, area: [i32; 4]) -> i32 {
    let editing = state.gui.editing.as_ref().filter(|(s, v, _)| *s == si && *v == vi).map(|(_, _, t)| t.clone());
    let mut values = state.registry.slots[si].module.values();
    let v = &mut values[vi];
    let h = widget_height(v);
    let name = v.meta().name;
    let target = Target::Value(si, vi);
    let mut hits: Vec<([i32; 4], Target)> = Vec::new();
    match v {
        ValueRef::Bool(b) => {
            p.text(r26(), name, (x + 10) as f32, y + 7, VALUE_TEXT);
            toggle(p, x + 189, y + 9, b.value, cx.accent);
            hits.push(([x, y, FRAME_W, h], target));
        }
        ValueRef::Number(n) => {
            let f = font::regular(22);
            p.text(f, name, (x + 10) as f32, y + 10, SLIDER_TEXT);
            let s = crate::core::value::num_text(n.value);
            p.text(f, &s, (x + 210) as f32 - f.width(&s), y + 10, SLIDER_TEXT);
            let t = ((n.value - n.min) / (n.max - n.min).max(f64::EPSILON)).clamp(0.0, 1.0) as f32;
            slider(p, x, y, &[t], cx.accent);
            hits.push(([x, y + 26, FRAME_W, 24], target));
        }
        ValueRef::Range(r) => {
            let f = font::regular(22);
            p.text(f, name, (x + 10) as f32, y + 10, SLIDER_TEXT);
            let s = format!("{}  -  {}", crate::core::value::num_text(r.low), crate::core::value::num_text(r.high));
            p.text(f, &s, (x + 210) as f32 - f.width(&s), y + 10, SLIDER_TEXT);
            let span = (r.max - r.min).max(f64::EPSILON);
            let a = ((r.low - r.min) / span).clamp(0.0, 1.0) as f32;
            let b = ((r.high - r.min) / span).clamp(0.0, 1.0) as f32;
            slider(p, x, y, &[a, b], cx.accent);
            hits.push(([x, y + 26, FRAME_W, 24], target));
        }
        ValueRef::Color(c) => {
            let f = font::regular(22);
            p.text(f, name, (x + 10) as f32, y + 10, SLIDER_TEXT);
            let col = c.argb(cx.now) | 0xFF00_0000;
            p.rrect(x + 186, y + 8, 24, 12, 3, col, 15);
            if c.rainbow {
                p.text(font::regular(18), "Rainbow", (x + 132) as f32, y + 10, DIM);
            }
            // Hue track.
            for i in 0..196 {
                let hue = i as f32 / 196.0;
                p.fill(x + 11 + i, y + 38, 1, 3, crate::modules::render::entity_kit::hsb_argb(hue, 1.0, 1.0) | 0xFF00_0000);
            }
            let kx = x + 11 + (c.hue * 196.0) as i32;
            p.rrect(kx - 9, y + 30, 18, 18, 9, PANEL, 15);
            p.rrect(kx - 7, y + 32, 14, 14, 7, col, 15);
            hits.push(([x, y, FRAME_W, h], target));
        }
        ValueRef::Mode(m) => {
            dropdown_box(p, x + 10, y + 6, 198, 29);
            let s = format!("{name} - {}", m.get());
            p.text_fit(font::regular(24), &s, (x + 20) as f32, y + 14, 160.0, VALUE_TEXT);
            p.icon(&ic::DROPDOWN, x + 190, y + 20, rgb(104, 104, 104));
            hits.push(([x + 10, y + 6, 198, 29], target));
        }
        ValueRef::Filter(fv) => {
            dropdown_box(p, x + 10, y + 4, 200, 40);
            let targets: Vec<&str> = FILTER_LABELS[..4].iter().zip(&fv.flags[..4]).filter(|(_, on)| **on).map(|(l, _)| *l).collect();
            let ignores: Vec<&str> = FILTER_LABELS[4..]
                .iter()
                .zip(&fv.flags[4..])
                .filter(|(_, on)| **on)
                .map(|(l, _)| l.trim_start_matches("Ignore ").trim_start_matches("behind ").trim())
                .collect();
            let t = format!("Target: {}", if targets.is_empty() { "None".into() } else { targets.join(", ") });
            p.text_fit(font::regular(24), &t, (x + 16) as f32, y + 10, 186.0, VALUE_TEXT);
            let i = format!("Ignore {}", if ignores.is_empty() { "none".into() } else { ignores.join(", ").to_lowercase() });
            p.text_fit(font::regular(18), &i, (x + 16) as f32, y + 27, 186.0, rgb(138, 138, 138));
            hits.push(([x + 10, y + 4, 200, 40], target));
        }
        ValueRef::Text(t) => {
            dropdown_box(p, x + 10, y + 6, 198, 29);
            let shown = editing.clone().unwrap_or_else(|| t.value.clone());
            let s = format!("{name}: {shown}");
            p.text_fit(font::regular(24), &s, (x + 20) as f32, y + 14, 176.0, VALUE_TEXT);
            hits.push(([x + 10, y + 6, 198, 29], target));
        }
        ValueRef::List(l) => {
            dropdown_box(p, x + 10, y + 6, 198, 29);
            let items: Vec<&str> = l.items.iter().map(|i| i.text.as_str()).collect();
            let s = match &editing {
                Some(e) => format!("Add: {e}"),
                None => format!("{name}: {}", if items.is_empty() { "none".into() } else { items.join(", ") }),
            };
            p.text_fit(font::regular(24), &s, (x + 20) as f32, y + 14, 176.0, VALUE_TEXT);
            hits.push(([x + 10, y + 6, 198, 29], target));
        }
    }
    drop(values);
    for (r, t) in hits {
        hit_in(&mut state.gui, r, area, t);
    }
    h
}

fn toggle(p: &mut Painter, x: i32, y: i32, on: bool, accent: u32) {
    p.rrect(x, y, 23, 12, 6, if on { accent } else { TOGGLE_OFF }, 15);
    let kx = if on { x + 13 } else { x + 3 };
    p.rrect(kx, y + 2, 8, 8, 4, ROW, 15);
}

/// A slider's track runs 198 px from `x + 11`; a knob's centre moves over the 183 px inside it.
const TRACK_W: i32 = 198;
const KNOB_RUN: f32 = 183.0;

fn knob_left(x0: i32, t: f32) -> i32 {
    (x0 as f32 + 1.0 + t * KNOB_RUN).floor() as i32
}

/// The fraction of a slider at pointer x `px`, for a track starting at `x0`.
fn slider_t(x0: i32, px: i32) -> f64 {
    f64::from(((px - x0 - 7) as f32 / KNOB_RUN).clamp(0.0, 1.0))
}

/// A slider track at `y + 38` with one knob (a number) or two (a range) at fractions `t`.
fn slider(p: &mut Painter, x: i32, y: i32, t: &[f32], accent: u32) {
    let (x0, ty) = (x + 11, y + 38);
    let end = x0 + TRACK_W;
    let pos: Vec<i32> = t.iter().map(|t| knob_left(x0, *t)).collect();
    match pos.as_slice() {
        [k] => {
            p.fill(x0, ty, (k - 2 - x0).max(0), 3, accent);
            p.fill(k + 17, ty, (end - k - 17).max(0), 3, TRACK);
            p.rrect(*k, ty - 6, 14, 14, 7, accent, 15);
        }
        [a, b] => {
            p.fill(x0, ty, (a + 3 - x0).max(0), 3, TRACK);
            p.fill(a + 11, ty, (b - a - 8).max(0), 3, accent);
            p.fill(b + 11, ty, (end - b - 11).max(0), 3, TRACK);
            p.rrect(a + 3, ty - 6, 8, 14, 2, accent, 15);
            p.rrect(b + 3, ty - 6, 8, 14, 2, accent, 15);
        }
        _ => {}
    }
}

fn dropdown_box(p: &mut Painter, x: i32, y: i32, w: i32, h: i32) {
    p.rrect(x, y, w, h, 3, BORDER, 15);
    p.rrect(x + 1, y + 1, w - 2, h - 2, 2, ROW, 15);
}

/// An open mode list or target filter, over everything.
fn draw_dropdown(p: &mut Painter, state: &mut State, cx: &Ctx) {
    let Some((si, vi)) = state.gui.dropdown else { return };
    let Some(r) = state.gui.hits.iter().rev().find(|(_, t)| matches!(t, Target::Value(s, v) if *s == si && *v == vi)).map(|(r, _)| *r) else {
        return;
    };
    let mut values = state.registry.slots[si].module.values();
    let entries: Vec<(String, bool)> = match values.get_mut(vi) {
        Some(ValueRef::Mode(m)) => m.options.iter().enumerate().map(|(i, o)| (o.to_string(), i == m.index)).collect(),
        Some(ValueRef::Filter(f)) => FILTER_LABELS.iter().zip(f.flags).map(|(l, on)| (l.to_string(), on)).collect(),
        _ => Vec::new(),
    };
    let filter = matches!(values.get(vi), Some(ValueRef::Filter(_)));
    drop(values);
    let (x, y, w) = (r[0], r[1] + r[3] + 2, r[2]);
    let h = entries.len() as i32 * 28 + 6;
    p.shadow(x, y, w, h);
    dropdown_box(p, x, y, w, h);
    let mut hits = Vec::new();
    for (i, (label, on)) in entries.iter().enumerate() {
        let ey = y + 3 + i as i32 * 28;
        if inside([x, ey, w, 28], cx.mouse) {
            p.fill(x + 1, ey, w - 2, 28, SELECTED);
        }
        let col = if *on && !filter { cx.accent } else { VALUE_TEXT };
        p.text(font::regular(24), label, (x + 10) as f32, ey + 8, col);
        if filter {
            toggle(p, x + w - 33, ey + 8, *on, cx.accent);
        }
        hits.push(([x, ey, w, 28], Target::Option(si, vi, i)));
    }
    state.gui.hits.push(([x, y, w, h], Target::Block));
    state.gui.hits.extend(hits);
}

// The HUD editor: cards of HUD modules by group.
const HUD_TABS: [&str; 4] = ["FAVORITE", "ALL", "HUD", "GAME"];
/// Vape's HUD group of each HUD module ("HUD" overlays; the rest are game tweaks).
const HUD_OVERLAYS: [&str; 10] = [
    "Armor Status", "Clock", "Compass", "Cooldown", "Coords", "FPS", "Keystrokes", "Potion Status", "Reach Display", "Scoreboard",
];

fn hud_modules(state: &State, tab: usize) -> Vec<usize> {
    let out: Vec<usize> = state
        .registry
        .slots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.info().category == Category::Hud)
        .filter(|(_, s)| {
            let overlay = HUD_OVERLAYS.contains(&s.info().name);
            match tab {
                0 => s.favorite,
                2 => overlay,
                3 => !overlay,
                _ => true,
            }
        })
        .filter(|(_, s)| state.gui.search.is_empty() || s.info().name.to_lowercase().contains(&state.gui.search.to_lowercase()))
        .map(|(i, _)| i)
        .collect();
    out
}

/// A HUD module's card icon.
fn card_icon(name: &str) -> Option<font::Icon> {
    Some(match name {
        "Freelook" => ic::CARD_FREELOOK,
        "NoClickDelay" => ic::CARD_NO_CLICK_DELAY,
        "Keystrokes" => ic::CARD_KEYSTROKES,
        "Clock" => ic::CARD_CLOCK,
        "Potion Status" => ic::CARD_POTIONS,
        "NoJumpDelay" => ic::CARD_NO_JUMP_DELAY,
        "Armor Status" => ic::CARD_ARMOR,
        "Compass" => ic::CARD_COMPASS,
        "Weather" => ic::CARD_WEATHER,
        "Blockhit Animation" => ic::CARD_ANIMATIONS,
        "Clear Water" => ic::CARD_CLEAR_WATER,
        "Time Changer" => ic::CARD_TIME,
        "NoHurtCam" => ic::CARD_CAMERA,
        "Coords" => ic::CARD_COORDS,
        "FPS" => ic::CARD_FPS,
        "Reach Display" => ic::CARD_REACH,
        "Block Overlay" => ic::CARD_BLOCK_OVERLAY,
        "Hit Color" => ic::CARD_HIT_COLOR,
        "Scoreboard" => ic::CARD_SCOREBOARD,
        "Inventory Blur" => ic::CARD_INVENTORY_BLUR,
        "Cooldown" => ic::CARD_COOLDOWNS,
        "Toggle Sprint" => ic::CARD_SPRINT,
        _ => return None,
    })
}

fn draw_hud_editor(p: &mut Painter, state: &mut State, cx: &Ctx, screen: [i32; 2]) {
    // The way back: the switch button at the top.
    let bx = screen[0] / 2 - 22;
    p.shadow(bx, 13, 44, 36);
    p.rrect(bx, 13, 44, 36, 4, PANEL, 15);
    p.icon(&ic::HUD_SWITCH, bx + 7, 23, cx.accent);
    hit(&mut state.gui, [bx, 13, 44, 36], Target::HudSwitch);
    let (w, h) = (700, 380);
    let (x, y) = (screen[0] / 2 - w / 2, screen[1] / 2 - h / 2 + 3);
    p.shadow(x, y, w, h);
    p.rrect(x, y, w, h, 4, ROW, 15);
    hit(&mut state.gui, [x, y, w, h], Target::Block);
    for sq in [[0, 0], [9, 0], [0, 9]] {
        p.rrect(x + 18 + sq[0], y + 11 + sq[1], 7, 7, 1, rgb(209, 209, 209), 15);
    }
    p.icon(&ic::HUD_GEAR, x + 629, y + 11, rgb(115, 115, 115));
    p.icon(&ic::HUD_MIN, x + 669, y + 11, rgb(53, 53, 53));
    let tab_font = font::bold(22);
    for (i, t) in HUD_TABS.iter().enumerate() {
        let tx = (x + [25, 114, 169, 229][i]) as f32;
        let col = if i == state.gui.hud_tab { rgb(235, 235, 235) } else { rgb(150, 150, 150) };
        let end = p.text(tab_font, t, tx, y + 55, col);
        if i == state.gui.hud_tab {
            let mut dx = tx as i32;
            while dx < end as i32 {
                p.fill(dx, y + 67, 2, 1, col);
                dx += 3;
            }
        }
        hit(&mut state.gui, [tx as i32 - 4, y + 46, (end - tx) as i32 + 8, 24], Target::HudTab(i));
    }
    p.rrect(x + 447, y + 43, 241, 27, 3, PANEL, 15);
    let shown = if state.gui.search.is_empty() { "Search mods".to_owned() } else { state.gui.search.clone() };
    p.text(font::regular(24), &shown, (x + 456) as f32, y + 50, if state.gui.search.is_empty() { rgb(190, 190, 190) } else { TITLE });
    p.icon(&ic::SEARCH, x + 663, y + 50, rgb(100, 100, 100));
    let area = [x + 14, y + 77, w - 28, h - 77];
    let list = hud_modules(state, state.gui.hud_tab);
    let rows = (list.len() as i32 + 3) / 4;
    let content = rows * 120;
    state.gui.hud_scroll = state.gui.hud_scroll.clamp(0, (content - area[3]).max(0));
    p.clip(area[0], area[1], area[2], area[3]);
    for (n, si) in list.iter().enumerate() {
        let (cxp, cyp) = (area[0] + (n as i32 % 4) * 169, area[1] + (n as i32 / 4) * 120 - state.gui.hud_scroll);
        let (enabled, name) = {
            let s = &state.registry.slots[*si];
            (s.enabled, s.info().name)
        };
        let hover = inside([cxp, cyp, 163, 113], cx.mouse);
        p.fill(cxp, cyp, 163, 113, if hover { rgb(36, 35, 36) } else { SELECTED });
        if let Some(icon) = card_icon(name) {
            p.icon(&icon, cxp + 21 - icon.w / 2, cyp + 20 - icon.h / 2, rgb(120, 120, 120));
        }
        p.text(font::bold(26), name, (cxp + 16) as f32, cyp + 84, if enabled { rgb(200, 200, 200) } else { rgb(120, 120, 120) });
        toggle(p, cxp + 105, cyp + 14, enabled, cx.accent);
        p.icon(&ic::CARD_DOTS, cxp + 142, cyp + 14, rgb(110, 110, 110));
        hit_in(&mut state.gui, [cxp, cyp, 135, 113], area, Target::HudToggle(*si));
        hit_in(&mut state.gui, [cxp + 135, cyp, 28, 40], area, Target::HudDots(*si));
    }
    p.unclip();
    // A module's settings beside the editor.
    if let Some(si) = state.gui.hud_config {
        let sh = settings_height(state, si);
        let (fx, fy) = (x + w + 12, y);
        let fh = HEADER_H + sh + 6;
        p.shadow(fx, fy, FRAME_W, fh);
        p.rrect(fx, fy, FRAME_W, fh, 4, PANEL, 15);
        hit(&mut state.gui, [fx, fy, FRAME_W, fh], Target::Block);
        let name = state.registry.slots[si].info().name;
        p.text(r26(), name, (fx + 12) as f32, fy + 13, TITLE);
        p.fill(fx, fy + HEADER_H, FRAME_W, 1, SELECTED);
        let mut wy = fy + HEADER_H;
        let full = [fx, fy, FRAME_W, fh];
        for vi in shown_values(state, si) {
            wy += draw_widget(p, state, cx, si, vi, fx, wy, full);
        }
        if sh == 0 {
            p.text(r26(), "No settings", (fx + 12) as f32, wy + 4, DIM);
        }
    }
    draw_dropdown(p, state, cx);
}

fn hit_at(state: &State, at: [i32; 2]) -> Option<Target> {
    state.gui.hits.iter().rev().find(|(r, _)| inside(*r, at)).map(|(_, t)| *t)
}

pub fn mouse_pressed(state: &mut State, host: &dyn ClientHost, at: [f32; 2], button: i32) -> Flow {
    let pt = design(at);
    let now = host.millis();
    let target = hit_at(state, pt);
    // A click anywhere else closes an open dropdown and ends text entry.
    if state.gui.dropdown.is_some() && !matches!(target, Some(Target::Option(..)) | Some(Target::Block)) {
        state.gui.dropdown = None;
        if !matches!(target, Some(Target::Value(..))) {
            return Flow::Cancel;
        }
    }
    if !matches!(target, Some(Target::Value(..))) {
        commit_edit(state);
    }
    let Some(target) = target else {
        if state.gui.layer == Layer::Hud && button == 0 {
            let frame = state.frames.drawn.iter().rev().find(|(_, r)| at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]).copied();
            if let Some((id, r)) = frame {
                state.gui.drag = Some(Drag::HudFrame { id, grab: [at[0] - r[0], at[1] - r[1]] });
            }
        }
        state.gui.hud_config = None;
        return Flow::Cancel;
    };
    let shift = host.modifiers().shift();
    let gui = &mut state.gui;
    match target {
        Target::Block => {}
        Target::MainHeader => {
            if button == 0 {
                gui.drag = Some(Drag::Main { grab: [pt[0] - gui.main_pos[0], pt[1] - gui.main_pos[1]] });
            }
        }
        Target::MainRow(i) => toggle_frame(gui, Panel::Category(Category::GUI[i])),
        Target::Misc(panel) => toggle_frame(gui, panel),
        Target::Favorites => toggle_frame(gui, Panel::Favorites),
        Target::Gear => gui.settings_open = true,
        Target::SettingsBack => gui.settings_open = false,
        Target::Sync => {
            state.dirty_since.get_or_insert(now);
        }
        Target::Rebind => {
            gui.binding = state.registry.slots.iter().position(|s| s.module.as_gui_settings().is_some());
        }
        Target::HudSwitch => {
            gui.search.clear();
            gui.frames.retain(|f| f.panel != Panel::Search);
            gui.layer = if gui.layer == Layer::Main { Layer::Hud } else { Layer::Main };
            gui.dropdown = None;
            gui.hud_config = None;
        }
        Target::SearchBox => {}
        Target::Header(fi) => {
            if button == 1 {
                gui.frames[fi].collapsed = !gui.frames[fi].collapsed;
            } else if button == 0 {
                let pos = gui.frames[fi].pos;
                // Bring it to the front.
                let f = gui.frames.remove(fi);
                gui.frames.push(f);
                let last = gui.frames.len() - 1;
                gui.drag = Some(Drag::Frame { frame: last, grab: [pt[0] - pos[0], pt[1] - pos[1]] });
            }
        }
        Target::Collapse(fi) => gui.frames[fi].collapsed = !gui.frames[fi].collapsed,
        Target::Module(fi, si) => match button {
            0 if shift => gui.binding = Some(si),
            0 => {
                let (registry, mut c) = state.cx(now);
                let slot = &mut registry.slots[si];
                let on = !slot.enabled;
                Registry::set_enabled(slot, on, host, &mut c);
            }
            1 => expand(gui, fi, si),
            2 => gui.binding = Some(si),
            _ => {}
        },
        Target::Dots(fi, si) => expand(gui, fi, si),
        Target::Star(si) => {
            let s = &mut state.registry.slots[si];
            s.favorite = !s.favorite;
        }
        Target::Bind(si) => {
            if button == 1 {
                state.registry.slots[si].bind.keys.clear();
            } else {
                gui.binding = Some(si);
            }
        }
        Target::Value(si, vi) => press_value(state, si, vi, pt, button),
        Target::Option(si, vi, i) => {
            let mut values = state.registry.slots[si].module.values();
            match values.get_mut(vi) {
                Some(ValueRef::Mode(m)) => {
                    m.index = i.min(m.options.len().saturating_sub(1));
                    drop(values);
                    state.gui.dropdown = None;
                }
                Some(ValueRef::Filter(f)) => {
                    if let Some(flag) = f.flags.get_mut(i) {
                        *flag = !*flag;
                    }
                }
                _ => {}
            }
        }
        Target::HudTab(i) => {
            gui.hud_tab = i;
            gui.hud_scroll = 0;
        }
        Target::HudToggle(si) => {
            let (registry, mut c) = state.cx(now);
            let slot = &mut registry.slots[si];
            let on = !slot.enabled;
            Registry::set_enabled(slot, on, host, &mut c);
        }
        Target::HudDots(si) => {
            gui.hud_config = if gui.hud_config == Some(si) { None } else { Some(si) };
            gui.dropdown = None;
        }
    }
    state.dirty_since.get_or_insert(now);
    Flow::Cancel
}

fn expand(gui: &mut ClickGui, fi: usize, si: usize) {
    let f = &mut gui.frames[fi];
    f.expanded = if f.expanded == Some(si) { None } else { Some(si) };
    gui.dropdown = None;
}

fn press_value(state: &mut State, si: usize, vi: usize, pt: [i32; 2], button: i32) {
    let rect = state.gui.hits.iter().rev().find(|(_, t)| matches!(t, Target::Value(a, b) if *a == si && *b == vi)).map(|(r, _)| *r);
    let mut values = state.registry.slots[si].module.values();
    let Some(v) = values.get_mut(vi) else { return };
    match v {
        ValueRef::Bool(b) => b.value = !b.value,
        ValueRef::Mode(_) | ValueRef::Filter(_) => {
            if button == 1 {
                if let ValueRef::Mode(m) = v {
                    m.cycle(true);
                }
            } else {
                drop(values);
                state.gui.dropdown = if state.gui.dropdown == Some((si, vi)) { None } else { Some((si, vi)) };
            }
        }
        ValueRef::Color(c) if button == 1 => c.rainbow = !c.rainbow,
        ValueRef::Text(t) => {
            let text = t.value.clone();
            drop(values);
            state.gui.editing = Some((si, vi, text));
        }
        ValueRef::List(l) => {
            if button == 1 {
                l.items.pop();
            } else {
                drop(values);
                state.gui.editing = Some((si, vi, String::new()));
            }
        }
        ValueRef::Number(_) | ValueRef::Range(_) | ValueRef::Color(_) => {
            let Some(r) = rect else { return };
            let x0 = r[0] + 11;
            let high = if let ValueRef::Range(rv) = v {
                let t = slider_t(x0, pt[0]) * (rv.max - rv.min) + rv.min;
                Some((t - rv.high).abs() < (t - rv.low).abs())
            } else {
                None
            };
            drop(values);
            state.gui.drag = Some(Drag::Slider { slot: si, value: vi, x0, high });
            slide(state, pt);
        }
    }
}

fn commit_edit(state: &mut State) {
    let Some((si, vi, text)) = state.gui.editing.take() else { return };
    let mut values = state.registry.slots[si].module.values();
    match values.get_mut(vi) {
        Some(ValueRef::Text(t)) => t.value = text,
        Some(ValueRef::List(l)) => {
            let text = text.trim();
            if !text.is_empty() && !l.contains(text) {
                l.items.push(crate::core::value::ListEntry { text: text.to_owned(), enabled: true });
            }
        }
        _ => {}
    }
}

fn slide(state: &mut State, at: [i32; 2]) {
    let Some(Drag::Slider { slot, value, x0, high, .. }) = state.gui.drag else { return };
    let t = slider_t(x0, at[0]);
    let mut values = state.registry.slots[slot].module.values();
    match values.get_mut(value) {
        Some(ValueRef::Number(n)) => n.set(n.min + (n.max - n.min) * t),
        Some(ValueRef::Range(r)) => {
            let v = r.min + (r.max - r.min) * t;
            if high == Some(true) {
                r.set(r.low, v.max(r.low));
            } else {
                r.set(v.min(r.high), r.high);
            }
        }
        Some(ValueRef::Color(c)) => c.hue = t as f32,
        _ => {}
    }
}

pub fn mouse_released(state: &mut State, _button: i32) -> Flow {
    if state.gui.drag.take().is_some() { Flow::Cancel } else { Flow::Continue }
}

pub fn mouse_dragged(state: &mut State, at: [f32; 2]) -> Flow {
    let pt = design(at);
    match state.gui.drag {
        Some(Drag::Frame { frame, grab }) => {
            if let Some(f) = state.gui.frames.get_mut(frame) {
                f.pos = [pt[0] - grab[0], pt[1] - grab[1]];
            }
            Flow::Cancel
        }
        Some(Drag::Main { grab }) => {
            state.gui.main_pos = [pt[0] - grab[0], pt[1] - grab[1]];
            Flow::Cancel
        }
        Some(Drag::Slider { .. }) => {
            slide(state, pt);
            Flow::Cancel
        }
        Some(Drag::HudFrame { id, grab }) => {
            state.frames.set(id, [at[0] - grab[0], at[1] - grab[1]]);
            state.dirty_since.get_or_insert(0);
            Flow::Cancel
        }
        None => Flow::Continue,
    }
}

pub fn mouse_scrolled(state: &mut State, at: [f32; 2], amount: f64) -> Flow {
    let pt = design(at);
    let step = (-amount * 40.0) as i32;
    if state.gui.layer == Layer::Hud {
        state.gui.hud_scroll += step * 3;
        return Flow::Cancel;
    }
    // The frame under the pointer, front first.
    for f in state.gui.frames.iter_mut().rev() {
        if inside([f.pos[0], f.pos[1], FRAME_W, HEADER_H + LIST_MAX + 6], pt) {
            f.scroll = (f.scroll + step).max(0);
            break;
        }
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
    if let Some((_, _, text)) = state.gui.editing.as_mut() {
        match key {
            "key.keyboard.backspace" => {
                text.pop();
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" | "key.keyboard.escape" => commit_edit(state),
            _ => {}
        }
        return Flow::Cancel;
    }
    match key {
        "key.keyboard.backspace" => {
            state.gui.search.pop();
            refresh_search(state);
            return Flow::Cancel;
        }
        "key.keyboard.escape" if state.gui.dropdown.is_some() => {
            state.gui.dropdown = None;
            return Flow::Cancel;
        }
        "key.keyboard.escape" if state.gui.layer == Layer::Hud => {
            state.gui.layer = Layer::Main;
            return Flow::Cancel;
        }
        _ => {}
    }
    if is_open_key(state, key) {
        state.actions.push(Action::CloseModScreen);
        state.dirty_since.get_or_insert(host.millis());
        return Flow::Cancel;
    }
    Flow::Continue
}

pub fn char_typed(state: &mut State, c: char) -> Flow {
    if c.is_control() {
        return Flow::Continue;
    }
    if let Some((_, _, text)) = state.gui.editing.as_mut() {
        text.push(c);
        return Flow::Cancel;
    }
    if state.gui.search.len() < 32 {
        state.gui.search.push(c);
        refresh_search(state);
    }
    Flow::Cancel
}

/// Typing in the search bar opens the results frame; clearing it closes it.
fn refresh_search(state: &mut State) {
    if state.gui.layer == Layer::Hud {
        return;
    }
    let open = state.gui.frames.iter().any(|f| f.panel == Panel::Search);
    if state.gui.search.is_empty() == open {
        if open {
            toggle_frame(&mut state.gui, Panel::Search);
        } else {
            state.gui.frames.push(Frame { panel: Panel::Search, pos: [528, 63], collapsed: false, scroll: 0, expanded: None });
        }
    }
}

//! The design system: palettes, spacing, radii, sizing and typography.
//!
//! Every visual constant lives here. Custom painting reads the active palette
//! through design::palette(), which tracks the theme egui resolved this frame.

use std::sync::atomic::{AtomicU8, Ordering};

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, Style, Visuals};

use crate::domain::config::ThemeMode;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Semantic colours shared by light and dark.
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub rail: Color32,
    pub pane: Color32,
    pub header: Color32,
    pub border: Color32,
    pub border_soft: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_mute: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_press: Color32,
    pub on_accent: Color32,
    pub hover: Color32,
    pub selected: Color32,
    /// Background of an inset input such as the search field.
    pub field: Color32,
    pub green: Color32,
    pub amber: Color32,
    pub red: Color32,
}

impl Palette {
    pub const LIGHT: Palette = Palette {
        bg: rgb(0xF4, 0xF4, 0xF6),
        rail: rgb(0xF2, 0xF2, 0xF5),
        pane: rgb(0xFF, 0xFF, 0xFF),
        header: rgb(0xFB, 0xFB, 0xFC),
        border: rgb(0xE3, 0xE3, 0xE7),
        border_soft: rgb(0xEE, 0xEE, 0xF1),
        text: rgb(0x1D, 0x1D, 0x1F),
        text_dim: rgb(0x62, 0x62, 0x6B),
        text_mute: rgb(0x9A, 0x9A, 0xA3),
        accent: rgb(0x2F, 0x6B, 0xFF),
        accent_hover: rgb(0x25, 0x5E, 0xEE),
        accent_press: rgb(0x1E, 0x50, 0xD8),
        on_accent: rgb(0xFF, 0xFF, 0xFF),
        hover: rgb(0xEC, 0xEC, 0xF0),
        selected: rgb(0xE6, 0xEE, 0xFF),
        field: rgb(0xF1, 0xF1, 0xF4),
        green: rgb(0x25, 0xA7, 0x55),
        amber: rgb(0xB8, 0x74, 0x0B),
        red: rgb(0xD8, 0x35, 0x2C),
    };

    pub const DARK: Palette = Palette {
        bg: rgb(0x18, 0x18, 0x1B),
        rail: rgb(0x1E, 0x1E, 0x22),
        pane: rgb(0x23, 0x23, 0x27),
        header: rgb(0x26, 0x26, 0x2B),
        border: rgb(0x33, 0x33, 0x39),
        border_soft: rgb(0x2A, 0x2A, 0x2F),
        text: rgb(0xF2, 0xF2, 0xF4),
        text_dim: rgb(0xA6, 0xA6, 0xB0),
        text_mute: rgb(0x73, 0x73, 0x7D),
        accent: rgb(0x3D, 0x7B, 0xFF),
        accent_hover: rgb(0x55, 0x8D, 0xFF),
        accent_press: rgb(0x2F, 0x69, 0xE8),
        on_accent: rgb(0xFF, 0xFF, 0xFF),
        hover: rgb(0x2C, 0x2C, 0x32),
        selected: rgb(0x2A, 0x34, 0x4E),
        field: rgb(0x2A, 0x2A, 0x30),
        green: rgb(0x3A, 0xD3, 0x6A),
        amber: rgb(0xF0, 0xB4, 0x3E),
        red: rgb(0xFF, 0x5B, 0x52),
    };
}

/// 0 selects the dark palette, 1 the light one.
static ACTIVE_LIGHT: AtomicU8 = AtomicU8::new(0);

/// The palette matching the theme currently in effect.
pub fn palette() -> Palette {
    if ACTIVE_LIGHT.load(Ordering::Relaxed) == 0 {
        Palette::DARK
    } else {
        Palette::LIGHT
    }
}

/// A restrained spacing scale; prefer these over arbitrary pixel values.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 10.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    /// Horizontal padding inside a pane.
    pub const PANE: f32 = 16.0;
    /// Horizontal padding inside the navigation rail.
    pub const RAIL: f32 = 14.0;
}

pub mod radius {
    pub const SMALL: u8 = 5;
    pub const ROW: u8 = 6;
    pub const CONTROL: u8 = 7;
    pub const CARD: u8 = 10;
}

/// Fixed sizes of the recurring chrome.
pub mod metric {
    pub const TITLEBAR: f32 = 42.0;
    pub const RAIL: f32 = 218.0;
    pub const LIST: f32 = 304.0;
    pub const SUBNAV: f32 = 214.0;
    pub const NAV_ROW: f32 = 32.0;
    pub const SUBNAV_ROW: f32 = 34.0;
    pub const LIST_ROW: f32 = 60.0;
    pub const CONTROL: f32 = 28.0;
    pub const PRIMARY: f32 = 34.0;
    pub const SEARCH: f32 = 30.0;
    pub const TOGGLE_W: f32 = 40.0;
    pub const TOGGLE_H: f32 = 23.0;
    pub const PROGRESS: f32 = 6.0;
    pub const WINDOW_BUTTON: f32 = 30.0;
}

/// Type scale, from the densest caption to the screen title.
pub mod text {
    pub const DISPLAY: f32 = 16.0;
    pub const TITLE: f32 = 14.0;
    pub const BODY: f32 = 13.0;
    pub const SMALL: f32 = 12.0;
    pub const CAPTION: f32 = 11.0;
    pub const MONO: f32 = 11.5;
}

/// The semibold family (falls back to the proportional stack).
pub fn semibold() -> FontFamily {
    FontFamily::Name("openvape-medium".into())
}

/// A heavier weight, used for the primary action label.
pub fn bold() -> FontFamily {
    FontFamily::Name("openvape-bold".into())
}

pub fn display_font() -> FontId {
    FontId::new(text::DISPLAY, semibold())
}

pub fn title_font() -> FontId {
    FontId::new(text::TITLE, semibold())
}

pub fn body_font() -> FontId {
    FontId::new(text::BODY, FontFamily::Proportional)
}

pub fn semibold_font() -> FontId {
    FontId::new(text::BODY, semibold())
}

pub fn small_font() -> FontId {
    FontId::new(text::SMALL, FontFamily::Proportional)
}

pub fn caption_font() -> FontId {
    FontId::new(text::CAPTION, FontFamily::Proportional)
}

pub fn mono_font() -> FontId {
    FontId::new(text::MONO, FontFamily::Monospace)
}

/// Linear blend between two colours.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

/// Applies a translucency factor without changing the hue.
pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

impl From<ThemeMode> for egui::ThemePreference {
    fn from(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::System => Self::System,
            ThemeMode::Light => Self::Light,
            ThemeMode::Dark => Self::Dark,
        }
    }
}

/// Installs fonts and both visual styles, then applies the saved preference.
pub fn install(ctx: &egui::Context, mode: ThemeMode) {
    crate::ui::fonts::install(ctx);
    install_style(ctx, egui::Theme::Dark, &Palette::DARK);
    install_style(ctx, egui::Theme::Light, &Palette::LIGHT);
    apply(ctx, mode);
}

/// Selects a theme preference and updates the palette to match.
pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_theme(egui::ThemePreference::from(mode));
    sync(ctx);
}

/// Re-reads the theme egui resolved for this frame. Cheap; call once per frame.
pub fn sync(ctx: &egui::Context) {
    let light = ctx.theme() == egui::Theme::Light;
    ACTIVE_LIGHT.store(u8::from(light), Ordering::Relaxed);
}

fn install_style(ctx: &egui::Context, theme: egui::Theme, pal: &Palette) {
    let mut style = Style::default();
    let mut visuals = match theme {
        egui::Theme::Dark => Visuals::dark(),
        egui::Theme::Light => Visuals::light(),
    };

    visuals.panel_fill = pal.pane;
    visuals.window_fill = pal.pane;
    visuals.extreme_bg_color = pal.bg;
    visuals.faint_bg_color = pal.border_soft;
    visuals.override_text_color = Some(pal.text);
    visuals.selection.bg_fill = with_alpha(pal.accent, 64);
    visuals.selection.stroke = Stroke::new(1.0, pal.accent);
    visuals.window_stroke = Stroke::new(1.0, pal.border);
    visuals.window_corner_radius = CornerRadius::same(radius::CARD);
    visuals.menu_corner_radius = CornerRadius::same(radius::CONTROL);
    visuals.hyperlink_color = pal.accent;
    visuals.slider_trailing_fill = true;

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = pal.pane;
    widgets.noninteractive.weak_bg_fill = pal.pane;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.border);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text_dim);
    widgets.noninteractive.corner_radius = CornerRadius::same(radius::CONTROL);

    widgets.inactive.bg_fill = pal.pane;
    widgets.inactive.weak_bg_fill = pal.pane;
    widgets.inactive.bg_stroke = Stroke::new(1.0, pal.border);
    widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text);
    widgets.inactive.corner_radius = CornerRadius::same(radius::CONTROL);

    widgets.hovered.bg_fill = pal.hover;
    widgets.hovered.weak_bg_fill = pal.hover;
    widgets.hovered.bg_stroke = Stroke::new(1.0, pal.border);
    widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text);
    widgets.hovered.corner_radius = CornerRadius::same(radius::CONTROL);

    widgets.active.bg_fill = pal.selected;
    widgets.active.weak_bg_fill = pal.selected;
    widgets.active.bg_stroke = Stroke::new(1.0, pal.accent);
    widgets.active.fg_stroke = Stroke::new(1.0, pal.text);
    widgets.active.corner_radius = CornerRadius::same(radius::CONTROL);

    widgets.open.bg_fill = pal.hover;
    widgets.open.weak_bg_fill = pal.hover;
    widgets.open.bg_stroke = Stroke::new(1.0, pal.border);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(space::SM, space::SM);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = Margin::same(0);
    style.spacing.menu_margin = Margin::same(6);
    style.spacing.interact_size = egui::vec2(26.0, metric::CONTROL);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating = false;
    style.spacing.scroll.bar_inner_margin = 2.0;
    style.animation_time = 0.12;

    ctx.set_style_of(theme, style);
}

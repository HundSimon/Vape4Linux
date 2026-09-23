//! Reusable controls drawn on top of the design tokens.

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense,
    Stroke, Ui, Vec2,
};

use crate::ui::design::{
    body_font, caption_font, metric, mix, palette, radius, semibold, semibold_font, small_font,
    space, text, title_font, with_alpha,
};
use crate::ui::icons::{self, Icon};

/// A filled rounded rectangle with an optional hairline border.
pub fn round_rect(
    painter: &egui::Painter,
    rect: Rect,
    corner: u8,
    fill: Color32,
    stroke: Option<Color32>,
) {
    painter.rect_filled(rect, CornerRadius::same(corner), fill);
    if let Some(color) = stroke {
        painter.rect_stroke(
            rect,
            CornerRadius::same(corner),
            Stroke::new(1.0, color),
            egui::StrokeKind::Inside,
        );
    }
}

/// A one pixel full-width separator.
pub fn separator(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, color);
}

/// A quiet grey group label, matching the rail's section captions.
pub fn section_label(ui: &mut Ui, text: &str) {
    let pal = palette();
    ui.label(
        RichText::new(text)
            .font(FontId::new(text::CAPTION, semibold()))
            .color(pal.text_mute),
    );
}

/// A rail or settings navigation row: icon, label and an optional count.
pub fn nav_row(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    count: Option<usize>,
    selected: bool,
    height: f32,
) -> bool {
    let pal = palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered() || selected, 0.10);
    let painter = ui.painter();

    if selected {
        round_rect(painter, rect, radius::ROW, pal.selected, None);
    } else if t > 0.01 {
        round_rect(
            painter,
            rect,
            radius::ROW,
            mix(Color32::TRANSPARENT, pal.hover, t),
            None,
        );
    }

    let fg = if selected {
        pal.accent
    } else {
        mix(pal.text_dim, pal.text, t)
    };
    let glyph = Rect::from_center_size(
        Pos2::new(rect.left() + 18.0, rect.center().y),
        Vec2::splat(16.0),
    );
    icons::draw(painter, icon, glyph, fg, 1.7);
    painter.text(
        Pos2::new(rect.left() + 34.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        if selected {
            semibold_font()
        } else {
            body_font()
        },
        fg,
    );
    if let Some(count) = count {
        painter.text(
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            count.to_string(),
            caption_font(),
            pal.text_mute,
        );
    }
    response.clicked()
}

/// Full-width accent button, optionally with a leading icon or busy spinner.
pub fn primary_button(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    enabled: bool,
    busy: bool,
    time: f64,
) -> Response {
    let width = ui.available_width();
    primary_button_width(ui, label, icon, enabled, busy, time, width)
}

pub fn primary_button_width(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    enabled: bool,
    busy: bool,
    time: f64,
    width: f32,
) -> Response {
    let pal = palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, metric::PRIMARY), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, enabled && response.hovered(), 0.12);
    let pressed = enabled && response.is_pointer_button_down_on();
    let painter = ui.painter();

    if enabled {
        let base = mix(pal.accent, pal.accent_hover, t);
        let fill = if pressed {
            mix(base, pal.accent_press, 0.7)
        } else {
            base
        };
        round_rect(painter, rect, radius::CONTROL, fill, None);
    } else {
        round_rect(painter, rect, radius::CONTROL, pal.field, Some(pal.border));
    }

    let fg = if enabled {
        pal.on_accent
    } else {
        pal.text_mute
    };
    let font = FontId::new(text::BODY, crate::ui::design::bold());
    let label_width = painter
        .layout_no_wrap(label.to_string(), font.clone(), fg)
        .size()
        .x;

    if busy {
        let center = Pos2::new(rect.center().x - label_width * 0.5 - 12.0, rect.center().y);
        spinner(painter, center, 6.5, fg, time);
        painter.text(
            Pos2::new(center.x + 14.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    } else if let Some(icon) = icon {
        let start = rect.center().x - (label_width + 20.0) * 0.5;
        let glyph =
            Rect::from_center_size(Pos2::new(start + 7.0, rect.center().y), Vec2::splat(15.0));
        icons::draw(painter, icon, glyph, fg, 1.7);
        painter.text(
            Pos2::new(start + 18.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    } else {
        painter.text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    }
    response
}

/// A quiet bordered button for secondary actions.
pub fn ghost_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let pal = palette();
    let font = FontId::new(text::SMALL, semibold());
    let width = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), pal.text)
        .size()
        .x;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width + 22.0, metric::CONTROL), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, enabled && response.hovered(), 0.10);
    let painter = ui.painter();
    let fill = mix(Color32::TRANSPARENT, pal.hover, t);
    round_rect(painter, rect, radius::CONTROL, fill, Some(pal.border));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if enabled { pal.text } else { pal.text_mute },
    );
    response
}

/// A pill for mutually exclusive choices; the selected one is accent-filled.
pub fn choice(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let pal = palette();
    let font = FontId::new(
        text::SMALL,
        if selected {
            semibold()
        } else {
            FontFamily::Proportional
        },
    );
    let width = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), pal.text)
        .size()
        .x;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width + 24.0, metric::CONTROL), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.10);
    let painter = ui.painter();
    let (fill, stroke, fg) = if selected {
        (pal.accent, pal.accent, pal.on_accent)
    } else {
        (
            mix(Color32::TRANSPARENT, pal.hover, t),
            pal.border,
            pal.text_dim,
        )
    };
    round_rect(painter, rect, radius::CONTROL, fill, Some(stroke));
    painter.text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    response
}

/// A square, icon-only button used in the title bar and pane headers.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32, danger: bool) -> Response {
    let pal = palette();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.10);
    let painter = ui.painter();
    if t > 0.01 {
        let base = if danger { pal.red } else { pal.hover };
        round_rect(
            painter,
            rect,
            radius::SMALL,
            with_alpha(base, (t * 255.0) as u8),
            None,
        );
    }
    let tint = if danger && response.hovered() {
        pal.on_accent
    } else {
        mix(color, pal.text, t)
    };
    let glyph = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.55));
    icons::draw(painter, icon, glyph, tint, 1.7);
    response
}

/// An animated switch; a click flips the value and marks the response changed.
pub fn toggle(ui: &mut Ui, id: &str, value: &mut bool) -> Response {
    let pal = palette();
    let (rect, mut response) = ui.allocate_exact_size(
        Vec2::new(metric::TOGGLE_W, metric::TOGGLE_H),
        Sense::click(),
    );
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(egui::Id::new(id), *value, 0.12);
    let painter = ui.painter();
    round_rect(
        painter,
        rect,
        (metric::TOGGLE_H * 0.5) as u8,
        mix(pal.border, pal.accent, t),
        None,
    );
    let knob = metric::TOGGLE_H * 0.5 - 2.0;
    let min_x = rect.left() + metric::TOGGLE_H * 0.5;
    let max_x = rect.right() - metric::TOGGLE_H * 0.5;
    painter.circle_filled(
        Pos2::new(min_x + (max_x - min_x) * t, rect.center().y),
        knob,
        Color32::WHITE,
    );
    response
}

/// The shared row background for list entries; returns the rect and response.
pub fn list_row_frame(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    height: f32,
    selected: bool,
) -> (Rect, Response) {
    let pal = palette();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    let t = ui
        .ctx()
        .animate_bool_with_time(egui::Id::new(id), response.hovered(), 0.10);
    let painter = ui.painter();
    if selected {
        round_rect(painter, rect, radius::ROW, pal.selected, None);
    } else if t > 0.01 {
        round_rect(
            painter,
            rect,
            radius::ROW,
            mix(Color32::TRANSPARENT, pal.hover, t),
            None,
        );
    }
    (rect, response)
}

/// A search field with a leading magnifier and a trailing clear affordance.
pub fn search_field(ui: &mut Ui, id: &str, text: &mut String, placeholder: &str) -> bool {
    let pal = palette();
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), metric::SEARCH),
        Sense::hover(),
    );
    round_rect(
        ui.painter(),
        rect,
        radius::CONTROL,
        pal.field,
        Some(pal.border),
    );

    let glyph = Rect::from_center_size(
        Pos2::new(rect.left() + 15.0, rect.center().y),
        Vec2::splat(14.0),
    );
    icons::draw(ui.painter(), Icon::Search, glyph, pal.text_mute, 1.7);

    let edit_id = egui::Id::new(("search", id));
    let right_pad = if text.is_empty() { 6.0 } else { 28.0 };
    let text_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 28.0, rect.top() + 3.0),
        Pos2::new(rect.right() - right_pad, rect.bottom() - 3.0),
    );
    let response = ui.put(
        text_rect,
        egui::TextEdit::singleline(text)
            .id(edit_id)
            .frame(egui::Frame::NONE)
            .hint_text(placeholder)
            .text_color(pal.text)
            .desired_width(f32::INFINITY),
    );

    if !text.is_empty() {
        let clear_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 16.0, rect.center().y),
            Vec2::splat(22.0),
        );
        let clear = ui.interact(clear_rect, edit_id.with("clear"), Sense::click());
        icons::draw(
            ui.painter(),
            Icon::Clear,
            Rect::from_center_size(clear_rect.center(), Vec2::splat(15.0)),
            if clear.hovered() {
                pal.text
            } else {
                pal.text_mute
            },
            1.6,
        );
        if clear.clicked() {
            text.clear();
            return true;
        }
    }

    response.changed()
}

/// A settings row: a title with an optional description on the left, a control
/// on the right.
pub fn setting_row(ui: &mut Ui, title: &str, description: &str, control: impl FnOnce(&mut Ui)) {
    let pal = palette();
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(semibold_font()).color(pal.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
    if !description.is_empty() {
        // Outside the row so a long sentence can wrap across the full width.
        ui.label(
            RichText::new(description)
                .font(caption_font())
                .color(pal.text_mute),
        );
    }
}

/// A centred empty state with a large glyph and one primary action.
pub fn empty_state(
    ui: &mut Ui,
    icon: Icon,
    title: &str,
    body: &str,
    action: Option<&str>,
    time: f64,
) -> bool {
    let pal = palette();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
    icons::draw(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), Vec2::splat(52.0)),
        with_alpha(pal.text_mute, 160),
        1.4,
    );
    ui.add_space(space::MD);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(title).font(title_font()).color(pal.text));
        ui.add_space(space::XS);
        ui.label(RichText::new(body).font(small_font()).color(pal.text_mute));
        let Some(action) = action else {
            return false;
        };
        ui.add_space(space::LG);
        ui.allocate_ui(Vec2::new(172.0, metric::PRIMARY), |ui| {
            primary_button_width(ui, action, None, true, false, time, 172.0)
        })
        .inner
        .clicked()
    })
    .inner
}

/// A status light with an optional slow breathing halo.
pub fn status_dot(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    breathe: bool,
    time: f64,
) {
    if breathe {
        let phase = ((time * 2.0).sin() as f32 + 1.0) * 0.5;
        painter.circle_filled(
            center,
            radius + 3.0 + phase * 2.5,
            with_alpha(color, (56.0 * (1.0 - phase * 0.55)) as u8),
        );
    }
    painter.circle_filled(center, radius, color);
}

/// An indeterminate progress arc.
pub fn spinner(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32, time: f64) {
    const SEGMENTS: usize = 20;
    let start = (time * 3.4) as f32;
    let sweep = std::f32::consts::TAU * 0.72;
    let mut previous = Pos2::ZERO;
    for index in 0..=SEGMENTS {
        let t = index as f32 / SEGMENTS as f32;
        let angle = start + sweep * t;
        let point = center + Vec2::new(angle.cos(), angle.sin()) * radius;
        if index > 0 {
            painter.line_segment(
                [previous, point],
                Stroke::new(1.8, with_alpha(color, (24.0 + 231.0 * t) as u8)),
            );
        }
        previous = point;
    }
}

/// A compact determinate progress bar.
pub fn progress_bar(ui: &mut Ui, progress: f32, color: Color32) -> Response {
    let pal = palette();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), metric::PROGRESS),
        Sense::hover(),
    );
    let progress = progress.clamp(0.0, 1.0);
    let painter = ui.painter();
    round_rect(painter, rect, 3, pal.field, None);
    if progress > 0.0 {
        let fill = Rect::from_min_max(
            rect.min,
            Pos2::new(rect.left() + rect.width() * progress, rect.bottom()),
        );
        round_rect(painter, fill, 3, color, None);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, RawInput};

    fn click(context: &egui::Context, screen: Rect, at: Pos2, mut draw: impl FnMut(&mut Ui)) {
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            &mut draw,
        );
        output.textures_delta.clear();
        let input = RawInput {
            screen_rect: Some(screen),
            events: vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ],
            ..Default::default()
        };
        let mut output = context.run_ui(input, &mut draw);
        output.textures_delta.clear();
    }

    #[test]
    fn toggle_reports_a_changed_response_when_clicked() {
        let context = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(240.0, 120.0));
        let mut value = false;
        let mut rect = Rect::NOTHING;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| rect = toggle(ui, "test-toggle", &mut value).rect,
        );
        output.textures_delta.clear();

        let mut changed = false;
        click(&context, screen, rect.center(), |ui| {
            changed = toggle(ui, "test-toggle", &mut value).changed();
        });
        assert!(value);
        assert!(changed);
    }

    #[test]
    fn search_clear_button_empties_the_query() {
        let context = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(240.0, 120.0));
        let mut text = "lunar".to_string();
        let mut field = Rect::NOTHING;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let width = ui.available_width();
                let min = ui.cursor().min;
                search_field(ui, "q", &mut text, "Search");
                field = Rect::from_min_size(min, Vec2::new(width, metric::SEARCH));
            },
        );
        output.textures_delta.clear();

        click(
            &context,
            screen,
            Pos2::new(field.right() - 16.0, field.center().y),
            |ui| {
                search_field(ui, "q", &mut text, "Search");
            },
        );
        assert!(text.is_empty());
    }
}

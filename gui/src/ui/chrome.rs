//! The custom title bar: the app mark, the product name and window controls.

use egui::{Align2, FontId, Pos2, Rect, Sense, Ui, Vec2};

use crate::app::App;
use crate::ui::design::{metric, mix, palette, radius, semibold, space, text, with_alpha};
use crate::ui::icons::{self, Icon};
use crate::ui::widgets as w;

impl App {
    /// Draws the title bar and wires the window controls. The maximized flag
    /// reflects the compositor state so the middle button shows the right glyph.
    pub(crate) fn titlebar(&mut self, ui: &mut Ui, maximized: bool) {
        let pal = palette();
        let ctx = ui.ctx().clone();
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), ui.available_height()),
            Sense::hover(),
        );

        let glyph = Rect::from_center_size(
            Pos2::new(rect.left() + space::RAIL + 9.0, rect.center().y),
            Vec2::splat(17.0),
        );
        icons::draw(ui.painter(), Icon::Bolt, glyph, pal.accent, 1.6);
        ui.painter().text(
            Pos2::new(rect.left() + space::RAIL + 23.0, rect.center().y),
            Align2::LEFT_CENTER,
            "OpenVape",
            FontId::new(text::TITLE, semibold()),
            pal.text,
        );

        let size = metric::WINDOW_BUTTON;
        let close = Rect::from_center_size(
            Pos2::new(rect.right() - size * 0.5 - 8.0, rect.center().y),
            Vec2::splat(size),
        );
        let maximize = close.translate(Vec2::new(-size - 2.0, 0.0));
        let minimize = maximize.translate(Vec2::new(-size - 2.0, 0.0));

        let close_response = ui.interact(close, egui::Id::new("win-close"), Sense::click());
        let max_response = ui.interact(maximize, egui::Id::new("win-max"), Sense::click());
        let min_response = ui.interact(minimize, egui::Id::new("win-min"), Sense::click());

        if close_response.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if max_response.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        if min_response.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        window_button(ui, &min_response, Icon::Minimize);
        window_button(
            ui,
            &max_response,
            if maximized {
                Icon::Restore
            } else {
                Icon::Maximize
            },
        );
        window_button(ui, &close_response, Icon::Close);

        // Dragging the empty part of the bar moves the window; double-clicking
        // it toggles maximize, matching desktop conventions.
        let drag = Rect::from_min_max(rect.min, Pos2::new(minimize.left() - 6.0, rect.max.y));
        let drag_response = ui.interact(drag, egui::Id::new("win-drag"), Sense::click_and_drag());
        if drag_response.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag_response.double_clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
    }
}

fn window_button(ui: &Ui, response: &egui::Response, icon: Icon) {
    let pal = palette();
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id, response.hovered(), 0.10);
    let painter = ui.painter();
    if t > 0.01 {
        w::round_rect(
            painter,
            response.rect,
            radius::SMALL,
            with_alpha(pal.hover, (t * 255.0) as u8),
            None,
        );
    }
    let color = mix(pal.text_mute, pal.text, t);
    icons::draw(
        painter,
        icon,
        Rect::from_center_size(response.rect.center(), Vec2::splat(15.0)),
        color,
        1.6,
    );
}

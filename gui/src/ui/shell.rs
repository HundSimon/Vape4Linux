//! The window shell: title bar, navigation rail and screen routing.

use egui::{Align2, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::{App, Page};
use crate::domain::injection::Phase;
use crate::ui::design::{caption_font, metric, palette, space};
use crate::ui::icons::Icon;
use crate::ui::widgets as w;

impl App {
    /// Paints one frame of the whole window.
    pub(crate) fn shell(&mut self, ui: &mut Ui) {
        let pal = palette();
        let ctx = ui.ctx().clone();
        let max = ui.max_rect();
        let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));

        let titlebar = Rect::from_min_size(max.min, Vec2::new(max.width(), metric::TITLEBAR));
        let body = Rect::from_min_max(Pos2::new(max.left(), titlebar.bottom()), max.max);
        let rail_width = if max.width() < 780.0 {
            184.0
        } else {
            metric::RAIL
        };
        let rail = Rect::from_min_max(body.min, Pos2::new(body.left() + rail_width, body.bottom()));
        let content = Rect::from_min_max(Pos2::new(rail.right(), body.top()), body.max);

        ui.painter().rect_filled(max, CornerRadius::ZERO, pal.bg);
        ui.painter()
            .rect_filled(titlebar, CornerRadius::ZERO, pal.header);
        ui.painter().rect_filled(rail, CornerRadius::ZERO, pal.rail);
        ui.painter().line_segment(
            [titlebar.left_bottom(), titlebar.right_bottom()],
            Stroke::new(1.0, pal.border),
        );
        ui.painter().line_segment(
            [rail.right_top(), rail.right_bottom()],
            Stroke::new(1.0, pal.border),
        );

        ui.scope_builder(egui::UiBuilder::new().max_rect(titlebar), |ui| {
            self.titlebar(ui, maximized)
        });
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(rail.shrink2(Vec2::new(space::RAIL, 0.0))),
            |ui| self.rail(ui),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            self.content(ui)
        });
    }

    fn content(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let time = self.time;
        match self.page {
            Page::Inject => self.inject_screen(ui, time),
            Page::Logs => self.logs_screen(ui),
            Page::Settings => self.settings_screen(ui, &ctx),
        }
    }

    fn rail(&mut self, ui: &mut Ui) {
        let pal = palette();
        let time = self.time;
        ui.set_min_height(ui.available_height());
        ui.add_space(space::MD);

        let busy = self
            .injection_phase()
            .map(Phase::is_active)
            .unwrap_or(false);
        let ready = self.can_inject();
        let label = if busy { "Injecting" } else { "Inject" };
        if w::primary_button(ui, label, Some(Icon::Bolt), ready, busy, time).clicked() && ready {
            self.start_injection();
        }

        ui.add_space(space::LG);
        let log_count = self.log.len();
        for page in Page::ALL {
            let count = match page {
                Page::Inject => Some(self.target_list.len()),
                Page::Logs => Some(log_count),
                Page::Settings => None,
            };
            if w::nav_row(
                ui,
                page.icon(),
                page.label(),
                count,
                self.page == page,
                metric::NAV_ROW,
            ) {
                self.page = page;
            }
        }

        ui.add_space(space::LG);
        w::section_label(ui, "Status");
        ui.add_space(space::SM);
        let (verified, loading, failed) = self.outcome_counts();
        legend_row(ui, pal.green, "Verified", verified);
        legend_row(ui, pal.amber, "Loading", loading);
        legend_row(ui, pal.red, "Failed", failed);

        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(space::LG);
            ui.label(
                RichText::new(format!(
                    "v{} · uid {}",
                    env!("CARGO_PKG_VERSION"),
                    self.owner_uid
                ))
                .font(caption_font())
                .color(pal.text_mute),
            );
        });
    }
}

fn legend_row(ui: &mut Ui, color: egui::Color32, label: &str, count: usize) {
    let pal = palette();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    ui.painter()
        .circle_filled(Pos2::new(rect.left() + 6.0, rect.center().y), 3.5, color);
    ui.painter().text(
        Pos2::new(rect.left() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        caption_font(),
        pal.text_dim,
    );
    ui.painter().text(
        Pos2::new(rect.right() - 4.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        caption_font(),
        pal.text_mute,
    );
}

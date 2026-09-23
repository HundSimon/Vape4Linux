//! Logs screen: the activity list beside a single entry's detail.

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, RichText, Stroke, Ui, Vec2};

use crate::app::App;
use crate::services::process::{LogKind, LogLine};
use crate::ui::design::{
    caption_font, display_font, metric, mono_font, palette, semibold_font, space, text,
};
use crate::ui::icons::Icon;
use crate::ui::widgets as w;

impl App {
    pub(crate) fn logs_screen(&mut self, ui: &mut Ui) {
        let pal = palette();
        let full = ui.max_rect();
        let list_width = (full.width() * 0.38).clamp(210.0, metric::LIST);
        let list = Rect::from_min_max(full.min, Pos2::new(full.left() + list_width, full.bottom()));
        let detail = Rect::from_min_max(Pos2::new(list.right(), full.top()), full.max);

        ui.painter().rect_filled(list, CornerRadius::ZERO, pal.pane);
        ui.painter()
            .rect_filled(detail, CornerRadius::ZERO, pal.pane);
        ui.painter().line_segment(
            [list.right_top(), list.right_bottom()],
            Stroke::new(1.0, pal.border),
        );

        ui.scope_builder(
            egui::UiBuilder::new().max_rect(list.shrink2(Vec2::new(space::PANE, 0.0))),
            |ui| self.log_list(ui),
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(detail.shrink2(Vec2::new(space::LG, 0.0))),
            |ui| self.log_detail(ui),
        );
    }

    fn log_list(&mut self, ui: &mut Ui) {
        let pal = palette();
        let total = self.log.len();
        ui.add_space(space::MD);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Logs").font(display_font()).color(pal.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(total.to_string())
                        .font(caption_font())
                        .color(pal.text_mute),
                );
            });
        });
        ui.add_space(space::MD);
        w::search_field(ui, "logs", &mut self.log_query, "Search log");
        ui.add_space(space::SM);

        let query = self.log_query.trim().to_lowercase();
        let lines = self.log.snapshot();
        let selected = self.selected_log;
        let matches: Vec<(usize, LogLine)> = lines
            .into_iter()
            .enumerate()
            .filter(|(_, line)| {
                query.is_empty()
                    || line.text.to_lowercase().contains(&query)
                    || line.tag.to_lowercase().contains(&query)
            })
            .collect();
        let mut clicked: Option<usize> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                if matches.is_empty() {
                    ui.add_space(space::XL);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if query.is_empty() {
                                "No activity yet"
                            } else {
                                "No matching line"
                            })
                            .font(semibold_font())
                            .color(pal.text_dim),
                        );
                    });
                    return;
                }
                for (index, line) in &matches {
                    if log_row(ui, *index, line, selected == Some(*index)) {
                        clicked = Some(*index);
                    }
                    ui.add_space(2.0);
                }
            });

        if let Some(index) = clicked {
            self.selected_log = Some(index);
        }
    }

    fn log_detail(&mut self, ui: &mut Ui) {
        let pal = palette();
        let lines = self.log.snapshot();
        let selected = self
            .selected_log
            .and_then(|index| lines.get(index).cloned());
        let empty = self.log.is_empty();
        let Some(line) = selected else {
            let rect = ui.max_rect();
            if rect.height() > 240.0 {
                ui.add_space(rect.height() * 0.2);
            }
            w::empty_state(
                ui,
                Icon::Terminal,
                if empty {
                    "No activity yet"
                } else {
                    "Nothing selected"
                },
                if empty {
                    "The launcher reports what it does here."
                } else {
                    "Pick a line from the list to read it in full."
                },
                None,
                self.time,
            );
            return;
        };

        ui.add_space(space::MD);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(line.tag.clone())
                        .font(display_font())
                        .color(pal.text),
                );
                ui.label(
                    RichText::new(kind_label(line.kind))
                        .font(caption_font())
                        .color(super::inject::status_color(line.kind)),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let copy = w::icon_button(ui, Icon::Copy, 26.0, pal.text_mute, false);
                if copy.clicked() {
                    ui.ctx().copy_text(line.text.clone());
                }
                copy.on_hover_text("Copy this line");
                let clear = w::icon_button(ui, Icon::Trash, 26.0, pal.text_mute, false);
                if clear.clicked() {
                    self.log.clear();
                    self.selected_log = None;
                }
                clear.on_hover_text("Clear the log");
            });
        });

        ui.add_space(space::LG);
        w::separator(ui, pal.border_soft);
        ui.add_space(space::LG);
        ui.label(
            RichText::new(line.text)
                .font(mono_font())
                .color(pal.text_dim),
        );
    }
}

fn kind_label(kind: LogKind) -> &'static str {
    match kind {
        LogKind::Info => "info",
        LogKind::Good => "ok",
        LogKind::Warn => "warning",
        LogKind::Error => "error",
        LogKind::Dim => "detail",
    }
}

fn log_row(ui: &mut Ui, index: usize, line: &LogLine, selected: bool) -> bool {
    let pal = palette();
    let (rect, response) = w::list_row_frame(ui, ("log", index), 48.0, selected);
    let painter = ui.painter();
    painter.circle_filled(
        Pos2::new(rect.left() + 11.0, rect.center().y),
        3.5,
        super::inject::status_color(line.kind),
    );

    let clip = Rect::from_min_max(
        Pos2::new(rect.left() + 24.0, rect.top() + 6.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 6.0),
    );
    let text_painter = painter.with_clip_rect(clip);
    text_painter.text(
        Pos2::new(rect.left() + 24.0, rect.top() + 17.0),
        Align2::LEFT_CENTER,
        &line.text,
        FontId::new(text::BODY, egui::FontFamily::Proportional),
        if selected { pal.text } else { pal.text_dim },
    );
    text_painter.text(
        Pos2::new(rect.left() + 24.0, rect.top() + 34.0),
        Align2::LEFT_CENTER,
        &line.tag,
        caption_font(),
        pal.text_mute,
    );
    response.clicked()
}

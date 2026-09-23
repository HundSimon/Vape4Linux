//! Inject screen: a process list beside the selected target's detail.

use egui::{Align2, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::App;
use crate::domain::injection::{InjectMode, Outcome, Phase};
use crate::domain::target::Target;
use crate::ui::design::{
    caption_font, display_font, metric, palette, semibold, semibold_font, space, text,
};
use crate::ui::icons::{self, Icon};
use crate::ui::widgets as w;

impl App {
    pub(crate) fn inject_screen(&mut self, ui: &mut Ui, time: f64) {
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
            |ui| self.process_list(ui, time),
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(detail.shrink2(Vec2::new(space::LG, 0.0))),
            |ui| self.process_detail(ui, time),
        );
    }

    fn process_list(&mut self, ui: &mut Ui, time: f64) {
        let pal = palette();
        ui.add_space(space::MD);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Minecraft")
                    .font(display_font())
                    .color(pal.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let refresh = w::icon_button(ui, Icon::Refresh, 26.0, pal.text_mute, false);
                if refresh.clicked() {
                    self.scan();
                }
                refresh.on_hover_text("Rescan (Ctrl+R)");
            });
        });
        ui.add_space(space::MD);
        w::search_field(ui, "processes", &mut self.query, "Search processes");
        ui.add_space(space::SM);

        if self.artifacts.as_ref().map(|a| !a.ready()).unwrap_or(true) {
            ui.label(
                RichText::new("The injector bundle is not built.")
                    .font(caption_font())
                    .color(pal.amber),
            );
            ui.add_space(space::XS);
            if self.bundle_building {
                if w::ghost_button(ui, "Cancel build", true).clicked() {
                    if let Some(token) = self.bundle_build_cancel.take() {
                        token.cancel();
                    }
                }
            } else if w::ghost_button(ui, "Build injector", self.gradle_jdk.is_some()).clicked() {
                self.start_bundle_build();
            }
            ui.add_space(space::SM);
        }

        let query = self.query.trim().to_lowercase();
        let targets: Vec<Target> = self
            .target_list
            .iter()
            .filter(|target| matches(target, &query))
            .cloned()
            .collect();
        let scanning = self.targets_scanning;
        let selected = self.selected;
        let mut clicked: Option<u32> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if targets.is_empty() {
                    ui.add_space(space::XL);
                    ui.vertical_centered(|ui| {
                        let (title, body) = if scanning {
                            ("Scanning…", "Reading the process list.")
                        } else if query.is_empty() {
                            ("No Minecraft process", "Start Minecraft, then rescan.")
                        } else {
                            ("No match", "Try another name or PID.")
                        };
                        ui.label(
                            RichText::new(title)
                                .font(semibold_font())
                                .color(pal.text_dim),
                        );
                        ui.label(
                            RichText::new(body)
                                .font(caption_font())
                                .color(pal.text_mute),
                        );
                    });
                    return;
                }
                for target in &targets {
                    let outcome = self.outcomes.get(&target.pid);
                    if process_row(ui, target, selected == Some(target.pid), outcome, time) {
                        clicked = Some(target.pid);
                    }
                    ui.add_space(2.0);
                }
            });

        if let Some(pid) = clicked {
            self.selected = Some(pid);
        }
    }

    fn process_detail(&mut self, ui: &mut Ui, time: f64) {
        let pal = palette();
        let Some(target) = self.selected_target().cloned() else {
            let rect = ui.max_rect();
            if rect.height() > 240.0 {
                ui.add_space(rect.height() * 0.2);
            }
            if w::empty_state(
                ui,
                Icon::Bolt,
                "No process selected",
                "Start Minecraft, then rescan to list it here.",
                Some("Rescan"),
                time,
            ) {
                self.scan();
            }
            return;
        };

        ui.add_space(space::MD);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(target.kind)
                        .font(display_font())
                        .color(pal.text),
                );
                ui.label(
                    RichText::new(format!("PID {}", target.pid))
                        .font(caption_font())
                        .color(pal.text_mute),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let refresh = w::icon_button(ui, Icon::Refresh, 26.0, pal.text_mute, false);
                if refresh.clicked() {
                    self.scan();
                }
                refresh.on_hover_text("Rescan");
                let copy = w::icon_button(ui, Icon::Copy, 26.0, pal.text_mute, false);
                if copy.clicked() {
                    ui.ctx().copy_text(format!(
                        "PID {}\n{}\n{}",
                        target.pid,
                        target.exe.display(),
                        target.kind
                    ));
                }
                copy.on_hover_text("Copy target details");
            });
        });

        ui.add_space(space::LG);
        w::separator(ui, pal.border_soft);
        ui.add_space(space::LG);

        info_row(ui, "Executable", &target.exe.display().to_string());
        info_row(
            ui,
            "Attach",
            if target.attach_disabled {
                "disabled by the JVM"
            } else {
                "available"
            },
        );
        info_row(ui, "Mode", self.inject_mode.label());

        ui.add_space(space::LG);
        w::separator(ui, pal.border_soft);
        ui.add_space(space::LG);
        w::setting_row(
            ui,
            "Force attach",
            "Use the native ptrace injector when Attach is disabled.",
            |ui| {
                let response = w::toggle(ui, "force-attach", &mut self.settings.force_attach);
                if response.changed() {
                    self.inject_mode = InjectMode::from(self.settings.force_attach);
                    self.settings.save();
                }
            },
        );

        if let Some(phase) = self.injection_phase() {
            ui.add_space(space::LG);
            let color = phase_color(phase);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(phase.label())
                        .font(semibold_font())
                        .color(color),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.0}%", phase.progress() * 100.0))
                            .font(caption_font())
                            .color(pal.text_mute),
                    );
                });
            });
            ui.add_space(space::XS);
            w::progress_bar(ui, phase.progress(), color);
        }

        if let Some((kind, message)) = self.status.clone() {
            ui.add_space(space::MD);
            let color = status_color(kind);
            ui.horizontal_wrapped(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), Sense::hover());
                ui.painter()
                    .circle_filled(Pos2::new(dot.left() + 4.0, dot.center().y), 3.0, color);
                ui.label(RichText::new(message).font(caption_font()).color(color));
            });
        }
    }
}

pub(crate) fn phase_color(phase: Phase) -> egui::Color32 {
    let pal = palette();
    match phase {
        Phase::Injecting | Phase::Loaded => pal.accent,
        Phase::Verified => pal.green,
        Phase::Failed => pal.red,
    }
}

pub(crate) fn status_color(kind: crate::services::process::LogKind) -> egui::Color32 {
    let pal = palette();
    match kind {
        crate::services::process::LogKind::Info => pal.text_dim,
        crate::services::process::LogKind::Good => pal.green,
        crate::services::process::LogKind::Warn => pal.amber,
        crate::services::process::LogKind::Error => pal.red,
        crate::services::process::LogKind::Dim => pal.text_mute,
    }
}

fn matches(target: &Target, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    target.kind.to_lowercase().contains(query)
        || target.pid.to_string().contains(query)
        || target.exe.to_string_lossy().to_lowercase().contains(query)
}

fn info_row(ui: &mut Ui, key: &str, value: &str) {
    let pal = palette();
    ui.horizontal_wrapped(|ui| {
        ui.allocate_ui(Vec2::new(104.0, 20.0), |ui| {
            ui.label(RichText::new(key).font(caption_font()).color(pal.text_mute));
        });
        ui.label(
            RichText::new(value)
                .font(caption_font())
                .color(pal.text_dim),
        );
    });
}

fn process_row(
    ui: &mut Ui,
    target: &Target,
    selected: bool,
    outcome: Option<&Outcome>,
    time: f64,
) -> bool {
    let pal = palette();
    let (rect, response) =
        w::list_row_frame(ui, ("process", target.pid), metric::LIST_ROW, selected);
    let painter = ui.painter();

    // The preview is clipped so a long Java path cannot reach the status area.
    let trailing = if outcome.is_some() || target.attach_disabled {
        78.0
    } else {
        10.0
    };
    let clip = Rect::from_min_max(
        Pos2::new(rect.left() + 12.0, rect.top() + 30.0),
        Pos2::new(rect.right() - trailing, rect.bottom() - 8.0),
    );
    let text = painter.with_clip_rect(clip);

    painter.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 20.0),
        Align2::LEFT_CENTER,
        target.kind,
        FontId::new(text::BODY, semibold()),
        pal.text,
    );
    text.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 39.0),
        Align2::LEFT_CENTER,
        format!("PID {} · {}", target.pid, target.exe.display()),
        caption_font(),
        pal.text_mute,
    );

    let right = rect.right() - 12.0;
    match outcome.map(|outcome| outcome.phase) {
        Some(Phase::Verified) => {
            icons::draw(
                painter,
                Icon::Check,
                Rect::from_center_size(Pos2::new(right - 42.0, rect.center().y), Vec2::splat(13.0)),
                pal.green,
                1.7,
            );
            painter.text(
                Pos2::new(right, rect.center().y),
                Align2::RIGHT_CENTER,
                "live",
                caption_font(),
                pal.green,
            );
        }
        Some(Phase::Injecting) | Some(Phase::Loaded) => {
            w::spinner(
                painter,
                Pos2::new(right - 34.0, rect.center().y),
                6.0,
                pal.amber,
                time,
            );
            painter.text(
                Pos2::new(right, rect.center().y),
                Align2::RIGHT_CENTER,
                "loading",
                caption_font(),
                pal.amber,
            );
        }
        Some(Phase::Failed) => {
            painter.text(
                Pos2::new(right, rect.center().y),
                Align2::RIGHT_CENTER,
                "failed",
                caption_font(),
                pal.red,
            );
        }
        None => {
            if target.attach_disabled {
                painter.text(
                    Pos2::new(right, rect.center().y),
                    Align2::RIGHT_CENTER,
                    "attach off",
                    caption_font(),
                    pal.amber,
                );
            }
        }
    }

    match outcome {
        Some(outcome) => response.on_hover_text(&outcome.message).clicked(),
        None => response.clicked(),
    }
}

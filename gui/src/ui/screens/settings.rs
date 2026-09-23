//! Settings screen: a sub-navigation beside grouped preference rows.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::{App, SettingsSection};
use crate::domain::config::ThemeMode;
use crate::domain::injection::InjectMode;
use crate::domain::service::{
    self as service_domain, ServiceState, DEFAULT_HTTP_PORT, DEFAULT_ZEUS_PORT,
};
use crate::ui::design::{caption_font, display_font, metric, palette, semibold_font, space};
use crate::ui::icons::{self, Icon};
use crate::ui::widgets as w;

impl App {
    pub(crate) fn settings_screen(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = palette();
        let full = ui.max_rect();
        let nav_width = (full.width() * 0.3).clamp(168.0, metric::SUBNAV);
        let nav = Rect::from_min_max(full.min, Pos2::new(full.left() + nav_width, full.bottom()));
        let form = Rect::from_min_max(Pos2::new(nav.right(), full.top()), full.max);

        ui.painter().rect_filled(nav, CornerRadius::ZERO, pal.rail);
        ui.painter().rect_filled(form, CornerRadius::ZERO, pal.pane);
        ui.painter().line_segment(
            [nav.right_top(), nav.right_bottom()],
            Stroke::new(1.0, pal.border),
        );

        ui.scope_builder(
            egui::UiBuilder::new().max_rect(nav.shrink2(Vec2::new(space::RAIL, 0.0))),
            |ui| self.settings_nav(ui),
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(form.shrink2(Vec2::new(space::XL, 0.0))),
            |ui| self.settings_form(ui, ctx),
        );
    }

    fn settings_nav(&mut self, ui: &mut Ui) {
        ui.add_space(space::LG);
        for section in SettingsSection::ALL {
            if w::nav_row(
                ui,
                section.icon(),
                section.label(),
                None,
                self.settings_section == section,
                metric::SUBNAV_ROW,
            ) {
                self.settings_section = section;
            }
        }
    }

    fn settings_form(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = palette();
        ui.add_space(space::LG);
        ui.label(
            RichText::new(self.settings_section.label())
                .font(display_font())
                .color(pal.text),
        );
        ui.add_space(space::LG);
        match self.settings_section {
            SettingsSection::General => self.settings_general(ui),
            SettingsSection::Appearance => self.settings_appearance(ui, ctx),
            SettingsSection::Service => self.settings_service(ui),
            SettingsSection::Paths => self.settings_paths(ui),
            SettingsSection::Shortcuts => self.settings_shortcuts(ui),
            SettingsSection::About => self.settings_about(ui),
        }
    }

    fn settings_general(&mut self, ui: &mut Ui) {
        w::setting_row(
            ui,
            "Build missing components automatically",
            "Clone and build the service or injection bundle when it is absent.",
            |ui| {
                let response = w::toggle(ui, "auto-build", &mut self.settings.auto_build);
                if response.changed() {
                    self.settings.save();
                }
            },
        );
        ui.add_space(space::LG);
        w::separator(ui, palette().border_soft);
        ui.add_space(space::LG);
        w::setting_row(
            ui,
            "Force attach by default",
            "Start in ptrace mode when the JVM disables Attach.",
            |ui| {
                let response = w::toggle(ui, "general-force", &mut self.settings.force_attach);
                if response.changed() {
                    self.inject_mode = InjectMode::from(self.settings.force_attach);
                    self.settings.save();
                }
            },
        );
    }

    fn settings_appearance(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut chosen = None;
        w::setting_row(
            ui,
            "Theme",
            "Follow the desktop preference or pick a mode.",
            |ui| {
                for mode in ThemeMode::ALL.into_iter().rev() {
                    let selected = self.settings.theme == mode;
                    if w::choice(ui, selected, mode.label()).clicked() && !selected {
                        chosen = Some(mode);
                    }
                }
            },
        );
        if let Some(mode) = chosen {
            self.set_theme(ctx, mode);
        }

        ui.add_space(space::LG);
        w::separator(ui, palette().border_soft);
        ui.add_space(space::LG);
        info_row(ui, "Window", "Undecorated, resizable, minimum 640 x 440");
        info_row(ui, "Scaling", "Follows the desktop scale factor (HiDPI)");
    }

    fn settings_service(&mut self, ui: &mut Ui) {
        let pal = palette();
        let time = self.time;
        let (color, breathe) = state_visual(&self.service_state, pal);
        let state_text =
            service_domain::describe(&self.service_state, DEFAULT_HTTP_PORT, DEFAULT_ZEUS_PORT);
        let busy = self.service_state.is_busy();
        let failed = self.service_state.is_failed();
        let running = self.service_state.is_alive();
        let has_java = self.service_java.is_some();
        let java_ready = self.java_ready;
        let java = self.service_java.as_ref().map(|runtime| runtime.describe());

        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::new(14.0, 22.0), Sense::hover());
            w::status_dot(
                ui.painter(),
                Pos2::new(dot.left() + 5.0, dot.center().y),
                4.5,
                color,
                breathe,
                time,
            );
            ui.add_space(space::XS);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Local service")
                        .font(semibold_font())
                        .color(pal.text),
                );
                ui.label(
                    RichText::new(state_text)
                        .font(caption_font())
                        .color(if failed { pal.red } else { pal.text_mute }),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !busy {
                    let label = if running { "Stop" } else { "Start" };
                    if w::ghost_button(ui, label, has_java || running).clicked() {
                        if running {
                            self.stop_service();
                        } else if let Some(jar) = self.service_jar.clone() {
                            self.start_service(jar);
                        } else {
                            self.start_service_build();
                        }
                    }
                }
            });
        });

        ui.add_space(space::LG);
        w::separator(ui, pal.border_soft);
        ui.add_space(space::LG);
        info_row(ui, "HTTP", &format!("127.0.0.1:{DEFAULT_HTTP_PORT}"));
        info_row(ui, "Zeus", &format!("127.0.0.1:{DEFAULT_ZEUS_PORT}"));
        info_row(
            ui,
            "Health",
            if self.service_healthy {
                "answering"
            } else {
                "no response"
            },
        );
        match java {
            Some(java) => info_row(ui, "Java", &java),
            None if java_ready => info_row(ui, "Java", "no Java 17+ runtime found"),
            None => info_row(ui, "Java", "detecting…"),
        }
    }

    fn settings_paths(&mut self, ui: &mut Ui) {
        let bundle = self
            .artifacts
            .as_ref()
            .map(|artifacts| artifacts.dir.display().to_string())
            .unwrap_or_else(|| "build/injection not found".to_string());
        let state = crate::util::injection_state_dir().display().to_string();
        let checkout = self
            .repo_root
            .as_ref()
            .map(|root| root.display().to_string())
            .unwrap_or_else(|| "checkout not detected".to_string());

        path_row(ui, "Bundle", &bundle);
        ui.add_space(space::MD);
        path_row(ui, "State", &state);
        ui.add_space(space::MD);
        path_row(ui, "Checkout", &checkout);

        ui.add_space(space::LG);
        if w::ghost_button(ui, "Copy paths", true).clicked() {
            ui.ctx().copy_text(format!("{bundle}\n{state}\n{checkout}"));
        }
    }

    fn settings_shortcuts(&mut self, ui: &mut Ui) {
        for (keys, action) in [
            (
                "Ctrl + 1 / 2 / 3",
                "Switch between Inject, Logs and Settings",
            ),
            ("Ctrl + R", "Rescan for Minecraft processes"),
            ("Tab / Shift + Tab", "Move focus between controls"),
            ("Enter / Space", "Activate the focused control"),
            ("Esc", "Close the window"),
        ] {
            shortcut_row(ui, keys, action);
            ui.add_space(space::MD);
        }
    }

    fn settings_about(&mut self, ui: &mut Ui) {
        let pal = palette();
        ui.horizontal(|ui| {
            let (mark, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
            icons::draw(ui.painter(), Icon::Bolt, mark, pal.accent, 1.6);
            ui.add_space(space::MD);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("OpenVape")
                        .font(display_font())
                        .color(pal.text),
                );
                ui.label(
                    RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                        .font(caption_font())
                        .color(pal.text_mute),
                );
            });
        });
        ui.add_space(space::LG);
        ui.label(
            RichText::new(
                "A minimalist native Linux launcher for the Vape 4.21 agent. It starts the +                 local service, finds your Minecraft JVM and injects the agent through +                 HotSpot Attach or the native ptrace path.",
            )
            .font(caption_font())
            .color(pal.text_dim),
        );
        ui.add_space(space::LG);
        info_row(ui, "Interface", "egui / eframe (native Rust, no web stack)");
        info_row(ui, "License", "CC0-1.0");
    }
}

fn state_visual(state: &ServiceState, pal: crate::ui::design::Palette) -> (Color32, bool) {
    match state {
        ServiceState::Running | ServiceState::External => (pal.green, false),
        ServiceState::Starting | ServiceState::Building(_) => (pal.amber, true),
        ServiceState::Failed(_) => (pal.red, false),
        ServiceState::Stopped | ServiceState::Missing => (pal.text_mute, false),
    }
}

fn info_row(ui: &mut Ui, key: &str, value: &str) {
    let pal = palette();
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(120.0, 20.0), |ui| {
            ui.label(RichText::new(key).font(caption_font()).color(pal.text_mute));
        });
        ui.label(
            RichText::new(value)
                .font(caption_font())
                .color(pal.text_dim),
        );
    });
}

fn path_row(ui: &mut Ui, key: &str, value: &str) {
    let pal = palette();
    ui.vertical(|ui| {
        ui.label(RichText::new(key).font(caption_font()).color(pal.text_mute));
        ui.add_space(space::XS);
        ui.label(
            RichText::new(value)
                .font(FontId::new(
                    crate::ui::design::text::MONO,
                    egui::FontFamily::Monospace,
                ))
                .color(pal.text_dim),
        );
    });
}

fn shortcut_row(ui: &mut Ui, keys: &str, action: &str) {
    let pal = palette();
    ui.horizontal(|ui| {
        ui.allocate_ui(Vec2::new(190.0, 20.0), |ui| {
            ui.label(RichText::new(keys).font(caption_font()).color(pal.text));
        });
        ui.label(
            RichText::new(action)
                .font(caption_font())
                .color(pal.text_mute),
        );
    });
}

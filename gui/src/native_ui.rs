//! Native GTK presentation. The service and injection workers stay in `app`.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use crate::app::App;
use crate::domain::config::ThemeMode;
use crate::domain::injection::{InjectMode, Phase};
use crate::domain::service::{self, DEFAULT_HTTP_PORT, DEFAULT_ZEUS_PORT};
use crate::services::process::LogKind;

const CSS: &str = r#"
window { background: @window_bg_color; }
.sidebar { background: @sidebar_bg_color; border-right: 1px solid alpha(@borders, .55); }
.sidebar-brand { font-size: 19px; font-weight: 800; letter-spacing: -.025em; }
.sidebar-caption { color: @insensitive_fg_color; font-size: 11px; letter-spacing: .08em; }
.nav-button { border-radius: 10px; padding: 10px 13px; }
.nav-button.active { background: alpha(@accent_bg_color, .16); color: @accent_color; font-weight: 700; }
.page-title { font-size: 30px; font-weight: 800; letter-spacing: -.04em; }
.page-subtitle { color: @insensitive_fg_color; }
.section-title { font-size: 16px; font-weight: 700; }
.eyebrow { font-size: 11px; font-weight: 700; letter-spacing: .1em; color: @insensitive_fg_color; }
.target-pane { background: alpha(@card_bg_color, .5); border-right: 1px solid alpha(@borders, .45); }
.target-row { border-radius: 12px; padding: 10px 12px; }
.target-row:hover { background: alpha(@accent_bg_color, .08); }
.target-row.selected { background: alpha(@accent_bg_color, .16); }
.target-icon { border-radius: 12px; background: alpha(@accent_bg_color, .13); color: @accent_color; padding: 11px; }
.surface-card { background: @card_bg_color; border: 1px solid alpha(@borders, .6); border-radius: 14px; padding: 18px; }
.detail-name { font-size: 24px; font-weight: 750; letter-spacing: -.03em; }
.meta { color: @insensitive_fg_color; font-size: 12px; }
.mono { font-family: monospace; }
.status-good { color: #2b9b66; }
.status-warn { color: #c98622; }
.status-error { color: #d14b50; }
.log-view { background: transparent; font-family: monospace; font-size: 12px; }
.pill { border-radius: 100px; padding: 4px 9px; background: alpha(@accent_bg_color, .13); color: @accent_color; font-size: 11px; font-weight: 700; }
"#;

pub fn run() {
    let application = adw::Application::builder()
        .application_id("io.github.openvape.OpenVape")
        .build();
    application.connect_activate(build_window);
    application.run();
}

fn build_window(application: &adw::Application) {
    let app = Rc::new(RefCell::new(App::new()));
    let style = adw::StyleManager::default();
    apply_theme(app.borrow().settings.theme, &style);
    let provider = gtk::CssProvider::new();
    provider.load_from_data(CSS);
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("GTK display"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let window = adw::ApplicationWindow::builder()
        .application(application)
        .title("OpenVape")
        .default_width(1050)
        .default_height(700)
        .build();
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&gtk::Label::new(Some("OpenVape"))));
    toolbar.add_top_bar(&header);
    window.set_content(Some(&toolbar));

    let layout = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    toolbar.set_content(Some(&layout));
    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    layout.append(&sidebar(&stack));
    layout.append(&stack);

    let (inject_page, target_list, detail, inject_button, service_label, banner) =
        inject_page(&app);
    stack.add_named(&inject_page, Some("inject"));
    let (logs_page, logs_buffer, logs_search) = logs_page(&app);
    stack.add_named(&logs_page, Some("logs"));
    let (settings, service_row, java_row, service_button) = settings_page(&app, &style);
    stack.add_named(&settings, Some("settings"));
    stack.set_visible_child_name("inject");

    let refresh = gtk::Button::from_icon_name("view-refresh-symbolic");
    refresh.set_tooltip_text(Some("Scan for Minecraft processes"));
    header.pack_end(&refresh);
    let model = app.clone();
    refresh.connect_clicked(move |_| model.borrow_mut().scan());

    let model = app.clone();
    let detail_for_click = detail.clone();
    inject_button.connect_clicked(move |_| {
        model.borrow_mut().start_injection();
        render_detail(&model, &detail_for_click);
    });

    let model = app.clone();
    window.connect_close_request(move |_| {
        model.borrow_mut().shutdown();
        glib::Propagation::Proceed
    });

    let refresh_app = app.clone();
    let mut prior_targets = String::new();
    let mut prior_logs = String::new();
    glib::timeout_add_local(Duration::from_millis(450), move || {
        {
            let mut model = refresh_app.borrow_mut();
            model.pump();
            model.poll_jobs();
            model.tick();
        }
        let snapshot = {
            let model = refresh_app.borrow();
            format!(
                "{:?}:{:?}:{:?}",
                model.target_list, model.selected, model.outcomes
            )
        };
        if snapshot != prior_targets {
            render_targets(&refresh_app, &target_list, &detail);
            prior_targets = snapshot;
        }
        render_status(&refresh_app, &inject_button, &service_label, &banner);
        {
            let model = refresh_app.borrow();
            let service_text =
                service::describe(&model.service_state, DEFAULT_HTTP_PORT, DEFAULT_ZEUS_PORT);
            if service_row.subtitle().as_deref() != Some(service_text.as_str()) {
                service_row.set_subtitle(&service_text);
            }
            let java_text = model
                .service_java
                .as_ref()
                .map(|runtime| runtime.describe())
                .unwrap_or_else(|| {
                    if model.java_ready {
                        "No Java 17+ runtime found".to_string()
                    } else {
                        "Detecting Java…".to_string()
                    }
                });
            if java_row.subtitle().as_deref() != Some(java_text.as_str()) {
                java_row.set_subtitle(&java_text);
            }
            let action = if model.service_state.is_alive() {
                "Stop"
            } else {
                "Start"
            };
            if service_button.label().as_deref() != Some(action) {
                service_button.set_label(action);
            }
            service_button.set_sensitive(
                !model.service_state.is_busy()
                    && (model.service_state.is_alive() || model.service_java.is_some()),
            );
        }
        let query = logs_search.text().to_lowercase();
        let log_key = format!("{}:{query}", refresh_app.borrow().log.revision());
        if log_key != prior_logs {
            let lines = refresh_app.borrow().log.snapshot();
            let body = lines
                .iter()
                .filter(|line| {
                    query.is_empty()
                        || line.text.to_lowercase().contains(&query)
                        || line.tag.to_lowercase().contains(&query)
                })
                .map(|line| format!("{:>8}  {}", line.tag, line.text))
                .collect::<Vec<_>>()
                .join("\n");
            logs_buffer.set_text(&body);
            prior_logs = log_key;
        }
        glib::ControlFlow::Continue
    });

    window.present();
}

fn sidebar(stack: &gtk::Stack) -> gtk::Box {
    let side = gtk::Box::new(gtk::Orientation::Vertical, 8);
    side.set_width_request(160);
    side.set_margin_top(24);
    side.set_margin_bottom(18);
    side.set_margin_start(16);
    side.set_margin_end(16);
    side.add_css_class("sidebar");
    let brand = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    brand.set_margin_bottom(24);
    let logo = gtk::Image::from_icon_name("applications-games-symbolic");
    logo.set_pixel_size(30);
    logo.add_css_class("accent");
    brand.append(&logo);
    let names = gtk::Box::new(gtk::Orientation::Vertical, 0);
    names.append(&label("OpenVape", "sidebar-brand"));
    names.append(&label("GAME CLIENT", "sidebar-caption"));
    brand.append(&names);
    side.append(&brand);
    side.append(&label("WORKSPACE", "eyebrow"));

    let buttons = Rc::new(RefCell::new(Vec::<gtk::Button>::new()));
    for (name, icon, page) in [
        ("Minecraft", "applications-games-symbolic", "inject"),
        ("Activity", "utilities-terminal-symbolic", "logs"),
        ("Settings", "emblem-system-symbolic", "settings"),
    ] {
        let button = gtk::Button::new();
        button.add_css_class("flat");
        button.add_css_class("nav-button");
        button.set_halign(gtk::Align::Fill);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(&gtk::Image::from_icon_name(icon));
        row.append(&label(name, ""));
        button.set_child(Some(&row));
        if page == "inject" {
            button.add_css_class("active");
        }
        let target = stack.clone();
        let peers = buttons.clone();
        button.connect_clicked(move |clicked| {
            target.set_visible_child_name(page);
            for peer in peers.borrow().iter() {
                peer.remove_css_class("active");
            }
            clicked.add_css_class("active");
        });
        buttons.borrow_mut().push(button.clone());
        side.append(&button);
    }
    let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    spacer.set_vexpand(true);
    side.append(&spacer);
    let version = format!("VERSION {}", env!("CARGO_PKG_VERSION"));
    side.append(&label(&version, "sidebar-caption"));
    side
}

fn inject_page(
    app: &Rc<RefCell<App>>,
) -> (
    gtk::Box,
    gtk::Box,
    gtk::Box,
    gtk::Button,
    gtk::Label,
    adw::Banner,
) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let banner =
        adw::Banner::new("The injection bundle is missing. Build it to inject into Minecraft.");
    banner.set_button_label(Some("Build bundle"));
    let model = app.clone();
    banner.connect_button_clicked(move |_| model.borrow_mut().start_bundle_build());
    page.append(&banner);
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    heading.set_margin_start(32);
    heading.set_margin_end(32);
    heading.set_margin_top(28);
    heading.set_margin_bottom(24);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 3);
    titles.append(&label("Minecraft", "page-title"));
    titles.append(&label(
        "Choose a running client and load OpenVape.",
        "page-subtitle",
    ));
    heading.append(&titles);
    page.append(&heading);

    let split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    split.set_vexpand(true);
    let left = gtk::Box::new(gtk::Orientation::Vertical, 12);
    left.set_width_request(230);
    left.set_margin_start(24);
    left.set_margin_end(24);
    left.set_margin_top(16);
    left.add_css_class("target-pane");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&label("CLIENTS", "eyebrow"));
    left.append(&row);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search clients or PID"));
    left.append(&search);
    let list_scroll = gtk::ScrolledWindow::new();
    list_scroll.set_vexpand(true);
    let target_list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    list_scroll.set_child(Some(&target_list));
    left.append(&list_scroll);
    split.append(&left);
    let detail_wrap = gtk::ScrolledWindow::new();
    detail_wrap.set_hexpand(true);
    let detail = gtk::Box::new(gtk::Orientation::Vertical, 18);
    detail.set_margin_start(36);
    detail.set_margin_end(36);
    detail.set_margin_top(20);
    detail.set_margin_bottom(30);
    detail_wrap.set_child(Some(&detail));
    split.append(&detail_wrap);
    page.append(&split);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    footer.set_margin_start(32);
    footer.set_margin_end(32);
    footer.set_margin_top(14);
    footer.set_margin_bottom(18);
    footer.append(&gtk::Image::from_icon_name("network-server-symbolic"));
    let service_label = label("Checking local service…", "meta");
    service_label.set_hexpand(true);
    footer.append(&service_label);
    let inject_button = gtk::Button::with_label("Inject into client");
    inject_button.add_css_class("suggested-action");
    inject_button.set_sensitive(false);
    footer.append(&inject_button);
    page.append(&footer);

    let model = app.clone();
    let list = target_list.clone();
    let detail_copy = detail.clone();
    search.connect_search_changed(move |field| {
        model.borrow_mut().query = field.text().to_string();
        render_targets(&model, &list, &detail_copy);
    });
    (
        page,
        target_list,
        detail,
        inject_button,
        service_label,
        banner,
    )
}

fn render_targets(app: &Rc<RefCell<App>>, list: &gtk::Box, detail: &gtk::Box) {
    clear(list);
    let (targets, selected, query, outcomes, scanning) = {
        let model = app.borrow();
        (
            model.target_list.clone(),
            model.selected,
            model.query.to_lowercase(),
            model.outcomes.clone(),
            model.targets_scanning,
        )
    };
    let mut shown = 0;
    for target in targets {
        if !query.is_empty()
            && !target.kind.to_lowercase().contains(&query)
            && !target.pid.to_string().contains(&query)
        {
            continue;
        }
        shown += 1;
        let button = gtk::Button::new();
        button.add_css_class("flat");
        button.add_css_class("target-row");
        if selected == Some(target.pid) {
            button.add_css_class("selected");
        }
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let icon = gtk::Image::from_icon_name("applications-games-symbolic");
        icon.add_css_class("target-icon");
        row.append(&icon);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 3);
        text.append(&label(target.kind, "section-title"));
        text.append(&label(&format!("Process {}", target.pid), "meta"));
        text.set_hexpand(true);
        row.append(&text);
        if let Some(outcome) = outcomes.get(&target.pid) {
            let badge = gtk::Image::from_icon_name(match outcome.phase {
                Phase::Verified => "emblem-ok-symbolic",
                Phase::Failed => "dialog-error-symbolic",
                _ => "content-loading-symbolic",
            });
            row.append(&badge);
        }
        button.set_child(Some(&row));
        let model = app.clone();
        let list_copy = list.clone();
        let detail_copy = detail.clone();
        let pid = target.pid;
        button.connect_clicked(move |_| {
            model.borrow_mut().selected = Some(pid);
            render_targets(&model, &list_copy, &detail_copy);
        });
        list.append(&button);
    }
    if shown == 0 {
        let message = if scanning {
            "Scanning for clients…"
        } else if query.is_empty() {
            "No Minecraft clients found"
        } else {
            "No matching clients"
        };
        let empty = label(message, "page-subtitle");
        empty.set_margin_top(32);
        list.append(&empty);
    }
    render_detail(app, detail);
}

fn render_detail(app: &Rc<RefCell<App>>, detail: &gtk::Box) {
    clear(detail);
    let model = app.borrow();
    let Some(target) = model.selected_target() else {
        let empty = gtk::Box::new(gtk::Orientation::Vertical, 14);
        empty.set_valign(gtk::Align::Center);
        empty.set_vexpand(true);
        let icon = gtk::Image::from_icon_name("applications-games-symbolic");
        icon.set_pixel_size(48);
        icon.set_halign(gtk::Align::Start);
        icon.add_css_class("dim-label");
        empty.append(&icon);
        empty.append(&label("Ready when you are", "detail-name"));
        empty.append(&label(
            "Start Minecraft and choose a running client to see its details.",
            "page-subtitle",
        ));
        detail.append(&empty);
        return;
    };
    detail.append(&label("SELECTED CLIENT", "eyebrow"));
    detail.append(&label(target.kind, "detail-name"));
    detail.append(&label(
        &format!("Process ID {}", target.pid),
        "page-subtitle",
    ));

    let card = gtk::Box::new(gtk::Orientation::Vertical, 16);
    card.add_css_class("surface-card");
    card.set_margin_top(8);
    card.append(&label("Client details", "section-title"));
    card.append(&info_line("Executable", &target.exe.display().to_string()));
    card.append(&info_line(
        "Attach API",
        if target.attach_disabled {
            "Disabled by client"
        } else {
            "Available"
        },
    ));
    card.append(&info_line("Injection mode", model.inject_mode.label()));
    detail.append(&card);

    if target.attach_disabled && target.kind == "Lunar Client" {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
        card.add_css_class("surface-card");
        card.append(&label("Lunar Client blocks the Attach API", "section-title"));
        card.append(&label(
            "Lunar 3.8 launches the game with -XX:+DisableAttachMechanism unless \
             settings.enableAttach is true. Enable it once, then relaunch the game.",
            "page-subtitle",
        ));
        let button = gtk::Button::with_label("Enable Lunar attach");
        button.add_css_class("suggested-action");
        button.set_halign(gtk::Align::Start);
        let state = app.clone();
        let detail_copy = detail.clone();
        button.connect_clicked(move |_| {
            let path = crate::services::lunar::settings_path();
            let (kind, text) = match crate::services::lunar::enable_attach(&path) {
                Ok(outcome) => {
                    let detail_text = if outcome.wrote() {
                        "Lunar Client will keep the attach mechanism on the next launch. Quit the \
                         launcher and the game, relaunch, then inject again."
                            .to_string()
                    } else {
                        "Lunar Client already allows attach; restart the game if it was launched \
                         before this change."
                            .to_string()
                    };
                    (LogKind::Good, format!("{} · {detail_text}", outcome.message()))
                }
                Err(error) => (LogKind::Error, error),
            };
            {
                let mut model = state.borrow_mut();
                model.log.push("inject", kind, text.clone());
                model.status = Some((kind, text));
            }
            render_detail(&state, &detail_copy);
        });
        card.append(&button);
        detail.append(&card);
    }

    if let Some(outcome) = model.outcomes.get(&target.pid) {
        let status = gtk::Box::new(gtk::Orientation::Vertical, 8);
        status.add_css_class("surface-card");
        let heading = label(outcome.phase.label(), "section-title");
        heading.add_css_class(match outcome.phase {
            Phase::Verified => "status-good",
            Phase::Failed => "status-error",
            _ => "status-warn",
        });
        status.append(&heading);
        status.append(&label(&outcome.message, "page-subtitle"));
        let progress = gtk::ProgressBar::new();
        progress.set_fraction(outcome.phase.progress() as f64);
        status.append(&progress);
        detail.append(&status);
    }
    if let Some((kind, text)) = &model.status {
        let state = label(text, "page-subtitle");
        if matches!(kind, LogKind::Error) {
            state.add_css_class("status-error");
        }
        detail.append(&state);
    }
}

fn render_status(
    app: &Rc<RefCell<App>>,
    button: &gtk::Button,
    service: &gtk::Label,
    banner: &adw::Banner,
) {
    let model = app.borrow();
    let ready = model.can_inject()
        && model.inject_job.is_none()
        && !model.injection_phase().is_some_and(Phase::is_active);
    button.set_sensitive(ready);
    button.set_label(if model.inject_job.is_some() {
        "Injecting…"
    } else {
        "Inject into client"
    });
    service.set_text(&format!(
        "Local service · {}",
        service::describe(&model.service_state, DEFAULT_HTTP_PORT, DEFAULT_ZEUS_PORT)
    ));
    let missing = !model.artifacts.as_ref().is_some_and(|items| items.ready());
    banner.set_revealed(missing);
    if missing {
        banner.set_title(if model.bundle_building {
            "Building the injection bundle…"
        } else {
            "The injection bundle is missing. Build it to inject into Minecraft."
        });
    }
}

fn logs_page(app: &Rc<RefCell<App>>) -> (gtk::Box, gtk::TextBuffer, gtk::SearchEntry) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 16);
    page.set_margin_start(32);
    page.set_margin_end(32);
    page.set_margin_top(28);
    page.set_margin_bottom(28);
    page.append(&label("Activity", "page-title"));
    page.append(&label(
        "Service, build, and injection events in one place.",
        "page-subtitle",
    ));
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Filter activity"));
    search.set_hexpand(true);
    toolbar.append(&search);
    let clear_button = gtk::Button::from_icon_name("edit-clear-all-symbolic");
    clear_button.set_tooltip_text(Some("Clear activity"));
    let model = app.clone();
    clear_button.connect_clicked(move |_| model.borrow().log.clear());
    toolbar.append(&clear_button);
    page.append(&toolbar);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.add_css_class("surface-card");
    let view = gtk::TextView::new();
    view.set_editable(false);
    view.set_cursor_visible(false);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.add_css_class("log-view");
    let buffer = view.buffer();
    scroll.set_child(Some(&view));
    page.append(&scroll);
    (page, buffer, search)
}

fn settings_page(
    app: &Rc<RefCell<App>>,
    style: &adw::StyleManager,
) -> (
    gtk::ScrolledWindow,
    adw::ActionRow,
    adw::ActionRow,
    gtk::Button,
) {
    let scroll = gtk::ScrolledWindow::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 22);
    content.set_margin_start(40);
    content.set_margin_end(40);
    content.set_margin_top(28);
    content.set_margin_bottom(36);
    content.append(&label("Settings", "page-title"));
    content.append(&label(
        "Choose how OpenVape starts and connects.",
        "page-subtitle",
    ));

    let preferences = adw::PreferencesGroup::new();
    preferences.set_title("Injection");
    let force = adw::SwitchRow::new();
    force.set_title("Force attach by default");
    force.set_subtitle("Use native ptrace injection when Attach is disabled");
    force.set_active(app.borrow().settings.force_attach);
    let model = app.clone();
    force.connect_active_notify(move |row| {
        let mut state = model.borrow_mut();
        state.settings.force_attach = row.is_active();
        state.inject_mode = InjectMode::from(row.is_active());
        state.settings.save();
    });
    preferences.add(&force);
    let auto = adw::SwitchRow::new();
    auto.set_title("Build missing components automatically");
    auto.set_subtitle("Prepare the local service when it is not installed");
    auto.set_active(app.borrow().settings.auto_build);
    let model = app.clone();
    auto.connect_active_notify(move |row| {
        let mut state = model.borrow_mut();
        state.settings.auto_build = row.is_active();
        state.settings.save();
    });
    preferences.add(&auto);
    content.append(&preferences);

    let appearance = adw::PreferencesGroup::new();
    appearance.set_title("Appearance");
    let theme = adw::ComboRow::new();
    theme.set_title("Color scheme");
    let themes = gtk::StringList::new(&["System", "Light", "Dark"]);
    theme.set_model(Some(&themes));
    theme.set_selected(match app.borrow().settings.theme {
        ThemeMode::System => 0,
        ThemeMode::Light => 1,
        ThemeMode::Dark => 2,
    });
    let model = app.clone();
    let style = style.clone();
    theme.connect_selected_notify(move |row| {
        let mode = match row.selected() {
            1 => ThemeMode::Light,
            2 => ThemeMode::Dark,
            _ => ThemeMode::System,
        };
        model.borrow_mut().settings.theme = mode;
        model.borrow().settings.save();
        apply_theme(mode, &style);
    });
    appearance.add(&theme);
    content.append(&appearance);

    let service_group = adw::PreferencesGroup::new();
    service_group.set_title("Local service");
    let service_row = adw::ActionRow::new();
    service_row.set_title("Service process");
    service_row.set_subtitle("HTTP on 127.0.0.1:8080 · Zeus on 127.0.0.1:8091");
    let service_button = gtk::Button::with_label("Start / Stop");
    service_button.set_valign(gtk::Align::Center);
    let model = app.clone();
    service_button.connect_clicked(move |_| {
        let mut state = model.borrow_mut();
        if state.service_state.is_alive() {
            state.stop_service();
        } else if let Some(jar) = state.service_jar.clone() {
            state.start_service(jar);
        } else {
            state.start_service_build();
        }
    });
    service_row.add_suffix(&service_button);
    service_group.add(&service_row);
    let java = adw::ActionRow::new();
    java.set_title("Java runtime");
    java.set_subtitle(
        app.borrow()
            .service_java
            .as_ref()
            .map(|runtime| runtime.describe())
            .as_deref()
            .unwrap_or("Detecting Java…"),
    );
    service_group.add(&java);
    content.append(&service_group);

    let files = adw::PreferencesGroup::new();
    files.set_title("Files and build");
    let bundle = adw::ActionRow::new();
    bundle.set_title("Injection bundle");
    bundle.set_subtitle(
        &app.borrow()
            .artifacts
            .as_ref()
            .map(|items| items.dir.display().to_string())
            .unwrap_or_else(|| "Bundle not found".to_string()),
    );
    let build_button = gtk::Button::with_label("Build");
    build_button.set_valign(gtk::Align::Center);
    let model = app.clone();
    build_button.connect_clicked(move |_| model.borrow_mut().start_bundle_build());
    bundle.add_suffix(&build_button);
    files.add(&bundle);
    let checkout = adw::ActionRow::new();
    checkout.set_title("Project checkout");
    checkout.set_subtitle(
        &app.borrow()
            .repo_root
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "Checkout not detected".to_string()),
    );
    files.add(&checkout);
    let state = adw::ActionRow::new();
    state.set_title("Injection state");
    state.set_subtitle(&crate::util::injection_state_dir().display().to_string());
    files.add(&state);
    content.append(&files);

    let about = adw::PreferencesGroup::new();
    about.set_title("About");
    let row = adw::ActionRow::new();
    row.set_title("OpenVape");
    row.set_subtitle(&format!(
        "Version {} · GTK 4 and libadwaita",
        env!("CARGO_PKG_VERSION")
    ));
    about.add(&row);
    content.append(&about);
    scroll.set_child(Some(&content));
    (scroll, service_row, java, service_button)
}

fn apply_theme(mode: ThemeMode, style: &adw::StyleManager) {
    style.set_color_scheme(match mode {
        ThemeMode::System => adw::ColorScheme::Default,
        ThemeMode::Light => adw::ColorScheme::ForceLight,
        ThemeMode::Dark => adw::ColorScheme::ForceDark,
    });
}

fn label(text: &str, class: &str) -> gtk::Label {
    let widget = gtk::Label::new(Some(text));
    widget.set_xalign(0.0);
    widget.set_wrap(true);
    if !class.is_empty() {
        widget.add_css_class(class);
    }
    widget
}

fn info_line(name: &str, value: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    let key = label(name, "meta");
    key.set_width_chars(14);
    row.append(&key);
    let val = label(value, "");
    val.set_selectable(true);
    val.set_hexpand(true);
    row.append(&val);
    row
}

fn clear(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

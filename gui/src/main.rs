//! OpenVape — a minimalist native Linux launcher for the Vape 4.21 agent.
//!
//! On start it brings up the local VapeService, lists the Minecraft JVMs that
//! this user owns, and injects the agent into the selected one using either
//! HotSpot's Attach API or the native `ptrace` injector — the same two paths
//! `tools/inject.sh` uses.

mod app;
mod cli;
mod inject;
mod runtime;
mod service;
mod targets;
mod theme;
mod ui;
mod util;

/// Hyprland can suspend an off-workspace Wayland surface while Glow is in an
/// EGL buffer swap.  That also stops winit from answering xdg-shell pings, so
/// Hyprland presents a false "Application Not Responding" dialog even though
/// the launcher has no blocked application work.  XWayland does not use that
/// suspended-surface path.
///
/// Keep an explicit winit backend choice authoritative for debugging and for
/// users who deliberately want native Wayland.
#[cfg(target_os = "linux")]
fn select_window_backend() {
    let running_on_hyprland = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some();
    let xwayland_available = std::env::var_os("DISPLAY").is_some();
    let selected_backend = std::env::var_os("WINIT_UNIX_BACKEND");
    let prefer_x11 = selected_backend
        .as_deref()
        .map_or(running_on_hyprland, |backend| backend == "x11");

    if prefer_x11 && xwayland_available {
        std::env::set_var("WINIT_UNIX_BACKEND", "x11");
        // winit 0.30 prefers Wayland whenever both display variables exist;
        // removing it from this process makes the X11 choice unambiguous.
        std::env::remove_var("WAYLAND_DISPLAY");
    }
}

#[cfg(not(target_os = "linux"))]
fn select_window_backend() {}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cli::dispatch(&args) {
        std::process::exit(code);
    }

    select_window_backend();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OpenVape")
            .with_app_id("openvape")
            .with_inner_size([760.0, 500.0])
            .with_min_inner_size([640.0, 420.0])
            .with_decorations(false)
            .with_resizable(true),
        ..Default::default()
    };

    eframe::run_native(
        "OpenVape",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

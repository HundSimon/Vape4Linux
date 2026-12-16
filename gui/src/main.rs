//! OpenVape's GTK/libadwaita desktop client and headless launcher.

mod app;
mod cli;
mod domain;
mod native_ui;
mod services;
mod util;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cli::dispatch(&args) {
        std::process::exit(code);
    }
    native_ui::run();
}

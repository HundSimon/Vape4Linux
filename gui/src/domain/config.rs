//! User settings, persisted as human-readable JSON under the XDG config dir.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Which colour scheme the window follows.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Follow the desktop's own preference.
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

/// Everything the user can change. Every field has a sensible default, so a
/// missing or partial file still loads.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    /// Explicit java binary, used when discovery picks the wrong runtime.
    pub java_path: Option<String>,
    /// Start in ptrace (Force) mode instead of the HotSpot Attach API.
    pub force_attach: bool,
    /// Clone and build the service/bundle when they are missing.
    pub auto_build: bool,
    pub theme: ThemeMode,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            java_path: None,
            force_attach: false,
            auto_build: true,
            theme: ThemeMode::System,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

fn path() -> PathBuf {
    crate::util::config_path()
}

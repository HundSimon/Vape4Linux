//! Font discovery and installation.
//!
//! A system sans face is preferred so the launcher matches the desktop rather
//! than bundling a font. The search is bounded and runs once, at startup,
//! before the first frame is drawn.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

const SANS: &[&str] = &[
    "NotoSans-Regular",
    "Inter-Regular",
    "InterVariable",
    "DejaVuSans",
    "LiberationSans-Regular",
];
const SANS_SEMIBOLD: &[&str] = &[
    "NotoSans-SemiBold",
    "Inter-SemiBold",
    "NotoSans-Medium",
    "Inter-Medium",
    "DejaVuSans-Bold",
    "LiberationSans-Bold",
];
const MONO: &[&str] = &[
    "NotoSansMono-Regular",
    "JetBrainsMono-Regular",
    "FiraMono-Regular",
    "DejaVuSansMono",
    "LiberationMono-Regular",
];

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut families = fonts.families.clone();

    let proportional_fallback = families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    // Named families need at least one entry, so fall back to the proportional
    // stack when a dedicated semibold face is unavailable.
    let medium_name = match resolve(SANS_SEMIBOLD) {
        Some(bytes) => {
            let name = "openvape-sans-semibold".to_string();
            fonts
                .font_data
                .insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
            name
        }
        None => proportional_fallback
            .first()
            .cloned()
            .unwrap_or_else(|| "Ubuntu-Light".to_string()),
    };

    if let Some(bytes) = resolve(SANS) {
        let name = "openvape-sans".to_string();
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = families.get_mut(&FontFamily::Proportional) {
            list.insert(0, name.clone());
        }
        if let Some(list) = families.get_mut(&FontFamily::Monospace) {
            list.push(name);
        }
    }

    let mut medium_stack = vec![medium_name];
    medium_stack.extend(proportional_fallback.iter().cloned());
    families.insert(
        FontFamily::Name("openvape-medium".into()),
        medium_stack.clone(),
    );
    families.insert(FontFamily::Name("openvape-bold".into()), medium_stack);

    if let Some(bytes) = resolve(MONO) {
        let name = "openvape-mono".to_string();
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = families.get_mut(&FontFamily::Monospace) {
            list.insert(0, name);
        }
    }

    fonts.families = families;
    ctx.set_fonts(fonts);
}

fn resolve(stems: &[&str]) -> Option<Vec<u8>> {
    for stem in stems {
        if let Some(path) = search(stem) {
            if let Ok(bytes) = std::fs::read(&path) {
                return Some(bytes);
            }
        }
    }
    None
}

fn search(stem: &str) -> Option<PathBuf> {
    let lowered = stem.to_lowercase();
    let roots = [
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
        PathBuf::from("/usr/share/fonts/TTF"),
        PathBuf::from("/usr/share/fonts/OTF"),
        crate::util::home_dir().join(".local/share/fonts"),
        crate::util::home_dir().join(".fonts"),
    ];
    for root in roots {
        if let Some(found) = walk(&root, &lowered, 0) {
            return Some(found);
        }
    }
    None
}

fn walk(dir: &Path, stem: &str, depth: usize) -> Option<PathBuf> {
    if depth > 4 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut files: Vec<PathBuf> = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        } else {
            files.push(path);
        }
    }
    // An exact stem always wins over a prefix match, and a shallow file always
    // wins over descending further.
    for wanted in [true, false] {
        for path in &files {
            if !is_font(path) {
                continue;
            }
            let name = path
                .file_stem()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let matches = if wanted {
                name == stem
            } else {
                name.starts_with(stem)
            };
            if matches {
                return Some(path.clone());
            }
        }
    }
    for dir in dirs {
        if let Some(found) = walk(&dir, stem, depth + 1) {
            return Some(found);
        }
    }
    None
}

fn is_font(path: &Path) -> bool {
    matches!(
        path.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .as_deref(),
        Some("ttf" | "otf")
    )
}

//! Discovering a usable Java runtime.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::home_dir;

/// A Java runtime, with the major version we detected for it.
#[derive(Clone, Debug)]
pub struct JavaRuntime {
    pub path: PathBuf,
    pub major: u32,
    pub origin: String,
}

impl JavaRuntime {
    pub fn describe(&self) -> String {
        format!("Java {} · {}", self.major, self.origin)
    }
}

/// Runs java -version and extracts the feature release.
pub fn probe_java(path: &Path) -> Option<u32> {
    let output = Command::new(path).arg("-version").output().ok()?;
    let mut text = String::from_utf8_lossy(&output.stderr).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stdout));

    let start = text.find('"')? + 1;
    let rest = &text[start..];
    let end = rest.find('"').unwrap_or(rest.len());
    let version = &rest[..end];

    // "17.0.9", "21", "1.8.0_301"
    let mut parts = version.split(['.', '_', '-']);
    let first = parts.next()?;
    let major: u32 = first.parse().ok()?;
    if major == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(major)
    }
}

/// Every java binary we know how to find, in rough preference order.
fn candidates() -> Vec<(PathBuf, String)> {
    let mut found: Vec<(PathBuf, String)> = Vec::new();

    if let Some(home) = std::env::var_os("JAVA_HOME") {
        let candidate = PathBuf::from(home).join("bin/java");
        if candidate.is_file() {
            found.push((candidate, "JAVA_HOME".to_string()));
        }
    }

    let mut system: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/usr/lib/jvm") {
        for entry in entries.flatten() {
            let candidate = entry.path().join("bin/java");
            if candidate.is_file() {
                system.push(candidate);
            }
        }
    }
    // Prefer the JDKs Gradle 8.8 can actually run on.
    system.sort_by_key(|path| {
        let text = path.to_string_lossy().to_lowercase();
        if text.contains("17") {
            0
        } else if text.contains("21") {
            1
        } else if text.contains("19") || text.contains("20") {
            2
        } else {
            3
        }
    });
    for path in system {
        let origin = path
            .parent()
            .and_then(|p| p.parent())
            .map(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| p.display().to_string())
            })
            .unwrap_or_else(|| path.display().to_string());
        found.push((path, format!("/usr/lib/jvm/{origin}")));
    }

    // Launcher-provided runtimes are a good fallback for the attach injector.
    let launcher_roots = [
        home_dir().join(".local/share/FjordLauncher/java"),
        home_dir().join(".local/share/PrismLauncher/java"),
    ];
    for root in launcher_roots {
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("bin/java");
                if candidate.is_file() {
                    found.push((candidate, "launcher runtime".to_string()));
                }
            }
        }
    }

    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(':') {
            let candidate = Path::new(dir).join("java");
            if candidate.is_file() {
                found.push((candidate, "PATH".to_string()));
                break;
            }
        }
    }

    found
}

/// Picks the best available JVM.
///
/// min is required; max exists because Gradle 8.8 refuses to run on newer
/// releases even though the service itself is happy on them.
pub fn discover_java(min: u32, max: Option<u32>) -> Option<JavaRuntime> {
    let mut best: Option<JavaRuntime> = None;
    for (path, origin) in candidates() {
        let Some(major) = probe_java(&path) else {
            continue;
        };
        if major < min {
            continue;
        }
        let in_range = max.is_none_or(|max| major <= max);
        let runtime = JavaRuntime {
            path,
            major,
            origin,
        };
        if in_range {
            return Some(runtime);
        }
        // Remember an out-of-range runtime so the caller can still try it.
        if best
            .as_ref()
            .is_none_or(|current| runtime.major < current.major)
        {
            best = Some(runtime);
        }
    }
    best
}

pub fn probe_java_path(path: &Path) -> Option<JavaRuntime> {
    let major = probe_java(path)?;
    Some(JavaRuntime {
        path: path.to_path_buf(),
        major,
        origin: "configured".to_string(),
    })
}

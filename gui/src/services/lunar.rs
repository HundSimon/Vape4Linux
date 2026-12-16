//! Lunar Client launcher settings that decide whether the game JVM accepts a
//! HotSpot Attach.
//!
//! Lunar 3.7 started spawning the game with `-XX:+DisableAttachMechanism`
//! (plus `_JAVA_OPTIONS`, `JAVA_TOOL_OPTIONS` and `JDK_JAVA_OPTIONS` set to the
//! same value) whenever its own `settings.enableAttach` store entry is false.
//! Lunar 3.8 rewrites `launcher.json` during its settings migration and the key
//! is absent in a migrated profile, so the flag is silently applied again and
//! every attach-based injection fails with AttachNotSupportedException.
//!
//! This module reads and repairs exactly that one entry while leaving the rest
//! of the file byte-for-byte intact.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Relative location of the store Lunar keeps its launcher settings in.
const SETTINGS_RELATIVE: &str = ".lunarclient/settings/launcher.json";

/// Store key that disables the JVM attach mechanism when it is false.
const KEY: &str = "enableAttach";

/// Result of a repair attempt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repair {
    /// The key was absent and has been added.
    Added,
    /// The key existed with `false` and has been flipped.
    Enabled,
    /// The key was already true; nothing was written.
    AlreadyEnabled,
}

impl Repair {
    pub fn message(self) -> &'static str {
        match self {
            Self::Added => "Added settings.enableAttach = true to the Lunar Client settings",
            Self::Enabled => "Changed settings.enableAttach to true in the Lunar Client settings",
            Self::AlreadyEnabled => "Lunar Client already allows attach (settings.enableAttach = true)",
        }
    }

    /// True when the on-disk file changed, so the game must be restarted.
    pub fn wrote(self) -> bool {
        !matches!(self, Self::AlreadyEnabled)
    }
}

/// `~/.lunarclient/settings/launcher.json`.
pub fn settings_path() -> PathBuf {
    crate::util::home_dir().join(SETTINGS_RELATIVE)
}

/// Reads `settings.enableAttach`.
///
/// `Ok(None)` means the file exists but the key does not, which is the state a
/// migrated Lunar 3.8 profile is in: the flag is off.
pub fn attach_enabled(path: &Path) -> Result<Option<bool>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
    Ok(parsed
        .get("settings")
        .and_then(|settings| settings.get(KEY))
        .and_then(Value::as_bool))
}

/// Adds or flips `settings.enableAttach` so the next game launch keeps the
/// attach mechanism available.
pub fn enable_attach(path: &Path) -> Result<Repair, String> {
    if !path.exists() {
        return Err(format!(
            "Lunar Client settings were not found at {}; start the launcher once, then retry",
            path.display()
        ));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    let parsed: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
    let current = parsed
        .get("settings")
        .and_then(|settings| settings.get(KEY))
        .and_then(Value::as_bool);

    let repair = match current {
        Some(true) => return Ok(Repair::AlreadyEnabled),
        Some(false) => Repair::Enabled,
        None => Repair::Added,
    };

    let updated = set_enable_attach_text(&text, true)?;
    backup(path)?;
    write_replacing(path, &updated)?;

    // The launcher reads this file on start; make sure it really landed.
    match attach_enabled(path) {
        Ok(Some(true)) => Ok(repair),
        _ => Err(format!(
            "{} was rewritten but settings.enableAttach did not stick; is the Lunar Client launcher running?",
            path.display()
        )),
    }
}

/// Text-level edit that keeps Lunar's own formatting for every other key.
pub fn set_enable_attach_text(source: &str, enabled: bool) -> Result<String, String> {
    let parsed: Value = serde_json::from_str(source)
        .map_err(|error| format!("launcher.json is not valid JSON: {error}"))?;
    if !parsed.is_object() {
        return Err("launcher.json does not contain a JSON object".to_string());
    }
    let (open, close) = object_after_key(source, "settings")
        .ok_or_else(|| "launcher.json has no settings object".to_string())?;
    let literal = if enabled { "true" } else { "false" };
    let body = &source[open + 1..close];

    let updated = match key_value_span(source, open + 1, close) {
        Some((value_start, value_end)) => {
            let mut buffer = String::with_capacity(source.len() + 8);
            buffer.push_str(&source[..value_start]);
            buffer.push_str(literal);
            buffer.push_str(&source[value_end..]);
            buffer
        }
        None => {
            let indent = first_indent(body).unwrap_or("\t\t");
            let insertion = if body.trim().is_empty() {
                format!("\"{KEY}\": {literal}")
            } else {
                format!("\n{indent}\"{KEY}\": {literal},")
            };
            let mut buffer = String::with_capacity(source.len() + insertion.len());
            buffer.push_str(&source[..open + 1]);
            buffer.push_str(&insertion);
            buffer.push_str(&source[open + 1..]);
            buffer
        }
    };

    let verified: Value = serde_json::from_str(&updated)
        .map_err(|error| format!("the edited launcher.json would be invalid: {error}"))?;
    let stored = verified
        .get("settings")
        .and_then(|settings| settings.get(KEY))
        .and_then(Value::as_bool);
    if stored != Some(enabled) {
        return Err("the edited launcher.json did not store the attach setting".to_string());
    }
    Ok(updated)
}

/// Byte range of the object that follows `"<key>": {`.
fn object_after_key(source: &str, key: &str) -> Option<(usize, usize)> {
    let needle = format!("\"{key}\"");
    let start = source.find(&needle)?;
    let mut index = start + needle.len();
    let bytes = source.as_bytes();
    index = skip_space(bytes, index);
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    index = skip_space(bytes, index + 1);
    if bytes.get(index) != Some(&b'{') {
        return None;
    }
    let close = matching_brace(bytes, index)?;
    Some((index, close))
}

/// Byte range of the value of `<key>: <scalar>` inside `[start, end)`.
fn key_value_span(source: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let needle = format!("\"{KEY}\"");
    let region = &source[start..end];
    let offset = region.find(&needle)?;
    let bytes = source.as_bytes();
    let mut index = start + offset + needle.len();
    index = skip_space(bytes, index);
    if bytes.get(index) != Some(&b':') {
        return None;
    }
    index = skip_space(bytes, index + 1);
    let value_start = index;
    if source[value_start..].starts_with("true") {
        return Some((value_start, value_start + 4));
    }
    if source[value_start..].starts_with("false") {
        return Some((value_start, value_start + 5));
    }
    None
}

fn skip_space(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

/// Index of the brace that closes the object opening at `open`.
fn matching_brace(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => index = string_end(bytes, index)?,
            b'{' => {
                depth += 1;
                index += 1;
            }
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
                index += 1;
            }
            _ => index += 1,
        }
    }
    None
}

/// Index just past the string literal that starts at `open`.
fn string_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut index = open + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 2,
            b'"' => return Some(index + 1),
            _ => index += 1,
        }
    }
    None
}

/// Indentation of the first member inside an object body.
fn first_indent(body: &str) -> Option<&str> {
    let line_start = body.find('\n')? + 1;
    let rest = &body[line_start..];
    let width = rest
        .char_indices()
        .find(|(_, character)| !character.is_whitespace())
        .map(|(index, _)| index)?;
    (width > 0).then(|| &rest[..width])
}

fn backup(path: &Path) -> Result<PathBuf, String> {
    let target = path.with_extension("json.openvape-backup");
    if !target.exists() {
        std::fs::copy(path, &target)
            .map_err(|error| format!("Cannot back up {}: {error}", path.display()))?;
    }
    Ok(target)
}

fn write_replacing(path: &Path, contents: &str) -> Result<(), String> {
    use std::io::Write;
    let temporary = path.with_extension("json.openvape-tmp");
    let mode = std::fs::metadata(path).map(|meta| meta.permissions()).ok();
    {
        let mut file = std::fs::File::create(&temporary)
            .map_err(|error| format!("Cannot write {}: {error}", temporary.display()))?;
        file.write_all(contents.as_bytes())
            .map_err(|error| format!("Cannot write {}: {error}", temporary.display()))?;
        file.sync_all()
            .map_err(|error| format!("Cannot flush {}: {error}", temporary.display()))?;
    }
    if let Some(mode) = mode {
        let _ = std::fs::set_permissions(&temporary, mode);
    }
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("Cannot replace {}: {error}", path.display()))
}

/// True when the Electron launcher is running, so it may overwrite settings.
pub fn launcher_running() -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.bytes().all(|byte| byte.is_ascii_digit()) || name.is_empty() {
            continue;
        }
        let Ok(exe) = std::fs::read_link(format!("/proc/{name}/exe")) else {
            continue;
        };
        let executable = exe.file_name().map(|value| value.to_string_lossy().to_string());
        if executable.as_deref() == Some("java") {
            continue;
        }
        let Ok(cmdline) = std::fs::read(format!("/proc/{name}/cmdline")) else {
            continue;
        };
        let cmdline = String::from_utf8_lossy(&cmdline);
        if cmdline.contains("lunarclient") && !cmdline.contains("--type=") {
            return true;
        }
    }
    false
}

/// One-line remedy shown when a Lunar target refuses a HotSpot Attach.
pub fn attach_hint() -> String {
    format!(
        "Lunar Client starts the game with -XX:+DisableAttachMechanism unless settings.enableAttach is true. \
Run `openvape --lunar-attach` (or ./tools/lunar-attach.sh), fully quit the Lunar Client launcher and the game, \
then relaunch and inject again. Target file: {}",
        settings_path().display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "{\n\t\"settings\": {\n\t\t\"allocatedMemory\": 4195,\n\t\t\"language\": \"en_US\"\n\t},\n\t\"trackingIds\": {\n\t\t\"ga4\": \"\"\n\t}\n}\n";

    #[test]
    fn adds_the_key_inside_the_settings_object() {
        let updated = set_enable_attach_text(SAMPLE, true).unwrap();
        assert!(updated.contains("\"enableAttach\": true,"));
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["settings"]["enableAttach"], Value::Bool(true));
        // Everything else survives byte for byte.
        assert!(updated.contains("\"allocatedMemory\": 4195"));
        assert!(updated.contains("\"trackingIds\""));
    }

    #[test]
    fn flips_an_existing_false_value() {
        let source = SAMPLE.replace(
            "\"language\": \"en_US\"",
            "\"language\": \"en_US\",\n\t\t\"enableAttach\": false",
        );
        let updated = set_enable_attach_text(&source, true).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["settings"]["enableAttach"], Value::Bool(true));
        assert_eq!(parsed["settings"]["language"], Value::String("en_US".to_string()));
        assert_eq!(updated.matches("enableAttach").count(), 1);
    }

    #[test]
    fn handles_an_empty_settings_object() {
        let updated = set_enable_attach_text("{\"settings\": {}}", true).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["settings"]["enableAttach"], Value::Bool(true));
    }

    #[test]
    fn rejects_files_without_settings_or_valid_json() {
        assert!(set_enable_attach_text("{\"other\": {}}", true).is_err());
        assert!(set_enable_attach_text("not json", true).is_err());
    }

    #[test]
    fn repair_round_trip_on_disk() {
        let dir = std::env::temp_dir().join(format!("openvape-lunar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("launcher.json");
        std::fs::write(&path, SAMPLE).unwrap();

        assert_eq!(attach_enabled(&path).unwrap(), None);
        assert_eq!(enable_attach(&path).unwrap(), Repair::Added);
        assert_eq!(attach_enabled(&path).unwrap(), Some(true));
        assert_eq!(enable_attach(&path).unwrap(), Repair::AlreadyEnabled);
        assert!(dir.join("launcher.json.openvape-backup").exists());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}

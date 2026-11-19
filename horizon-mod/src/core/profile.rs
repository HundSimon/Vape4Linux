//! Profiles in `<game>/horizon-mod-data/openvape/profiles/<name>.json`, in Vape's module JSON
//! shape (`module/Mod.java` `toJson`/`loadJson`) so Vape profiles copied into `import/` load.

use mod_api::serde_json::{self, Map, Value as Json, json};
use mod_api::{ConfigFiles, ConfigPath};

use super::bind::{BindMode, legacy_to_vape_code, name_to_vape_code, vape_code_to_name};
use super::registry::{Registry, Slot};

/// One module's object: `name`, `keybinds_2`, `bind_mode`, `values`, `visible`, `enabled`.
/// Returns `None` when everything is default, as Vape does.
pub fn module_to_json(slot: &mut Slot) -> Option<Json> {
    let mut obj = Map::new();
    obj.insert("name".into(), json!(slot.info().name));
    if !slot.bind.is_default() {
        let codes: Vec<i64> = slot.bind.keys.iter().filter_map(|k| name_to_vape_code(k)).collect();
        obj.insert("keybinds_2".into(), json!(codes));
    }
    if slot.bind.mode != BindMode::Toggle {
        obj.insert("bind_mode".into(), json!(slot.bind.mode.json_name()));
    }
    let values: Vec<Json> =
        slot.module.values().into_iter().filter(|v| !v.is_default()).map(|v| v.to_json()).collect();
    if !values.is_empty() {
        obj.insert("values".into(), Json::Array(values));
    }
    if slot.visible != slot.info().visible_by_default {
        obj.insert("visible".into(), json!(slot.visible));
    }
    if slot.enabled {
        obj.insert("enabled".into(), json!(true));
    }
    (obj.len() > 1).then_some(Json::Object(obj))
}

/// Applies one module object. Values not named keep their defaults, as in Vape.
pub fn module_from_json(slot: &mut Slot, obj: &Map<String, Json>) -> bool {
    for mut v in slot.module.values() {
        v.reset();
    }
    let codes = |key: &str| obj.get(key).and_then(Json::as_array).map(|a| a.iter().filter_map(Json::as_i64));
    if let Some(codes) = codes("keybinds_2") {
        slot.bind.keys = codes.filter_map(vape_code_to_name).collect();
    } else if let Some(codes) = codes("keybinds") {
        slot.bind.keys = codes.map(legacy_to_vape_code).filter_map(vape_code_to_name).collect();
    } else {
        slot.bind.keys = slot.bind.default_key.map(str::to_owned).into_iter().collect();
    }
    slot.bind.mode = obj.get("bind_mode").and_then(Json::as_str).map_or(BindMode::Toggle, BindMode::from_json);
    if let Some(values) = obj.get("values").and_then(Json::as_array) {
        let mut mine = slot.module.values();
        for entry in values.iter().filter_map(Json::as_object) {
            let Some(id) = entry.get("id").and_then(Json::as_str) else { continue };
            if let Some(v) = mine.iter_mut().find(|v| v.meta().matches(id)) {
                v.load_json(entry);
            }
        }
    }
    slot.visible = obj.get("visible").and_then(Json::as_bool).unwrap_or(slot.info().visible_by_default);
    obj.get("enabled").and_then(Json::as_bool).unwrap_or(false)
}

pub fn profile_to_json(registry: &mut Registry) -> Json {
    let modules: Vec<Json> = registry.slots.iter_mut().filter_map(module_to_json).collect();
    let mut out = Map::new();
    out.insert("modules".into(), Json::Array(modules));
    for slot in &mut registry.slots {
        slot.module.profile_save(&mut out);
    }
    Json::Object(out)
}

/// Applies a profile and returns, per slot index, whether it should be enabled.
pub fn profile_from_json(registry: &mut Registry, profile: &Json) -> Vec<bool> {
    let objects: Vec<&Map<String, Json>> = match profile {
        Json::Object(o) => match o.get("modules") {
            Some(Json::Array(a)) => a.iter().filter_map(Json::as_object).collect(),
            _ => Vec::new(),
        },
        Json::Array(a) => a.iter().filter_map(Json::as_object).collect(),
        _ => Vec::new(),
    };
    for slot in &mut registry.slots {
        slot.module.profile_load(profile);
    }
    registry
        .slots
        .iter_mut()
        .map(|slot| {
            let name = slot.info().name;
            let found = objects.iter().find(|o| {
                o.get("name").and_then(Json::as_str).is_some_and(|n| n.eq_ignore_ascii_case(name))
            });
            match found {
                Some(obj) => module_from_json(slot, obj),
                None => {
                    for mut v in slot.module.values() {
                        v.reset();
                    }
                    false
                }
            }
        })
        .collect()
}

fn path(name: &str) -> Result<ConfigPath, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(format!("bad profile name `{name}`: use letters, digits, - and _"));
    }
    ConfigPath::new(&format!("profiles/{name}.json")).map_err(|e| e.to_string())
}

pub fn save(files: &dyn ConfigFiles, name: &str, registry: &mut Registry) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(&profile_to_json(registry)).map_err(|e| e.to_string())?;
    files.write(&path(name)?, &text).map_err(|e| e.to_string())
}

pub fn load(files: &dyn ConfigFiles, name: &str) -> Result<Json, String> {
    let bytes = files.read(&path(name)?).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// The active profile's name, kept in `active.txt`.
pub fn active_name(files: &dyn ConfigFiles) -> String {
    ConfigPath::new("active.txt")
        .ok()
        .and_then(|p| files.read(&p).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "default".to_owned())
}

pub fn set_active_name(files: &dyn ConfigFiles, name: &str) {
    if let Ok(p) = ConfigPath::new("active.txt") {
        let _ = files.write(&p, name.as_bytes());
    }
}

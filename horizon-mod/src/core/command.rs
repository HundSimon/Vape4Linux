//! Chat commands, typed with a `.` prefix and never sent to the server:
//! `.t <module>`, `.set <module> <value> <text>`, `.bind <module> <key|none>`, `.mode <module> toggle|held`,
//! `.values <module>`, `.list`, `.profile save|load|list [name]`, `.friend|.enemy [name]`, `.panic`.

use mod_api::ClientHost;

use super::State;
use super::profile;
use super::registry::Registry;

pub const PREFIX: char = '.';

/// Runs `line` (without the prefix). Replies go to the client's own chat.
pub fn run(state: &mut State, host: &dyn ClientHost, line: &str) {
    let mut words = line.split_whitespace();
    let Some(cmd) = words.next() else { return };
    let args: Vec<&str> = words.collect();
    let reply = match cmd.to_ascii_lowercase().as_str() {
        "t" | "toggle" => toggle(state, host, &args),
        "set" => set(state, &args),
        "bind" => bind(state, &args),
        "mode" => bind_mode(state, &args),
        "values" | "v" => values(state, &args),
        "list" | "l" => Ok(list(&mut state.registry)),
        "profile" | "p" => profile_cmd(state, host, &args),
        "panic" => {
            let (registry, mut cx) = state.cx(host.millis());
            registry.disable_all(host, &mut cx);
            Ok("disabled every module".into())
        }
        "friend" | "f" => social_cmd(state, &args, true),
        "enemy" | "e" => social_cmd(state, &args, false),
        "help" => Ok(".t <module> · .set <module> <value> <x> · .bind <module> <key|none> · .mode <module> toggle|held · .values <module> · .list · .profile save|load|list [name] · .friend|.enemy [name] · .panic".into()),
        other => Err(format!("unknown command `{other}`, try .help")),
    };
    let line = match reply {
        Ok(s) => format!("§7[§bOpenVape§7]§r {s}"),
        Err(e) => format!("§7[§bOpenVape§7]§c {e}"),
    };
    state.actions.chat(line);
}

fn module_arg<'a>(args: &[&'a str]) -> Result<&'a str, String> {
    args.first().copied().ok_or_else(|| "name a module".to_owned())
}

fn toggle(state: &mut State, host: &dyn ClientHost, args: &[&str]) -> Result<String, String> {
    let name = module_arg(args)?;
    let (registry, mut cx) = state.cx(host.millis());
    let slot = registry.find(name).ok_or_else(|| format!("no module `{name}`"))?;
    let on = !slot.enabled;
    Registry::set_enabled(slot, on, host, &mut cx);
    Ok(format!("{} {}", slot.info().name, if on { "§aenabled" } else { "§cdisabled" }))
}

fn set(state: &mut State, args: &[&str]) -> Result<String, String> {
    let [name, id, rest @ ..] = args else { return Err("usage: .set <module> <value> <text>".into()) };
    let text = rest.join(" ");
    let slot = state.registry.find(name).ok_or_else(|| format!("no module `{name}`"))?;
    let module_name = slot.info().name;
    let mut values = slot.module.values();
    let value = values
        .iter_mut()
        .find(|v| v.meta().matches(id) || v.meta().name.replace(' ', "").eq_ignore_ascii_case(id))
        .ok_or_else(|| format!("{module_name} has no value `{id}`"))?;
    value.parse_set(&text)?;
    Ok(format!("{module_name} {} = {}", value.meta().name, value.display()))
}

fn bind(state: &mut State, args: &[&str]) -> Result<String, String> {
    let [name, key] = args else { return Err("usage: .bind <module> <key|none>".into()) };
    let slot = state.registry.find(name).ok_or_else(|| format!("no module `{name}`"))?;
    if key.eq_ignore_ascii_case("none") {
        slot.bind.keys.clear();
        return Ok(format!("{} unbound", slot.info().name));
    }
    let key = key.to_ascii_lowercase();
    let full = if key.starts_with("key.") {
        key
    } else if let Some(m) = key.strip_prefix("mouse") {
        format!("key.mouse.{m}")
    } else {
        format!("key.keyboard.{key}")
    };
    slot.bind.keys = vec![full];
    Ok(format!("{} bound to {}", slot.info().name, slot.bind.label()))
}

fn bind_mode(state: &mut State, args: &[&str]) -> Result<String, String> {
    let [name, mode] = args else { return Err("usage: .mode <module> toggle|held".into()) };
    let slot = state.registry.find(name).ok_or_else(|| format!("no module `{name}`"))?;
    slot.bind.mode = super::bind::BindMode::from_json(mode);
    Ok(format!("{} bind mode {}", slot.info().name, slot.bind.mode.json_name()))
}

fn values(state: &mut State, args: &[&str]) -> Result<String, String> {
    let name = module_arg(args)?;
    let slot = state.registry.find(name).ok_or_else(|| format!("no module `{name}`"))?;
    let module_name = slot.info().name;
    let list: Vec<String> =
        slot.module.values().iter().map(|v| format!("{}={}", v.meta().id, v.display())).collect();
    Ok(format!("{module_name}: {}", if list.is_empty() { "no values".into() } else { list.join(", ") }))
}

fn list(registry: &mut Registry) -> String {
    let names: Vec<String> = registry
        .slots
        .iter()
        .map(|s| format!("{}{}", if s.enabled { "§a" } else { "§7" }, s.info().name))
        .collect();
    format!("{} modules: {}", names.len(), names.join("§7, "))
}

fn profile_cmd(state: &mut State, host: &dyn ClientHost, args: &[&str]) -> Result<String, String> {
    let files = host.data_files();
    match args {
        ["save", name] => {
            profile::save(files, name, &mut state.registry)?;
            profile::set_active_name(files, name);
            state.profile = (*name).to_owned();
            Ok(format!("saved profile {name}"))
        }
        ["save"] => {
            let name = state.profile.clone();
            profile::save(files, &name, &mut state.registry)?;
            Ok(format!("saved profile {name}"))
        }
        ["load", name] => {
            state.load_profile(host, name)?;
            Ok(format!("loaded profile {name}"))
        }
        ["list"] | [] => {
            let dir = mod_api::ConfigPath::new("profiles").map_err(|e| e.to_string())?;
            let entries = files.list(&dir, None, 256).map_err(|e| e.to_string())?;
            let names: Vec<String> =
                entries.iter().filter_map(|e| e.name.strip_suffix(".json").map(str::to_owned)).collect();
            Ok(format!("profiles (active {}): {}", state.profile, names.join(", ")))
        }
        _ => Err("usage: .profile save|load|list [name]".into()),
    }
}

/// `.friend <name>` toggles a friend, `.friend` lists them; the same for `.enemy`.
fn social_cmd(state: &mut State, args: &[&str], friend: bool) -> Result<String, String> {
    let what = if friend { "friends" } else { "enemies" };
    let Some(name) = args.first() else {
        let names: Vec<&str> = if friend {
            state.social.friends.iter().map(|f| f.name.as_str()).collect()
        } else {
            state.social.enemies.iter().map(|e| e.name.as_str()).collect()
        };
        return Ok(if names.is_empty() { format!("no {what}") } else { format!("{what}: {}", names.join(", ")) });
    };
    let added = if friend { state.social.toggle_friend(name) } else { state.social.toggle_enemy(name) };
    state.dirty_since.get_or_insert(0);
    Ok(if added { format!("§aAdded§r {name} to {what}") } else { format!("§cRemoved§r {name} from {what}") })
}

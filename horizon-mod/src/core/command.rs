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
        "debug" | "d" => debug(state, host, &args),
        "help" => Ok(".t <module> · .set <module> <value> <x> · .bind <module> <key|none> · .mode <module> toggle|held · .values <module> · .list · .profile save|load|list [name] · .friend|.enemy [name] · .panic".into()),
        other => Err(format!("unknown command `{other}`, try .help")),
    };
    let line = match reply {
        Ok(s) => format!("§7[§bOpenVape§7]§r {s}"),
        Err(e) => format!("§7[§bOpenVape§7]§c {e}"),
    };
    state.actions.chat(line);
}

/// `.debug`: the core's view of the game; `.debug <module>`: that module's own diagnostics.
fn debug(state: &mut State, host: &dyn ClientHost, args: &[&str]) -> Result<String, String> {
    if args.first() == Some(&"probe") {
        return Ok(probe(host));
    }
    if args.first() == Some(&"quickmove") {
        let slot: usize = args.get(1).and_then(|s| s.parse().ok()).ok_or("quickmove <slot>")?;
        state.actions.push(crate::core::actions::Action::MenuClick(vec![mod_api::MenuClick::QuickMove { slot }]));
        return Ok(format!("quick move {slot}"));
    }
    if args.first() == Some(&"item") {
        let h: &dyn mod_api::Host = host;
        let slot: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(36);
        let menu = host.local_player().and_then(|p| p.container_menu(h)).ok_or("no menu")?;
        let stack = menu.slot(h, slot).flatten().ok_or("empty")?;
        let comps = stack.components().map(|c| format!("{:?}", c.as_nbt())).unwrap_or_default();
        return Ok(format!("{} dmg {} {}", stack.item().id(h), stack.damage(), comps.chars().take(500).collect::<String>()));
    }
    if args.first() == Some(&"menu") {
        let h: &dyn mod_api::Host = host;
        let Some(player) = host.local_player() else { return Ok("no player".into()) };
        let menu = player.container_menu(h);
        let slots = menu.and_then(|m| m.slot_count(h));
        let items: Vec<String> = menu
            .map(|m| {
                (0..slots.unwrap_or(0))
                    .filter_map(|i| m.slot(h, i).flatten().map(|s| format!("{i}:{}x{}", s.item().id(h), s.count())))
                    .collect()
            })
            .unwrap_or_default();
        let kinds = menu.and_then(|m| m.slot_kinds(host)).map(|k| k.len());
        let kind = menu.and_then(|m| m.kind(h));
        let screen = host.observed_screen_id();
        return Ok(format!("menu {menu:?} slots {slots:?} kinds {kinds:?} kind {kind:?} screen {screen:?} sel {:?} {}", player.selected_slot(h), items.join(" ")));
    }
    if args.first() == Some(&"sprite") {
        let name = args.get(1).copied().unwrap_or("openvape:vtest");
        let found = mod_api::Identifier::parse(name).ok().and_then(|id| host.gui_sprite(&id));
        return Ok(format!("{name}: {found:?} scale {:?}", host.gui_scale()));
    }
    if let Some(name) = args.first() {
        let slot = state.registry.find(name).ok_or_else(|| format!("no module `{name}`"))?;
        return Ok(format!("{} on={} {}", slot.info().name, slot.enabled, slot.module.debug()));
    }
    let h: &dyn mod_api::Host = host;
    let rot = host.local_player().and_then(|p| p.entity().rotation(h));
    let near: Vec<String> = state
        .positions
        .living
        .iter()
        .take(4)
        .map(|t| format!("{}({:?},{:.1})", t.type_id, t.kind, t.distance))
        .collect();
    Ok(format!(
        "playing={} focused={} mouse={:?} rot={:?} crosshair={:?} rotation_owner={:?} living={} {}",
        host.playing(),
        host.window_focused(),
        &state.mouse[..3],
        rot,
        host.crosshair_target().map(|c| match c {
            mod_api::CrosshairTarget::Entity { .. } => "entity",
            mod_api::CrosshairTarget::Block { .. } => "block",
            #[allow(unreachable_patterns)]
            _ => "other",
        }),
        state.claims.rotation.owner(),
        state.positions.living.len(),
        near.join(" ")
    ))
}

/// `.debug probe`: which entity reads answer on this client, for the nearest few entities.
fn probe(host: &dyn ClientHost) -> String {
    let h: &dyn mod_api::Host = host;
    let Some(me) = host.local_player().map(|p| p.entity()) else { return "no player".into() };
    let Some(pos) = me.position(h) else { return "no pos".into() };
    let Some(level) = me.level(h) else { return "no level".into() };
    let r = 8.0;
    let Some(list) = level.entities_in(h, [pos[0] - r, pos[1] - r, pos[2] - r], [pos[0] + r, pos[1] + r, pos[2] + r]) else {
        return "entities_in None".into();
    };
    let mut out = format!("n={} ", list.len());
    for e in list.into_iter().filter(|e| *e != me).take(3) {
        let living = host.living(e);
        let player: Option<()> = None;
        out += &format!(
            "[name={:?} kind={:?} class={:?} living={} player={} hp={:?} bbox={} ground={:?} invis={:?} sneak={:?} vel={:?}] ",
            e.name(h),
            e.kind(h).map(|k| k.id(h)),
            e.classification(h),
            living.is_some(),
            player.is_some(),
            living.and_then(|l| l.health(h)),
            e.bounding_box(h).is_some(),
            e.on_ground(h),
            e.is_invisible(h),
            e.is_shift_key_down(h),
            e.velocity(h),
        );
    }
    let me_p = host.local_player();
    let ml = host.living(me);
    out += &format!(
        "ME: attack_scale={:?} ground={:?} inv_time={:?} dmg_cd={:?} sprinting={:?} crouch={:?} hp={:?} hand={:?} atk_speed={:?} effects={:?} slot={:?} hurt_ticks? body_yaw={:?} head_yaw={:?} tick_count={:?} fall_flying={:?} in_water={:?}",
        me_p.and_then(|p| p.attack_strength_scale(h, 0.0)),
        me.on_ground(h),
        me.invulnerable_time(h),
        me.damage_cooldown_time(h),
        me.is_sprinting(h),
        me.is_crouching(h),
        ml.and_then(|l| l.health(h)),
        ml.and_then(|l| l.hand_item(h, mod_api::Hand::Main)).map(|s| s.item().id(h)),
        ml.and_then(|l| l.attribute_value(h, "minecraft:attack_speed")),
        ml.and_then(|l| l.effects(h)).map(|e| e.len()),
        me_p.and_then(|p| p.selected_slot(h)),
        me.body_yaw(h),
        me.head_yaw(h),
        me.tick_count(h),
        ml.and_then(|l| l.is_gliding(h)),
        me.is_in_water(h),
    );
    out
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
        .find(|v| {
            let m = v.meta();
            m.matches(id) || m.name.replace(' ', "").eq_ignore_ascii_case(id) || m.id.replace(' ', "").eq_ignore_ascii_case(id)
        })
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

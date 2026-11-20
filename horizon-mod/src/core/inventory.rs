//! The inventory modules' shared parts: a snapshot of the inventory menu, Vape's item scores
//! (`ItemStackScoreUtil`), the timed click queue every inventory module runs, and the combat check
//! (`InventoryActionGuard`).
//!
//! Inventory menu slots (window 0): 0 craft result, 1..=4 crafting grid, 5..=8 armour from head
//! to feet, 9..=35 main inventory, 36..=44 hotbar, 45 off hand.

use std::collections::VecDeque;

use mod_api::{ClientHost, Host, ItemStack, LevelRef, MenuClick, Tag};

use super::actions::{Action, Actions};
use super::control::{Lock, Owner};
use super::rng::Rng;
use super::social::Social;
use super::targets::{Kind, Me, Target};

pub const HELMET: usize = 5;
pub const BOOTS: usize = 8;
pub const MAIN: usize = 9;
pub const HOTBAR: usize = 36;
pub const OFFHAND: usize = 45;
/// Slots a module looks through for items: the main inventory and the hotbar.
pub const STORAGE: std::ops::Range<usize> = MAIN..OFFHAND;

/// A potion effect on a stack: `minecraft:instant_health`, amplifier 0 for level I.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: String,
    pub amplifier: i32,
}

/// What the modules read of an item stack.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stack {
    /// `minecraft:diamond_helmet`.
    pub id: String,
    pub count: u32,
    pub damage: u32,
    /// `(path, level)`: `("protection", 3)`.
    pub enchants: Vec<(String, i32)>,
    pub effects: Vec<Effect>,
}

impl Stack {
    pub fn read(host: &dyn Host, stack: &ItemStack) -> Stack {
        let mut out = Stack {
            id: stack.item().id(host),
            count: stack.count(),
            damage: stack.damage(),
            ..Default::default()
        };
        if let Some(c) = stack.components() {
            let root = Tag::Compound(c.as_nbt().clone());
            out.enchants = read_enchants(root.get("minecraft:enchantments"));
            out.effects = read_potion(root.get("minecraft:potion_contents"));
        }
        out
    }

    /// `minecraft:diamond_helmet` → `diamond_helmet`.
    pub fn path(&self) -> &str {
        self.id.rsplit_once(':').map_or(&self.id, |(_, p)| p)
    }

    pub fn enchant(&self, name: &str) -> i32 {
        self.enchants.iter().find(|(n, _)| n == name).map_or(0, |(_, l)| *l)
    }

    pub fn has_effect(&self, id: &str) -> bool {
        self.effects.iter().any(|e| e.id.ends_with(id))
    }

    pub fn is_splash(&self) -> bool {
        self.path() == "splash_potion"
    }
}

fn path_of(id: &str) -> String {
    id.rsplit_once(':').map_or(id, |(_, p)| p).to_owned()
}

fn int_of(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Byte(v) => Some(i32::from(*v)),
        Tag::Short(v) => Some(i32::from(*v)),
        Tag::Int(v) => Some(*v),
        Tag::Long(v) => i32::try_from(*v).ok(),
        _ => None,
    }
}

/// `{"minecraft:sharpness": 5}`, or the older `{levels: {...}}` form.
fn read_enchants(tag: Option<&Tag>) -> Vec<(String, i32)> {
    let Some(tag) = tag else { return Vec::new() };
    if let Some(levels @ Tag::Compound(_)) = tag.get("levels") {
        return read_enchants(Some(levels));
    }
    let Tag::Compound(map) = tag else { return Vec::new() };
    map.iter()
        .filter_map(|(k, v)| Some((path_of(&k.to_string_lossy()), int_of(v)?)))
        .collect()
}

/// The effects of a vanilla potion id (`minecraft:strong_healing`).
pub fn potion_effects(id: &str) -> Vec<Effect> {
    let p = path_of(id);
    let (base, amp) = match p.strip_prefix("strong_") {
        Some(b) => (b, 1),
        None => (p.strip_prefix("long_").unwrap_or(&p), 0),
    };
    let e = |id: &str, amplifier: i32| vec![Effect { id: format!("minecraft:{id}"), amplifier }];
    match base {
        "healing" => e("instant_health", amp),
        "harming" => e("instant_damage", amp),
        "regeneration" => e("regeneration", amp),
        "poison" => e("poison", amp),
        "weakness" => e("weakness", 0),
        // Strong slowness is Slowness IV.
        "slowness" => e("slowness", if amp == 1 { 3 } else { 0 }),
        "swiftness" => e("speed", amp),
        "strength" => e("strength", amp),
        "leaping" => e("jump_boost", amp),
        "fire_resistance" => e("fire_resistance", 0),
        "water_breathing" => e("water_breathing", 0),
        "invisibility" => e("invisibility", 0),
        "night_vision" => e("night_vision", 0),
        "slow_falling" => e("slow_falling", 0),
        "luck" => e("luck", 0),
        "wind_charged" => e("wind_charged", 0),
        "weaving" => e("weaving", 0),
        "oozing" => e("oozing", 0),
        "infested" => e("infested", 0),
        "turtle_master" => {
            let mut v = e("slowness", if amp == 1 { 5 } else { 3 });
            v.extend(e("resistance", if amp == 1 { 3 } else { 2 }));
            v
        }
        _ => Vec::new(),
    }
}

/// `potion_contents`: the base potion's effects and any custom ones.
fn read_potion(tag: Option<&Tag>) -> Vec<Effect> {
    let Some(tag) = tag else { return Vec::new() };
    let mut out = match tag {
        Tag::String(s) => return potion_effects(&s.to_string_lossy()),
        _ => match tag.get("potion") {
            Some(Tag::String(s)) => potion_effects(&s.to_string_lossy()),
            _ => Vec::new(),
        },
    };
    if let Some(Tag::List(list)) = tag.get("custom_effects") {
        for e in list {
            if let Some(Tag::String(id)) = e.get("id") {
                let amplifier = e.get("amplifier").and_then(int_of).unwrap_or(0);
                out.push(Effect { id: id.to_string_lossy(), amplifier });
            }
        }
    }
    out
}

// ---- Scores (`ItemStackScoreUtil`) ----

/// The armour slot (5 head .. 8 feet) an item goes in, by the keywords in its id.
pub fn armor_slot(id: &str) -> Option<usize> {
    let id = id.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| id.contains(w));
    if has(&["boots"]) {
        Some(8)
    } else if has(&["pants", "leggings"]) {
        Some(7)
    } else if has(&["tunic", "chestplate"]) {
        Some(6)
    } else if has(&["cap", "helmet"]) {
        Some(5)
    } else {
        None
    }
}

/// The material prefix of an armour or tool id: `diamond` for `diamond_helmet`.
pub fn material(id: &str) -> &str {
    let p = id.rsplit_once(':').map_or(id, |(_, p)| p);
    p.split_once('_').map_or(p, |(m, _)| m)
}

/// Vanilla armour points and toughness (item default components are not readable).
pub fn armor_points(id: &str) -> (f64, f64) {
    let Some(slot) = armor_slot(id) else { return (0.0, 0.0) };
    if id.ends_with("turtle_helmet") {
        return (2.0, 0.0);
    }
    // head, chest, legs, feet
    let (pts, tough): ([f64; 4], f64) = match material(id) {
        "leather" => ([1.0, 3.0, 2.0, 1.0], 0.0),
        "copper" => ([2.0, 4.0, 3.0, 1.0], 0.0),
        "chainmail" => ([2.0, 5.0, 4.0, 1.0], 0.0),
        "iron" => ([2.0, 6.0, 5.0, 2.0], 0.0),
        "golden" => ([2.0, 5.0, 3.0, 1.0], 0.0),
        "diamond" => ([3.0, 8.0, 6.0, 3.0], 2.0),
        "netherite" => ([3.0, 8.0, 6.0, 3.0], 3.0),
        _ => return (0.0, 0.0),
    };
    (pts[slot - HELMET], tough)
}

/// `ItemStackScoreUtil.L`: points, Protection, toughness and a tenth of the other protections.
pub fn armor_score(s: &Stack) -> f64 {
    let (pts, tough) = armor_points(&s.id);
    let minor = s.enchant("feather_falling") + s.enchant("fire_protection") + s.enchant("blast_protection");
    pts + f64::from(s.enchant("protection")) + tough + 0.1 * f64::from(minor)
}

/// AutoArmor's score: plain gold loses to another set of the same points.
pub fn auto_armor_score(s: &Stack) -> f64 {
    let gold = material(&s.id) == "golden" && s.enchants.is_empty();
    armor_score(s) - if gold { 0.01 } else { 0.0 }
}

/// Vanilla attack damage (the attribute total, base 1 included) of weapons and tools.
pub fn attack_damage(id: &str) -> f64 {
    let p = id.rsplit_once(':').map_or(id, |(_, p)| p);
    match p {
        "trident" => return 9.0,
        "mace" => return 6.0,
        _ => {}
    }
    let tier = match material(p) {
        "wooden" | "golden" => 0,
        "stone" | "copper" => 1,
        "iron" => 2,
        "diamond" => 3,
        "netherite" => 4,
        _ => return 1.0,
    };
    let table: [f64; 5] = if p.ends_with("_sword") {
        [4.0, 5.0, 6.0, 7.0, 8.0]
    } else if p.ends_with("_axe") {
        [7.0, 9.0, 9.0, 9.0, 10.0]
    } else if p.ends_with("_pickaxe") {
        [2.0, 3.0, 4.0, 5.0, 6.0]
    } else if p.ends_with("_shovel") {
        [2.5, 3.5, 4.5, 5.5, 6.5]
    } else {
        return 1.0;
    };
    table[tier]
}

/// The attack modifier (damage above the bare hand).
pub fn attack_modifier(id: &str) -> f64 {
    attack_damage(id) - 1.0
}

fn sharpness_bonus(level: i32) -> f64 {
    if level > 0 { 0.5 * f64::from(level) + 0.5 } else { 0.0 }
}

/// `ItemStackScoreUtil.k`: the weapon score.
pub fn weapon_score(s: &Stack) -> f64 {
    let small = ["smite", "bane_of_arthropods", "fire_aspect", "looting", "mending", "unbreaking"];
    let mut score = attack_modifier(&s.id) + sharpness_bonus(s.enchant("sharpness"));
    score += small.iter().map(|e| 0.01 * f64::from(s.enchant(e))).sum::<f64>();
    score += 0.05 * f64::from(s.enchant("knockback") + s.enchant("sweeping_edge"));
    score
}

/// `ItemStackScoreUtil.I`: the damage shown for a weapon (HitSwap and InventoryManager, not
/// ported yet, read it).
#[allow(dead_code)]
pub fn display_damage(s: &Stack) -> f64 {
    f64::from(s.enchant("sharpness")) * 1.25 + attack_modifier(&s.id) + f64::from(s.enchant("fire_aspect")) * 0.01
}

/// The tool score: the attack modifier, Efficiency squared plus one, a tenth of the others.
pub fn tool_score(s: &Stack) -> f64 {
    let eff = s.enchant("efficiency");
    let mut score = attack_modifier(&s.id);
    if eff > 0 {
        score += f64::from(eff * eff + 1);
    }
    score + 0.1 * f64::from(s.enchant("unbreaking") + s.enchant("fortune") + s.enchant("mending"))
}

/// `ItemStackScoreUtil.O`: the bow score.
pub fn bow_score(s: &Stack) -> f64 {
    let power = s.enchant("power");
    let mut score = 2.0 + if power > 0 { 0.5 * f64::from(power) + 0.5 } else { 0.0 };
    score += 0.1 * f64::from(s.enchant("punch") + s.enchant("flame"));
    score += f64::from(s.enchant("infinity"));
    score + 0.1 * f64::from(s.enchant("mending") + s.enchant("unbreaking"))
}

/// Mushroom stew (when `soup`), or a splash potion of Instant Health or Regeneration
/// (`ItemStackScoreUtil.o`).
pub fn is_healing(s: &Stack, soup: bool, pots: bool) -> bool {
    (soup && s.path() == "mushroom_stew")
        || (pots && s.is_splash() && (s.has_effect("instant_health") || s.has_effect("regeneration")))
}

/// Health a healing item restores: 4 per level of a potion, 8 for soup (for AutoHeal, not
/// ported yet).
#[allow(dead_code)]
pub fn heal_amount(s: &Stack) -> f64 {
    if s.path() == "mushroom_stew" {
        return 8.0;
    }
    s.effects
        .iter()
        .filter(|e| e.id.ends_with("instant_health") || e.id.ends_with("regeneration"))
        .map(|e| 4.0 * f64::from(e.amplifier + 1))
        .fold(0.0, f64::max)
}

/// What `ItemStack.getDestroySpeed` gives a tool against a block, from the block's id and
/// whether it is in each tool's `mineable/*` tag (`[pickaxe, axe, shovel, hoe]`): the tier's speed
/// for its own tag, swords and shears on their blocks, else 1. Efficiency is not counted, as in Vape.
pub fn destroy_speed(item: &str, block: &str, mineable: [bool; 4]) -> f64 {
    let p = item.rsplit_once(':').map_or(item, |(_, p)| p);
    let b = block.rsplit_once(':').map_or(block, |(_, p)| p);
    if p == "shears" {
        return match b {
            "cobweb" => 15.0,
            _ if b.ends_with("leaves") => 15.0,
            _ if b.ends_with("_wool") => 5.0,
            "vine" | "glow_lichen" => 2.0,
            _ => 1.0,
        };
    }
    if p.ends_with("_sword") {
        return if b == "cobweb" { 15.0 } else if matches!(b, "bamboo" | "bamboo_sapling") { 1.5 } else { 1.0 };
    }
    let kinds = ["_pickaxe", "_axe", "_shovel", "_hoe"];
    let Some(k) = kinds.iter().position(|s| p.ends_with(s)) else { return 1.0 };
    if !mineable[k] {
        return 1.0;
    }
    match material(p) {
        "wooden" => 2.0,
        "stone" => 4.0,
        "copper" => 5.0,
        "iron" => 6.0,
        "diamond" => 8.0,
        "netherite" => 9.0,
        "golden" => 12.0,
        _ => 1.0,
    }
}

/// The tags `destroy_speed` reads, in its order.
pub const MINEABLE: [&str; 4] =
    ["minecraft:mineable/pickaxe", "minecraft:mineable/axe", "minecraft:mineable/shovel", "minecraft:mineable/hoe"];

// ---- The inventory snapshot ----

/// The local player's open menu: the inventory (window 0) unless a container is open.
pub struct Inv {
    pub window: i32,
    /// The menu type (`minecraft:generic_9x3`); None for the player inventory.
    pub kind: Option<String>,
    pub slots: Vec<Option<Stack>>,
    /// The hotbar slot held, 0..=8.
    pub selected: usize,
    pub carried: bool,
    /// `observed_screen_id`: `inventory` for the player inventory screen.
    pub screen: Option<String>,
}

impl Inv {
    pub fn read(host: &dyn ClientHost) -> Option<Inv> {
        let h: &dyn Host = host;
        let player = host.local_player()?;
        let menu = player.container_menu(h)?;
        let count = menu.slot_count(h)?;
        let slots = (0..count).map(|i| menu.slot(h, i).flatten().map(|s| Stack::read(h, &s))).collect();
        Some(Inv {
            window: menu.container_id(h).or_else(|| debug_window(&menu)).unwrap_or(0),
            kind: menu.kind(h).flatten(),
            slots,
            selected: player.selected_slot(h).unwrap_or(0),
            carried: menu.carried(h).flatten().is_some(),
            screen: host.observed_screen_id().map(|s| s.id),
        })
    }

    pub fn get(&self, slot: usize) -> Option<&Stack> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// The player inventory menu, with no container open.
    pub fn is_player_menu(&self) -> bool {
        self.window == 0
    }

    /// The inventory screen is open (Vape: `GuiInventory` or the creative inventory).
    pub fn in_inventory_screen(&self) -> bool {
        is_inventory_screen(self.screen.as_deref())
    }

    pub fn count_of(&self, f: impl Fn(&Stack) -> bool) -> u32 {
        self.slots.iter().flatten().filter(|s| f(s)).map(|s| s.count).sum()
    }
}

/// The menu's window id. `container_id` is answered on the server only and `MenuRef` keeps the
/// id private, but prints it: `MenuRef { player: .., window: 1, generation: 2 }`.
fn debug_window(menu: &mod_api::MenuRef) -> Option<i32> {
    window_of(&format!("{menu:?}"))
}

fn window_of(text: &str) -> Option<i32> {
    let rest = &text[text.find("window: ")? + 8..];
    rest[..rest.find(|c: char| !c.is_ascii_digit() && c != '-')?].parse().ok()
}

pub fn is_inventory_screen(screen: Option<&str>) -> bool {
    matches!(screen.map(|s| s.rsplit_once(':').map_or(s, |(_, p)| p)), Some("inventory" | "creative_inventory" | "creative"))
}

// ---- The click queue ----

/// One module's queued clicks, run one at a time with a random delay, the screen it opened and
/// the delay after a screen change (`TimerUtil` openTimer / clickTimer in every Vape inventory module).
#[derive(Default)]
pub struct Queue {
    clicks: VecDeque<MenuClick>,
    last_click: u64,
    /// Reset when the screen changes, the inventory opens or closes.
    opened: u64,
    last_screen: Option<Option<String>>,
    /// This module opened the inventory screen and should close it when done.
    pub pressed_open: bool,
    pub closing: bool,
}

impl Queue {
    pub fn push(&mut self, click: MenuClick) {
        self.clicks.push_back(click);
    }

    pub fn clear(&mut self) {
        self.clicks.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.clicks.is_empty()
    }

    pub fn len(&self) -> usize {
        self.clicks.len()
    }

    pub fn reset(&mut self) {
        *self = Queue::default();
    }

    /// Resets the open timer when the screen changed since the last tick; true when it did.
    pub fn track_screen(&mut self, screen: Option<&str>, now: u64) -> bool {
        let screen = screen.map(str::to_owned);
        let changed = self.last_screen.as_ref() != Some(&screen);
        if changed {
            self.opened = now;
        }
        self.last_screen = Some(screen);
        changed
    }

    pub fn reset_open_timer(&mut self, now: u64) {
        self.opened = now;
    }

    /// `openTimer.hasTimeElapsed(ms)`.
    pub fn open_elapsed(&self, now: u64, ms: u64) -> bool {
        now.saturating_sub(self.opened) >= ms
    }

    /// Runs the next click when `delay` ms passed since the last; true while clicks are queued.
    pub fn step(&mut self, now: u64, delay: u64, actions: &mut Actions) -> bool {
        if self.clicks.is_empty() {
            return false;
        }
        if now.saturating_sub(self.last_click) >= delay {
            if let Some(c) = self.clicks.pop_front() {
                actions.push(Action::MenuClick(vec![c]));
            }
            self.last_click = now;
        }
        true
    }

    /// Runs the next click now (Vape modules with no click delay of their own).
    pub fn step_now(&mut self, actions: &mut Actions) {
        if let Some(c) = self.clicks.pop_front() {
            actions.push(Action::MenuClick(vec![c]));
        }
    }
}

/// `ModManager.isOtherInventoryActionActive`: another inventory module holds `lock`. Holds it for
/// `me` while `busy`, else lets go.
pub fn exclusive(lock: &mut Lock, me: Owner, busy: bool) -> bool {
    if lock.is_locked_for(me) {
        lock.unlock(me);
        return false;
    }
    if busy {
        lock.lock(me);
    } else {
        lock.unlock(me);
    }
    true
}

/// A random pick from a `RangeValue` in whole milliseconds.
pub fn delay_ms(range: &super::value::RangeValue, rng: &mut Rng) -> u64 {
    range.pick(rng.unit()).max(0.0) as u64
}

// ---- The combat check (`InventoryActionGuard`) ----

/// Another player as the combat check sees it.
pub struct Nearby {
    pub distance: f64,
    /// Degrees between where I look and the direction to them (`RotationUtil.a(me, them)`).
    pub my_angle: f64,
    /// Degrees between where they look and the direction to me.
    pub their_angle: f64,
}

/// `RotationUtil.a`: the angle between `from`'s yaw and the direction from `from` to `to`.
pub fn yaw_angle(from: [f64; 3], yaw: f32, to: [f64; 3]) -> f64 {
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let want = (-dx).atan2(dz).to_degrees();
    let d = (want - f64::from(yaw)).abs() % 360.0;
    if d > 180.0 { 360.0 - d } else { d }
}

pub struct GuardInput {
    pub health: f32,
    pub invulnerable_time: i32,
    pub level: LevelRef,
    /// No horizontal motion.
    pub stationary: bool,
    /// The crosshair is on an entity while the attack key is down.
    pub attacking: bool,
    /// Non-friend players around.
    pub players: Vec<Nearby>,
}

impl GuardInput {
    pub fn read(host: &dyn ClientHost, me: &Me, living: &[Target], social: &Social, attack_down: bool) -> GuardInput {
        let h: &dyn Host = host;
        let players = living
            .iter()
            .filter(|t| t.kind == Kind::Player && !social.is_friend(&t.name) && t.health > 0.0)
            .map(|t| {
                let yaw = t.entity.rotation(h).map_or(0.0, |r| r[0]);
                Nearby {
                    distance: t.distance,
                    my_angle: yaw_angle(me.pos, me.rotation.0, t.pos),
                    their_angle: yaw_angle(t.pos, yaw, me.pos),
                }
            })
            .collect();
        GuardInput {
            health: me.living.health(h).unwrap_or(20.0),
            invulnerable_time: me.invulnerable_time,
            level: me.level,
            stationary: me.velocity[0] == 0.0 && me.velocity[2] == 0.0,
            attacking: attack_down && matches!(host.crosshair_target(), Some(mod_api::CrosshairTarget::Entity { .. })),
            players,
        }
    }
}

/// Blocks inventory actions for `cooldown` ticks after being hurt or hitting, and while players
/// stay close.
pub struct Guard {
    cooldown: i32,
    left: i32,
    level: Option<LevelRef>,
    blocked: bool,
    stationary: i32,
    last_health: f64,
}

impl Guard {
    pub fn new(cooldown: i32) -> Guard {
        Guard { cooldown, left: 0, level: None, blocked: false, stationary: 0, last_health: -999.0 }
    }

    pub fn reset(&mut self) {
        let level = self.level;
        *self = Guard::new(self.cooldown);
        self.level = level;
    }

    pub fn blocked(&self) -> bool {
        self.blocked
    }

    fn block(&mut self) {
        self.blocked = true;
        self.left = self.cooldown;
    }

    pub fn update(&mut self, i: &GuardInput) {
        if self.level.is_some_and(|l| l != i.level) {
            self.reset();
            self.level = Some(i.level);
            return;
        }
        if self.blocked {
            if self.left > 0 {
                self.left -= 1;
            } else if i.stationary {
                self.stationary += 1;
                let close = |p: &&Nearby| p.distance < 6.0;
                let facing_me = i.players.iter().filter(close).any(|p| p.their_angle < 60.0);
                let facing_them = i.players.iter().filter(close).any(|p| p.my_angle < 60.0);
                if self.stationary >= 5 || (!facing_me && !facing_them) {
                    self.reset();
                    self.level = Some(i.level);
                    return;
                }
                self.block();
            } else {
                self.stationary = 0;
                if !i.players.iter().any(|p| p.distance <= 10.0) {
                    self.reset();
                    self.level = Some(i.level);
                    return;
                }
            }
        }
        let health = f64::from(i.health);
        if health < self.last_health || i.invulnerable_time == 20 || i.attacking {
            self.block();
        }
        self.level = Some(i.level);
        self.last_health = health;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: &str, enchants: &[(&str, i32)]) -> Stack {
        Stack {
            id: id.into(),
            count: 1,
            enchants: enchants.iter().map(|(n, l)| ((*n).into(), *l)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn slots() {
        assert_eq!(armor_slot("minecraft:diamond_helmet"), Some(5));
        assert_eq!(armor_slot("minecraft:turtle_helmet"), Some(5));
        assert_eq!(armor_slot("minecraft:leather_chestplate"), Some(6));
        assert_eq!(armor_slot("minecraft:iron_leggings"), Some(7));
        assert_eq!(armor_slot("minecraft:netherite_boots"), Some(8));
        assert_eq!(armor_slot("minecraft:elytra"), None);
        assert_eq!(armor_slot("minecraft:diamond_sword"), None);
    }

    #[test]
    fn armor() {
        let iron = stack("minecraft:iron_chestplate", &[]);
        let dia = stack("minecraft:diamond_chestplate", &[]);
        assert_eq!(armor_score(&iron), 6.0);
        assert_eq!(armor_score(&dia), 10.0);
        let prot = stack("minecraft:iron_chestplate", &[("protection", 4), ("feather_falling", 2)]);
        assert!((armor_score(&prot) - 10.2).abs() < 1e-9);
        // Plain gold loses to chain of the same points.
        let gold = stack("minecraft:golden_chestplate", &[]);
        let chain = stack("minecraft:chainmail_chestplate", &[]);
        assert!(auto_armor_score(&gold) < auto_armor_score(&chain));
    }

    #[test]
    fn weapons() {
        assert_eq!(weapon_score(&stack("minecraft:diamond_sword", &[])), 6.0);
        assert_eq!(weapon_score(&stack("minecraft:iron_sword", &[("sharpness", 1)])), 6.0);
        assert!(weapon_score(&stack("minecraft:netherite_axe", &[])) > weapon_score(&stack("minecraft:diamond_sword", &[])));
        assert_eq!(display_damage(&stack("minecraft:stone_sword", &[("sharpness", 2)])), 6.5);
        assert_eq!(tool_score(&stack("minecraft:iron_pickaxe", &[("efficiency", 2)])), 8.0);
        assert_eq!(bow_score(&stack("minecraft:bow", &[("power", 1)])), 3.0);
    }

    #[test]
    fn potions() {
        assert_eq!(potion_effects("minecraft:strong_healing"), vec![Effect { id: "minecraft:instant_health".into(), amplifier: 1 }]);
        assert_eq!(potion_effects("minecraft:long_poison")[0].amplifier, 0);
        assert_eq!(potion_effects("minecraft:strong_slowness")[0].amplifier, 3);
        assert!(potion_effects("minecraft:water").is_empty());
        let mut s = stack("minecraft:splash_potion", &[]);
        s.effects = potion_effects("minecraft:strong_healing");
        assert!(is_healing(&s, false, true));
        assert_eq!(heal_amount(&s), 8.0);
        assert!(is_healing(&stack("minecraft:mushroom_stew", &[]), true, false));
        assert!(!is_healing(&stack("minecraft:mushroom_stew", &[]), false, true));
    }

    #[test]
    fn nbt() {
        let mut ench = mod_api::Compound::new();
        ench.insert(("minecraft:protection").into(), Tag::Int(3));
        assert_eq!(read_enchants(Some(&Tag::Compound(ench))), vec![("protection".into(), 3)]);
        let mut eff = mod_api::Compound::new();
        eff.insert(("id").into(), Tag::String("minecraft:poison".into()));
        eff.insert(("amplifier").into(), Tag::Byte(1));
        let mut pc = mod_api::Compound::new();
        pc.insert(("custom_effects").into(), Tag::List(vec![Tag::Compound(eff)]));
        assert_eq!(read_potion(Some(&Tag::Compound(pc))), vec![Effect { id: "minecraft:poison".into(), amplifier: 1 }]);
    }

    #[test]
    fn windows() {
        assert_eq!(window_of("MenuRef { player: PlayerRef { id: 91 }, window: 3, generation: 1 }"), Some(3));
        assert_eq!(window_of("MenuRef { window: 0, generation: 1 }"), Some(0));
        assert_eq!(window_of("nothing"), None);
    }

    #[test]
    fn speeds() {
        assert_eq!(destroy_speed("minecraft:iron_pickaxe", "minecraft:stone", [true, false, false, false]), 6.0);
        assert_eq!(destroy_speed("minecraft:iron_pickaxe", "minecraft:dirt", [false, false, true, false]), 1.0);
        assert_eq!(destroy_speed("minecraft:golden_shovel", "minecraft:dirt", [false, false, true, false]), 12.0);
        assert_eq!(destroy_speed("minecraft:shears", "minecraft:white_wool", [false; 4]), 5.0);
        assert_eq!(destroy_speed("minecraft:stone_sword", "minecraft:cobweb", [false; 4]), 15.0);
        assert_eq!(destroy_speed("minecraft:dirt", "minecraft:stone", [true, false, false, false]), 1.0);
    }

    #[test]
    fn angles() {
        // Yaw 0 looks toward +z.
        assert!(yaw_angle([0.0; 3], 0.0, [0.0, 0.0, 5.0]) < 1.0);
        assert!((yaw_angle([0.0; 3], 0.0, [0.0, 0.0, -5.0]) - 180.0).abs() < 1.0);
        // Yaw 90 looks toward -x.
        assert!(yaw_angle([0.0; 3], 90.0, [-5.0, 0.0, 0.0]) < 1.0);
    }

    #[test]
    fn queue_timing() {
        let mut q = Queue::default();
        let mut a = Actions::default();
        q.push(MenuClick::QuickMove { slot: 9 });
        q.push(MenuClick::QuickMove { slot: 10 });
        assert!(q.step(1000, 100, &mut a));
        assert_eq!(q.len(), 1);
        assert!(q.step(1050, 100, &mut a));
        assert_eq!(q.len(), 1);
        q.step(1100, 100, &mut a);
        assert!(q.is_empty());
        q.track_screen(None, 2000);
        assert!(!q.open_elapsed(2050, 100));
        q.track_screen(None, 2050);
        assert!(q.open_elapsed(2100, 100));
        q.track_screen(Some("inventory"), 2100);
        assert!(!q.open_elapsed(2150, 100));
    }
}

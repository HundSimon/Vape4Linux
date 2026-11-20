//! The local player and the living entities around it, read once per call, and the target checks
//! of `EntityTargetFilterValue` / `ClientSettings.is_valid_target` (spec `core.md` section 8).

use mod_api::{ClientHost, EntityRef, EquipmentSlot, Host, LevelRef, LivingRef};

use super::local;
use super::social::Social;
use super::value::FilterValue;
use crate::render::world::Aabb;

/// The local player.
pub struct Me {
    pub entity: EntityRef,
    pub living: LivingRef,
    pub level: LevelRef,
    pub pos: [f64; 3],
    pub eye: [f64; 3],
    /// `(yaw, pitch)`; yaw is unbounded, as the game keeps it.
    pub rotation: (f32, f32),
    /// Worked out from the blocks under the player: the host does not answer it on a client.
    pub on_ground: bool,
    pub velocity: [f64; 3],
    /// `invulnerableTime` (20 after a hit, counting down) and `hurtTime` (10), from `core::local`.
    pub invulnerable_time: i32,
    pub hurt_time: i32,
}

impl Me {
    pub fn read(host: &dyn ClientHost) -> Option<Me> {
        let entity = host.local_player()?.entity();
        let h: &dyn Host = host;
        let pos = entity.position(h)?;
        let [yaw, pitch] = entity.rotation(h)?;
        let hurt = local::my_hurt();
        Some(Me {
            entity,
            living: host.living(entity)?,
            level: entity.level(h)?,
            eye: entity.eye_position(h).unwrap_or([pos[0], pos[1] + 1.62, pos[2]]),
            pos,
            rotation: (yaw, pitch),
            on_ground: entity.on_ground(h).unwrap_or_else(|| {
                let bbox = entity.bounding_box(h).unwrap_or([[pos[0] - 0.3, pos[1], pos[2] - 0.3], [pos[0] + 0.3, pos[1] + 1.8, pos[2] + 0.3]]);
                super::world::on_ground(host, bbox, 0.01)
            }),
            velocity: entity.velocity(h).unwrap_or_default(),
            invulnerable_time: entity.invulnerable_time(h).unwrap_or(hurt.0),
            hurt_time: hurt.1,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Another player.
    Player,
    /// Hostile (`Monster`, `Slime`, `Ghast`, `EnderDragon`): the `MONSTER` spawn category.
    Mob,
    /// Animals, villagers and snow golems.
    Peaceful,
    /// Bats (`AmbientCreature`).
    Ambient,
    /// Any other living entity (squid, iron golems, armour stands...).
    Other,
}

pub struct Target {
    pub entity: EntityRef,
    /// None on a client for every entity but the local player: health, equipment and effects
    /// of others are not readable there.
    pub living: Option<LivingRef>,
    pub kind: Kind,
    /// Plain name (`getName`): the player name for players.
    pub name: String,
    /// `minecraft:zombie`.
    pub type_id: String,
    pub pos: [f64; 3],
    pub bbox: Aabb,
    /// The real health when readable (single player, a server-side read); else `max_health`.
    pub health: f32,
    pub max_health: f32,
    pub health_known: bool,
    /// From the last frame that drew it: ticks left of its hurt flash, and whether it stood.
    pub hurt_time: i32,
    pub on_ground: bool,
    /// Distance from the local player's position to the entity's position.
    pub distance: f64,
    pub invisible: bool,
    /// Nothing in the main hand.
    pub empty_hand: bool,
    /// No armour in any slot (players only; false for others).
    pub naked: bool,
}

impl Target {
    pub fn center(&self) -> [f64; 3] {
        let [lo, hi] = self.bbox;
        [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0]
    }

    /// The point of the bounding box nearest to `from` (the usual aim and reach point).
    pub fn closest_point(&self, from: [f64; 3]) -> [f64; 3] {
        let [lo, hi] = self.bbox;
        [from[0].clamp(lo[0], hi[0]), from[1].clamp(lo[1], hi[1]), from[2].clamp(lo[2], hi[2])]
    }

    /// `RotationUtil.k`: invisible and holding nothing; for players also no armour.
    pub fn invisible_without_equipment(&self) -> bool {
        self.invisible && self.empty_hand && (self.kind != Kind::Player || self.naked)
    }
}

/// Vanilla's `MobCategory` of each living type (the host answers it only on a server), then the
/// Java's mapping: `MONSTER` mobs, `CREATURE` peaceful, `AMBIENT` ambient, villagers and snow
/// golems peaceful, the rest other. None for a type that is not living (items, arrows...).
pub fn kind_of(type_id: &str) -> Option<Kind> {
    let path = type_id.strip_prefix("minecraft:").unwrap_or(type_id);
    Some(match path {
        "player" => Kind::Player,
        "zombie" | "husk" | "drowned" | "zombie_villager" | "skeleton" | "stray" | "bogged" | "wither_skeleton"
        | "creeper" | "spider" | "cave_spider" | "enderman" | "endermite" | "silverfish" | "witch" | "blaze"
        | "ghast" | "magma_cube" | "slime" | "phantom" | "guardian" | "elder_guardian" | "shulker" | "vex"
        | "vindicator" | "evoker" | "pillager" | "ravager" | "illusioner" | "piglin" | "piglin_brute"
        | "zombified_piglin" | "hoglin" | "zoglin" | "warden" | "breeze" | "creaking" | "ender_dragon"
        | "wither" | "giant" | "parched" | "camel_husk" | "zombie_horse" | "zombie_nautilus" => Kind::Mob,
        "pig" | "cow" | "sheep" | "chicken" | "horse" | "donkey" | "mule" | "skeleton_horse" | "llama"
        | "trader_llama" | "rabbit" | "wolf" | "cat" | "ocelot" | "parrot" | "fox" | "panda" | "polar_bear"
        | "turtle" | "bee" | "goat" | "frog" | "camel" | "sniffer" | "armadillo" | "mooshroom" | "strider"
        | "allay" | "happy_ghast" | "nautilus" | "villager" | "snow_golem" => Kind::Peaceful,
        "bat" => Kind::Ambient,
        "iron_golem" | "copper_golem" | "armor_stand" | "wandering_trader" | "squid" | "glow_squid"
        | "dolphin" | "cod" | "salmon" | "tropical_fish" | "pufferfish" | "tadpole" | "axolotl" | "mannequin" => {
            Kind::Other
        }
        _ => return None,
    })
}

/// The host reports an empty slot as `None`.
fn is_empty(stack: Option<mod_api::ItemStack>) -> bool {
    stack.is_none()
}

/// Living, alive entities within `radius` of the local player, the player itself left out.
pub fn scan(host: &dyn ClientHost, me: &Me, radius: f64) -> Vec<Target> {
    let [x, y, z] = me.pos;
    let min = [x - radius, y - radius, z - radius];
    let max = [x + radius, y + radius, z + radius];
    let h: &dyn Host = host;
    let Some(entities) = me.level.entities_in(h, min, max) else { return Vec::new() };
    let mut out = Vec::new();
    for entity in entities {
        if entity == me.entity {
            continue;
        }
        let type_id = entity.kind(h).map(|k| k.id(h)).unwrap_or_default();
        let living = host.living(entity);
        let Some(kind) = kind_of(&type_id).or_else(|| living.map(|_| Kind::Other)) else { continue };
        let Some(pos) = entity.position(h) else { continue };
        let seen = local::seen(entity.id());
        if seen.is_some_and(|s| s.death_time > 0) {
            continue;
        }
        let max_health = living.and_then(|l| l.max_health(h)).unwrap_or(20.0);
        let real = living.and_then(|l| l.health(h));
        if real.is_some_and(|hp| hp <= 0.0) {
            continue;
        }
        let distance = ((pos[0] - x).powi(2) + (pos[1] - y).powi(2) + (pos[2] - z).powi(2)).sqrt();
        if distance > radius {
            continue;
        }
        // Others' equipment is not readable on a client: they count as dressed and armed.
        let naked = kind == Kind::Player
            && living.is_some_and(|l| {
                [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet]
                    .into_iter()
                    .all(|slot| is_empty(l.equipment(h, slot)))
            });
        out.push(Target {
            entity,
            living,
            kind,
            name: entity.name(h).unwrap_or_default(),
            bbox: entity.bounding_box(h).unwrap_or([pos, pos]),
            health: real.unwrap_or(max_health),
            max_health,
            health_known: real.is_some(),
            hurt_time: seen.map_or(0, |s| s.hurt_time),
            on_ground: seen.map_or_else(|| entity.on_ground(h).unwrap_or(true), |s| s.on_ground),
            distance,
            invisible: entity.is_invisible(h).unwrap_or(false),
            empty_hand: living.is_some_and(|l| is_empty(l.equipment(h, EquipmentSlot::MainHand))),
            naked,
            type_id,
            pos,
        });
    }
    out
}

/// `LivingEntity.hasLineOfSight`: eye to eye, through block collision shapes only.
pub fn can_see(host: &dyn ClientHost, me: &Me, t: &Target) -> bool {
    let h: &dyn Host = host;
    if let Some(v) = me.living.has_line_of_sight(h, t.entity) {
        return v;
    }
    let eye = t.entity.eye_position(h).unwrap_or_else(|| t.center());
    super::world::line_clear(host, me.eye, eye)
}

/// TargetFilter's `Teams by color` (`core::teams`); its `Teams by server` has no client read.
pub fn is_teammate(_host: &dyn ClientHost, t: &Target) -> bool {
    t.kind == Kind::Player && super::teams::is_teammate(&t.name)
}

/// AntiBot's bot check is only active on the 1.7.10 branch of the Java: always false here.
pub fn is_bot(_t: &Target) -> bool {
    false
}

/// `EntityTargetFilterValue.is_valid_target`, checks in the Java's order.
pub fn is_valid(filter: &FilterValue, t: &Target, me: &Me, host: &dyn ClientHost, social: &Social) -> bool {
    if t.kind == Kind::Ambient && !filter.peaceful() {
        return false;
    }
    if t.health <= 0.0 {
        return false;
    }
    if filter.ignore_invisible() && t.invisible_without_equipment() {
        return false;
    }
    if filter.ignore_behind_walls() && !can_see(host, me, t) {
        return false;
    }
    if t.kind == Kind::Player && social.is_friend(&t.name) {
        return false;
    }
    match t.kind {
        Kind::Player => {
            if !filter.players() {
                return false;
            }
            if social.is_enemy(&t.name) {
                return true;
            }
            if filter.ignore_naked() && t.empty_hand && t.naked {
                return false;
            }
            !is_teammate(host, t) && !is_bot(t)
        }
        Kind::Mob => filter.mobs(),
        Kind::Peaceful => filter.peaceful(),
        Kind::Ambient | Kind::Other => filter.peaceful(),
    }
}

/// `ClientSettings.is_valid_target` for modules without their own filter.
pub fn is_valid_default(t: &Target, host: &dyn ClientHost, social: &Social, reject_invisible: bool) -> bool {
    if t.kind == Kind::Ambient || t.health <= 0.0 {
        return false;
    }
    if reject_invisible && t.invisible_without_equipment() {
        return false;
    }
    if t.kind == Kind::Player && social.is_friend(&t.name) {
        return false;
    }
    !is_teammate(host, t) && !is_bot(t)
}

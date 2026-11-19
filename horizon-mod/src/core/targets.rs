//! The local player and the living entities around it, read once per call, and the target checks
//! of `EntityTargetFilterValue` / `ClientSettings.is_valid_target` (spec `core.md` section 8).

use mod_api::{ClientHost, EntityRef, EquipmentSlot, Host, LevelRef, LivingRef, MobCategory};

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
    pub on_ground: bool,
    pub velocity: [f64; 3],
}

impl Me {
    pub fn read(host: &dyn ClientHost) -> Option<Me> {
        let entity = host.local_player()?.entity();
        let h: &dyn Host = host;
        let pos = entity.position(h)?;
        let [yaw, pitch] = entity.rotation(h)?;
        Some(Me {
            entity,
            living: host.living(entity)?,
            level: entity.level(h)?,
            eye: entity.eye_position(h).unwrap_or([pos[0], pos[1] + 1.62, pos[2]]),
            pos,
            rotation: (yaw, pitch),
            on_ground: entity.on_ground(h).unwrap_or(false),
            velocity: entity.velocity(h).unwrap_or_default(),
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
    pub living: LivingRef,
    pub kind: Kind,
    /// Plain name (`getName`): the player name for players.
    pub name: String,
    /// `minecraft:zombie`.
    pub type_id: String,
    pub pos: [f64; 3],
    pub bbox: Aabb,
    pub health: f32,
    pub max_health: f32,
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

fn kind_of(host: &dyn Host, entity: EntityRef, type_id: &str) -> Kind {
    if type_id == "minecraft:player" {
        return Kind::Player;
    }
    match entity.classification(host) {
        Some(MobCategory::Monster) => Kind::Mob,
        Some(MobCategory::Creature) => Kind::Peaceful,
        Some(MobCategory::Ambient) => Kind::Ambient,
        _ if matches!(type_id, "minecraft:villager" | "minecraft:snow_golem") => Kind::Peaceful,
        _ => Kind::Other,
    }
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
        let Some(living) = host.living(entity) else { continue };
        let Some(pos) = entity.position(h) else { continue };
        let health = living.health(h).unwrap_or(0.0);
        if health <= 0.0 {
            continue;
        }
        let distance = ((pos[0] - x).powi(2) + (pos[1] - y).powi(2) + (pos[2] - z).powi(2)).sqrt();
        if distance > radius {
            continue;
        }
        let type_id = entity.kind(h).map(|k| k.id(h)).unwrap_or_default();
        let kind = kind_of(h, entity, &type_id);
        let naked = kind == Kind::Player
            && [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet]
                .into_iter()
                .all(|slot| is_empty(living.equipment(h, slot)));
        out.push(Target {
            entity,
            living,
            kind,
            name: entity.name(h).unwrap_or_default(),
            bbox: entity.bounding_box(h).unwrap_or([pos, pos]),
            health,
            max_health: living.max_health(h).unwrap_or(20.0),
            distance,
            invisible: entity.is_invisible(h).unwrap_or(false),
            empty_hand: is_empty(living.equipment(h, EquipmentSlot::MainHand)),
            naked,
            type_id,
            pos,
        });
    }
    out
}

/// Team detection (AntiBot's `Teams by color/server`) is not ported yet: nobody is a teammate.
pub fn is_teammate(_host: &dyn ClientHost, _t: &Target) -> bool {
    false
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
    if filter.ignore_behind_walls() && me.living.has_line_of_sight(host, t.entity) == Some(false) {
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

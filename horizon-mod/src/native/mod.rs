//! The native route: `[[inject]]` listeners at game points, and the state they read.
//!
//! Listeners run inside game code, often with no host, so they cannot reach the registry. Modules set
//! the knobs here from their tick hooks, and the listeners read them. Every knob goes back to its
//! neutral value when its module turns off, so nothing outlives the module that set it.
//!
//! The listeners need the launcher's `mod_points` crate, which cargo builds do not have. The launcher
//! compiles the mod optimized, without debug assertions (and refuses Cargo features), so the listeners
//! build only there: `cargo check`/`test` in the dev profile skip them, and a local
//! `cargo build --release` does not build. Each target is listed in `TARGETS.md` next to this file.
//!
//! `[[native.mixin]]` is not used: at this pin the mixin tool's copy of a function keeps its file's
//! `use` lines, and the files the movement and packet code live in import private items
//! (`living_attributes::attribute_error`, `api_values::TryIntoApi`), so those copies do not compile.
//! The local player's velocity is changed through the public `ClientHost::push_player` instead.

#[cfg(not(debug_assertions))]
pub mod points;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};

/// An `f64` the game thread reads from listeners.
pub struct Knob(AtomicU64);

impl Knob {
    pub const fn new(value: f64) -> Self {
        Self(AtomicU64::new(value.to_bits()))
    }

    pub fn set(&self, value: f64) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f64 {
        f64::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// A switch the game thread reads from listeners.
pub struct Flag(AtomicBool);

impl Flag {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    pub fn set(&self, on: bool) {
        self.0.store(on, Ordering::Relaxed);
    }

    pub fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Timer: the client's tick speed multiplier (1 = vanilla), read by `tick_target_millis`.
pub static TIMER: Knob = Knob::new(1.0);
/// Reach: the entity interaction range while it is extended, 0 when off.
pub static REACH: Knob = Knob::new(0.0);
/// HitBoxes: extra range so the game's own reach check accepts a hit on the widened box.
pub static HITBOX_BONUS: Knob = Knob::new(0.0);
/// Killaura: the entity range while it has a target to attack, 0 otherwise.
pub static AURA_RANGE: Knob = Knob::new(0.0);
/// Killaura owns the targeting override; HitBoxes leaves it alone meanwhile.
pub static AURA_BUSY: Flag = Flag::new();
/// SafeWalk: the local player's entity id plus one while it holds the edge, 0 when off.
pub static SAFE_WALK: AtomicU64 = AtomicU64::new(0);
/// KeepSprint: keep the sprint an attack would stop.
pub static KEEP_SPRINT: Flag = Flag::new();

/// `Game::interaction_range` (return): the entity range, raised by Reach, Killaura and HitBoxes.
pub fn entity_range(attribute: &str, range: f64) -> f64 {
    if attribute != "minecraft:entity_interaction_range" {
        return range;
    }
    let base = range.max(REACH.get()).max(AURA_RANGE.get());
    base + HITBOX_BONUS.get().max(0.0)
}

/// `player_stays_on_ground_surface`: true to hold the player to the edge.
pub fn safe_walk(entity: u32) -> bool {
    let id = SAFE_WALK.load(Ordering::Relaxed);
    id != 0 && id - 1 == u64::from(entity)
}

/// Server packets that may have set this player's velocity since the last tick (`SIGNAL_*` bits).
static SIGNAL: AtomicU8 = AtomicU8::new(0);
pub const SIGNAL_MOTION: u8 = 1;
pub const SIGNAL_EXPLODE: u8 = 2;

/// `client_packet`: note the packets that carry knockback. `SetEntityMotion` names no entity the
/// API shows, so Velocity's velocity check decides whether it was this player's.
pub fn note_packet(id: &str) {
    let bit = match id {
        "minecraft:set_entity_motion" => SIGNAL_MOTION,
        "minecraft:explode" => SIGNAL_EXPLODE,
        _ => return,
    };
    SIGNAL.fetch_or(bit, Ordering::Relaxed);
}

/// The knockback packets seen since the last call.
pub fn take_signal() -> u8 {
    SIGNAL.swap(0, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knobs_round_trip() {
        let k = Knob::new(1.5);
        assert_eq!(k.get(), 1.5);
        k.set(-0.25);
        assert_eq!(k.get(), -0.25);
        let f = Flag::new();
        assert!(!f.get());
        f.set(true);
        assert!(f.get());
    }

    #[test]
    fn ranges_and_signals() {
        REACH.set(0.0);
        HITBOX_BONUS.set(0.0);
        assert_eq!(entity_range("minecraft:entity_interaction_range", 3.0), 3.0);
        REACH.set(3.5);
        assert_eq!(entity_range("minecraft:entity_interaction_range", 3.0), 3.5);
        assert_eq!(entity_range("minecraft:block_interaction_range", 4.5), 4.5);
        REACH.set(0.0);
        assert!(!safe_walk(5));
        note_packet("minecraft:explode");
        note_packet("minecraft:set_entity_motion");
        note_packet("minecraft:ping");
        assert_eq!(take_signal(), SIGNAL_MOTION | SIGNAL_EXPLODE);
        assert_eq!(take_signal(), 0);
    }
}

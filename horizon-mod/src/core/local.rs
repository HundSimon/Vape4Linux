//! What a client of a server knows but the host does not answer, kept by the mod itself.
//!
//! On a client the host answers only a few entity reads: another entity's health, equipment,
//! classification and flags are server-side, and so are the local player's on-ground flag,
//! hurt timers and attack cooldown. This module rebuilds them:
//! - each drawn mob's hurt and death time and on-ground flag, from `render_living_pre`;
//! - the local player's hurt timers, from its health going down;
//! - the local player's attack cooldown (`attackStrengthTicker`), counted the way `Player.tick`
//!   and `Minecraft.startAttack` count it.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ClientHost, Hand, Host, MobRender};

/// One mob as it was last drawn.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    pub hurt_time: i32,
    pub death_time: i32,
    pub on_ground: bool,
    pub body_yaw: f32,
    /// The client tick it was drawn on.
    pub tick: u64,
}

#[derive(Default)]
struct Local {
    tick: u64,
    seen: HashMap<u32, Seen>,
    health: Option<f32>,
    invulnerable_time: i32,
    hurt_time: i32,
    attack_ticker: i32,
    held: Option<String>,
    attack_speed: f64,
    /// The local player's height at the last tick, its last change, and the blocks fallen since
    /// it last stood (`fallDistance`, which a client host does not answer).
    last_y: Option<f64>,
    dy: f64,
    fall: f64,
}

static LOCAL: Mutex<Option<Local>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Local) -> R) -> R {
    let mut g = LOCAL.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(|| Local { attack_speed: 4.0, ..Local::default() }))
}

/// `render_living_pre`: remember what the frame shows of this mob.
pub fn record(m: &MobRender<'_>) {
    with(|l| {
        let tick = l.tick;
        l.seen.insert(
            m.id,
            Seen { hurt_time: m.hurt_time, death_time: m.death_time, on_ground: m.on_ground, body_yaw: m.body_yaw, tick },
        );
    });
}

/// The mob's last drawn state, if it was drawn in the last second.
pub fn seen(id: u32) -> Option<Seen> {
    with(|l| l.seen.get(&id).copied().filter(|s| l.tick.saturating_sub(s.tick) <= 20))
}

/// Once a client tick (`client_tick_pre`), before the modules.
pub fn tick(host: &dyn ClientHost) {
    let h: &dyn Host = host;
    let me = host.local_player().map(|p| p.entity());
    let living = me.and_then(|e| host.living(e));
    let health = living.and_then(|l| l.health(h));
    let held = living.and_then(|l| l.hand_item(h, Hand::Main)).map(|s| s.item().id(h));
    let speed = living.and_then(|l| l.attribute_value(h, "minecraft:attack_speed"));
    let feet = super::targets::Me::read(host).map(|m| (m.pos[1], m.on_ground));
    with(|l| {
        if let Some((y, ground)) = feet {
            l.dy = l.last_y.map_or(0.0, |last| y - last);
            l.fall = fall_step(l.fall, l.dy, ground);
            l.last_y = Some(y);
        }
        l.tick += 1;
        let now = l.tick;
        l.seen.retain(|_, s| now.saturating_sub(s.tick) <= 40);
        l.attack_ticker = l.attack_ticker.saturating_add(1);
        l.invulnerable_time = (l.invulnerable_time - 1).max(0);
        l.hurt_time = (l.hurt_time - 1).max(0);
        if let (Some(old), Some(new)) = (l.health, health) {
            if new < old - 1e-3 && l.invulnerable_time <= 10 {
                l.invulnerable_time = 20;
                l.hurt_time = 10;
            }
        }
        l.health = health;
        if held != l.held {
            l.attack_ticker = 0;
            l.held = held;
        }
        if let Some(s) = speed.filter(|s| *s > 0.0) {
            l.attack_speed = s;
        }
    });
}

/// The player attacked or swung at nothing: the cooldown starts again.
pub fn reset_attack() {
    with(|l| l.attack_ticker = 0);
}

/// `Player.getAttackStrengthScale(adjust)`: 0 just after an attack, 1 when fully charged.
pub fn attack_scale(adjust: f32) -> f32 {
    with(|l| scale(l.attack_ticker, adjust, l.attack_speed))
}

fn scale(ticker: i32, adjust: f32, attack_speed: f64) -> f32 {
    let delay = (20.0 / attack_speed) as f32;
    ((ticker as f32 + adjust) / delay).clamp(0.0, 1.0)
}

/// The local player's `invulnerableTime` (20 when hurt, counting down) and `hurtTime` (10).
pub fn my_hurt() -> (i32, i32) {
    with(|l| (l.invulnerable_time, l.hurt_time))
}

/// `invulnerableTime` of another entity as a client sees it: set to 20 with the hurt flash
/// (hurt time 10) and counting down with it; 0 when it was not drawn lately.
pub fn invulnerable_of(entity: mod_api::EntityRef) -> i32 {
    seen(entity.id()).map_or(0, |s| if s.hurt_time > 0 { s.hurt_time + 10 } else { 0 })
}

/// One tick of `fallDistance`: grows by the drop, cleared on the ground.
pub fn fall_step(fall: f64, dy: f64, on_ground: bool) -> f64 {
    if on_ground {
        0.0
    } else if dy < 0.0 {
        fall - dy
    } else {
        fall
    }
}

/// The local player's `(height change last tick, fall distance)`.
pub fn my_fall() -> (f64, f64) {
    with(|l| (l.dy, l.fall))
}

/// `RotationUtil.u`: falling and has fallen 1.5 blocks, so a mace hit smashes.
pub fn will_smash() -> bool {
    let (dy, fall) = my_fall();
    dy < 0.0 && fall >= 1.5
}

/// The client tick counter.
pub fn now_tick() -> u64 {
    with(|l| l.tick)
}

/// Forget everything (world change).
pub fn clear() {
    with(|l| {
        let speed = l.attack_speed;
        *l = Local { attack_speed: speed, ..Local::default() };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_scale() {
        // A sword: 1.6 attacks a second, a full charge after 12.5 ticks.
        assert_eq!(scale(0, 0.0, 1.6), 0.0);
        assert!((scale(6, 0.25, 1.6) - 0.5).abs() < 1e-6);
        assert_eq!(scale(13, 0.0, 1.6), 1.0);
        // An empty hand: 4 a second, 5 ticks.
        assert_eq!(scale(5, 0.0, 4.0), 1.0);
    }
}

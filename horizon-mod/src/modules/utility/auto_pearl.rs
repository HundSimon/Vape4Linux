//! AutoPearl (`module/utility/AutoPearl.java`). Follows an enemy's ender pearl: works out
//! where it lands, turns toward that spot with the pitch that throws a pearl there, and throws
//! one. "On bind" looks at the pearls in flight when it is turned on and turns off again;
//! "Aggro" throws as soon as an enemy throws.
//!
//! A pearl's owner is the nearest player to it within 10 blocks when it is first seen, as in
//! the Java. Pearls are noticed by the client's entity walk (the Java had an entity-join event).
//! Horizon has no outgoing-rotation override, so "Silent aim" turns the real view as well.

use std::collections::HashSet;

use mod_api::{ClientHost, ClipBlock, ClipFluid, EntityRef, Host, LevelRef};

use crate::core::actions::Action;
use crate::core::inventory::{Inv, HOTBAR};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{self, Accel, Driver, Fixed};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, ModeValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoPearl",
    category: Category::Utility,
    description: "Aims and throws a pearl at an enemies pearl trajectory.",
    default_key: None,
    visible_by_default: true,
    // (int) -5394869744341811456L
    color: 0xFF00_FF00,
};

const ID_ALLOWED: &str = "Limit to items-autopearl-alloweditems";
const PEARL: &str = "minecraft:ender_pearl";
const OWNER_RANGE: f64 = 10.0;
const SPEED: f64 = 1.5;
const GRAVITY: f64 = 0.03;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Acquire,
    Claim,
    Aiming,
    PendingThrow,
    PendingReset,
}

/// `calculatePitch`: the flatter of the two pitches that throw a pearl (1.5 blocks a tick,
/// 0.03 gravity) from `from` to `to`, or None out of range.
pub fn throw_pitch(from: [f64; 3], to: [f64; 3]) -> Option<f32> {
    let v2 = SPEED * SPEED;
    let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
    let h = (dx * dx + dz * dz).sqrt();
    let dy = to[1] - from[1];
    let disc = v2 * v2 - GRAVITY * (GRAVITY * h * h + 2.0 * dy * v2);
    if disc < 0.0 {
        return None;
    }
    let low = ((v2 - disc.sqrt()) / (GRAVITY * h)).atan();
    let p = (-low.to_degrees()) as f32;
    if p.is_nan() {
        return None;
    }
    // Five degrees steeper, away from level.
    let p = if p < 0.0 { p - 5.0 } else if p > 0.0 { p + 5.0 } else { p };
    Some(p.clamp(-90.0, 90.0))
}

/// The yaw that faces `to` from `from`.
fn yaw_to(from: [f64; 3], to: [f64; 3]) -> f32 {
    (-(to[0] - from[0])).atan2(to[2] - from[2]).to_degrees() as f32
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `predictLandingPosition`: steps the pearl until it hits a block (water lets it through).
fn landing(h: &dyn Host, level: LevelRef, mut pos: [f64; 3], mut v: [f64; 3], in_water: bool) -> Option<[f64; 3]> {
    let drag = if in_water { 0.8 } else { 0.99 };
    for _ in 0..600 {
        let next = [pos[0] + v[0], pos[1] + v[1], pos[2] + v[2]];
        if let Some(hit) = level.clip(h, pos, next, ClipBlock::Collider, ClipFluid::None).filter(|c| !c.miss) {
            return Some(hit.location);
        }
        pos = next;
        if pos[1] < -128.0 {
            return None;
        }
        v = [v[0] * drag, v[1] * drag - GRAVITY, v[2] * drag];
    }
    None
}

#[derive(Clone, Copy, Debug)]
struct Tracked {
    pearl: EntityRef,
    owner: EntityRef,
}

pub struct AutoPearl {
    mode: ModeValue,
    aim_speed: NumberValue,
    angle_limit: NumberValue,
    min_health: NumberValue,
    distance_limit: NumberValue,
    vertical_check: BoolValue,
    cooldown: NumberValue,
    silent_aim: BoolValue,
    limit_to_items: BoolValue,
    allowed_items: ListValue,
    state: State,
    state_at: u64,
    /// Pearls seen so far, with their owner (None: no player near it).
    seen: Vec<(EntityRef, Option<EntityRef>)>,
    handled: HashSet<EntityRef>,
    pending: Option<Tracked>,
    lock: Option<(Tracked, [f64; 3])>,
    ctrl: Option<Fixed>,
    driver: Driver,
    thrown_at: Option<u64>,
    throw_timer: u64,
    saved: u8,
    off: bool,
}

impl Default for AutoPearl {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["On bind", "Aggro"], 0),
            aim_speed: NumberValue::new("Aim speed", "Aim speed", 5.0, 0.1, 15.0, 0.5),
            angle_limit: NumberValue::new("Angle limit", "Angle limit", 180.0, 30.0, 360.0, 5.0),
            min_health: NumberValue::new("Min health", "Min health", 5.0, 1.0, 20.0, 1.0),
            distance_limit: NumberValue::new("Distance limit", "Distance limit", 6.0, 0.0, 10.0, 0.1),
            vertical_check: BoolValue::new("Vertical check", "Vertical check", false),
            cooldown: NumberValue::new("Pearl cooldown", "Pearl cooldown", 1.0, 0.0, 15.0, 0.1),
            silent_aim: BoolValue::new("Silent aim", "Silent aim", false),
            limit_to_items: BoolValue::new("Limit to items", "Limit to items", true),
            allowed_items: ListValue::new(ID_ALLOWED, "Allowed items", &["swords", "ender pearl", "hand"]),
            state: State::Acquire,
            state_at: 0,
            seen: Vec::new(),
            handled: HashSet::new(),
            pending: None,
            lock: None,
            ctrl: None,
            driver: Driver::default(),
            thrown_at: None,
            throw_timer: 0,
            saved: 0,
            off: false,
        }
    }
}

impl AutoPearl {
    fn on_bind(&self) -> bool {
        self.mode.is("On bind")
    }

    fn reset(&mut self, cx: &mut Cx) {
        cx.claims.rotation.release(INFO.name);
        (self.lock, self.pending, self.ctrl, self.state, self.state_at) = (None, None, None, State::Acquire, cx.now);
    }

    fn pearl_slot(inv: &Inv) -> Option<u8> {
        (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| s.id == PEARL)).map(|i| i as u8)
    }

    fn on_cooldown(&self, now: u64) -> bool {
        let secs = self.cooldown.get() as u64;
        secs > 0 && self.thrown_at.is_some_and(|t| now.saturating_sub(t) / 1000 < secs)
    }

    fn holding_allowed(&self, host: &dyn ClientHost, me: &Me, inv: &Inv) -> bool {
        !self.limit_to_items.get()
            || inv.get(HOTBAR + inv.selected).is_some_and(|s| s.id == PEARL)
            || items::held_matches(&self.allowed_items, host, me, false)
    }

    fn healthy(&self, h: &dyn Host, me: &Me) -> bool {
        me.living.health(h).is_some_and(|hp| hp > 0.0 && f64::from(hp) >= self.min_health.get())
    }

    fn source(me: &Me) -> [f64; 3] {
        let y = f64::from(me.rotation.0).to_radians();
        [me.pos[0] - y.cos() * 0.16, me.eye[1] - 0.1, me.pos[2] - y.sin() * 0.16]
    }

    /// `isLandingValid`: in front within the angle limit, far enough, not too high, throwable.
    fn landing_ok(&self, me: &Me, at: [f64; 3]) -> bool {
        let angle = rotation::wrap(yaw_to(me.pos, at) - me.rotation.0).abs();
        if f64::from(angle) > self.angle_limit.get() / 2.0 || dist(me.pos, at) <= self.distance_limit.get() {
            return false;
        }
        if self.vertical_check.get() && at[1] - me.pos[1] >= 7.0 {
            return false;
        }
        throw_pitch(Self::source(me), at).is_some()
    }

    /// `shouldThrowAt`: the landing spot of an enemy pearl worth following, if this one is.
    fn worth(&self, host: &dyn ClientHost, me: &Me, inv: &Inv, now: u64, t: Tracked) -> Option<[f64; 3]> {
        let h: &dyn Host = host;
        if Self::pearl_slot(inv).is_none() || !self.holding_allowed(host, me, inv) || !self.healthy(h, me) || self.on_cooldown(now) {
            return None;
        }
        if self.ctrl.as_ref().is_some_and(|c| !c.complete) || t.owner == me.entity || self.handled.contains(&t.pearl) {
            return None;
        }
        if t.pearl.on_ground(h).unwrap_or(false) {
            return None;
        }
        let (pos, vel) = (t.pearl.position(h)?, t.pearl.velocity(h)?);
        let at = landing(h, me.level, pos, vel, t.pearl.is_in_water(h).unwrap_or(false))?;
        let owner = t.owner.position(h)?;
        (dist(me.pos, at) > dist(me.pos, owner) && self.landing_ok(me, at)).then_some(at)
    }

    /// Pearls in flight, newest first; new enemy pearls become `pending`.
    fn track(&mut self, host: &dyn ClientHost, me: &Me, now: u64) -> Vec<Tracked> {
        let h: &dyn Host = host;
        let r = 64.0;
        let [x, y, z] = me.pos;
        let all = me.level.entities_in(h, [x - r, y - r, z - r], [x + r, y + r, z + r]).unwrap_or_default();
        let players: Vec<(EntityRef, [f64; 3])> = all
            .iter()
            .filter(|e| e.kind(h).is_some_and(|k| k.id(h) == "minecraft:player"))
            .filter_map(|e| Some((*e, e.position(h)?)))
            .collect();
        let pearls: Vec<EntityRef> = all.into_iter().filter(|e| e.kind(h).is_some_and(|k| k.id(h) == PEARL)).collect();
        self.seen.retain(|(p, _)| pearls.contains(p));
        self.handled.retain(|p| pearls.contains(p));
        let mut out = Vec::new();
        for p in pearls {
            let owner = match self.seen.iter().find(|(q, _)| *q == p) {
                Some((_, o)) => *o,
                None => {
                    let pos = p.position(h);
                    let o = pos.and_then(|pp| {
                        players.iter().map(|(e, ep)| (*e, dist(*ep, pp))).filter(|(_, d)| *d <= OWNER_RANGE).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(e, _)| e)
                    });
                    self.seen.push((p, o));
                    if let Some(o) = o {
                        if o == me.entity {
                            // Our own throw starts the cooldown.
                            self.thrown_at = Some(now);
                        } else {
                            self.pending = Some(Tracked { pearl: p, owner: o });
                        }
                    }
                    o
                }
            };
            if let Some(owner) = owner {
                out.push(Tracked { pearl: p, owner });
            }
        }
        out.reverse();
        out
    }

    fn begin(&mut self, me: &Me, t: Tracked, at: [f64; 3], cx: &mut Cx) {
        let Some(pitch) = throw_pitch(Self::source(me), at) else { return };
        let yaw = rotation::continue_yaw(me.rotation.0, yaw_to(me.eye, at));
        let mut c = Fixed::new(yaw, pitch);
        c.speed = self.aim_speed.get() as f32 * 0.2;
        c.tolerance = 0.5;
        c.clamp_step_to_remaining = true;
        c.scale_axes_proportionally = true;
        c.accel = Accel::Linear;
        self.ctrl = Some(c);
        self.driver.reset();
        (self.lock, self.state, self.state_at) = (Some((t, at)), State::Claim, cx.now);
    }
}

impl Module for AutoPearl {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.mode),
            ValueRef::Number(&mut self.aim_speed),
            ValueRef::Number(&mut self.angle_limit),
            ValueRef::Number(&mut self.min_health),
            ValueRef::Number(&mut self.distance_limit),
            ValueRef::Bool(&mut self.vertical_check),
            ValueRef::Number(&mut self.cooldown),
            ValueRef::Bool(&mut self.silent_aim),
            ValueRef::Bool(&mut self.limit_to_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != ID_ALLOWED || self.limit_to_items.get()
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 7);
        self.off = false;
        self.reset(cx);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.state == State::PendingReset {
            cx.actions.push(Action::SelectSlot(self.saved));
        }
        self.reset(cx);
    }

    fn level_unload(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.seen.clear();
        self.handled.clear();
        self.reset(cx);
    }

    fn wants_disable(&self) -> bool {
        self.off
    }

    fn debug(&self) -> String {
        format!("{:?} lock {:?} seen {}", self.state, self.lock.map(|l| l.1), self.seen.len())
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
        let h: &dyn Host = host;
        let now = cx.now;
        let tracked = self.track(host, &me, now);
        if self.state != State::Acquire && now.saturating_sub(self.state_at) >= 5000 {
            self.reset(cx);
        }
        if matches!(self.state, State::Claim | State::Aiming | State::PendingThrow) {
            let landing_ok = self.lock.is_none_or(|(_, at)| self.landing_ok(&me, at));
            if !self.holding_allowed(host, &me, &inv) || !self.healthy(h, &me) || !landing_ok {
                return self.reset(cx);
            }
        }
        match self.state {
            State::Acquire => {
                if self.on_bind() {
                    if let Some((t, at)) = tracked.iter().find_map(|&t| Some((t, self.worth(host, &me, &inv, now, t)?))) {
                        self.begin(&me, t, at, cx);
                    } else {
                        self.off = true;
                    }
                } else if let Some(t) = self.pending.take() {
                    if let Some(at) = self.worth(host, &me, &inv, now, t) {
                        self.begin(&me, t, at, cx);
                    }
                }
            }
            State::Claim => {
                if let Some((t, _)) = self.lock.filter(|_| cx.claims.rotation.acquire(INFO.name)) {
                    self.handled.insert(t.pearl);
                    self.state = State::Aiming;
                }
            }
            State::Aiming => {
                if self.ctrl.as_ref().is_some_and(|c| c.complete) {
                    (self.state, self.throw_timer) = (State::PendingThrow, now);
                }
            }
            State::PendingThrow => {
                if now.saturating_sub(self.throw_timer) < 100 {
                    return;
                }
                let Some(slot) = Self::pearl_slot(&inv) else {
                    self.off = true;
                    return self.reset(cx);
                };
                self.saved = inv.selected as u8;
                cx.actions.push(Action::SelectSlot(slot));
                cx.actions.push(Action::Click("key.use"));
                self.thrown_at = Some(now);
                self.state = State::PendingReset;
            }
            State::PendingReset => {
                cx.actions.push(Action::SelectSlot(self.saved));
                self.reset(cx);
                if self.on_bind() {
                    self.off = true;
                }
            }
        }
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !matches!(self.state, State::Aiming | State::PendingThrow) || !cx.claims.rotation.is_owned_by(INFO.name) {
            return;
        }
        let (Some(me), Some(ctrl)) = (Me::read(host), self.ctrl.as_mut()) else { return };
        let sens = host.input_options().sensitivity;
        if let Some((yaw, pitch)) = self.driver.run(ctrl, me.rotation, sens, cx.now) {
            cx.actions.push(Action::Rotate { yaw, pitch });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch() {
        // Level ground 20 blocks out: a low arc, five degrees steeper than the exact one.
        let p = throw_pitch([0.0, 65.0, 0.0], [0.0, 64.0, 20.0]).unwrap();
        assert!((-12.0..-5.0).contains(&p), "{p}");
        assert!(throw_pitch([0.0, 65.0, 0.0], [0.0, 65.0, 500.0]).is_none());
        assert!((yaw_to([0.0; 3], [1.0, 0.0, 0.0]) - -90.0).abs() < 1e-3);
    }
}

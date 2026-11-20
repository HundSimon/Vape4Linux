//! Velocity (`module/combat/Velocity.java`). Reduces the knockback the server sends this player.
//!
//! Horizon's `client_packet` is read-only and shows only the packet id, so the knockback is found from
//! the velocity: the module keeps the player's velocity at each tick's end (`tick_post`); at the next
//! tick's start, when a `set_entity_motion` or `explode` packet came in (`native::take_signal`) and the
//! velocity changed, the change is the knockback (a motion packet replaces the velocity, an explosion
//! adds to it). The kept part is set back with `push_player`. With "Ticks" above 0 the knockback lands
//! as sent and is cut `Ticks` ticks later, as the Java's `onTick` does. Kite mode raises knockback
//! while the player faces an opponent who does not face back.
//!
//! The Java's profile migration (old "Mode" values naming Jump or Lag) is not ported: those profiles
//! predate this port. Its decimal truncation in `scaleMotion` is dropped (a plain multiply).

use mod_api::{ClientHost, Host};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation;
use crate::core::targets::{self, Kind, Me};
use crate::core::value::{BoolValue, NumberValue, ValueRef};
use crate::core::actions::Action;
use crate::native::{self, SIGNAL_MOTION};

static INFO: ModuleInfo = ModuleInfo {
    name: "Velocity",
    category: Category::Utility,
    description: "Reduces knockback taken",
    default_key: None,
    visible_by_default: true,
    // (int) 2393379545127256196L
    color: 0xFFFF_0084,
};

/// What Velocity does to the next knockback, set each tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plan {
    /// Percent of packets that are changed.
    pub chance: f64,
    /// Percent of the knockback kept.
    pub horizontal: f64,
    pub vertical: f64,
    /// Ticks to wait before reducing; 0 changes the knockback at once.
    pub delay: u32,
    /// Kite: `(horizontal, vertical)` percent when the player faces away from an opponent.
    pub kite: Option<(f64, f64)>,
    /// "Only when targeting" with nobody face to face: leave the knockback alone.
    pub skip: bool,
}

/// What happens to one knockback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Keep([f64; 3]),
    /// Let it land and reduce it after the delay.
    Delay,
}

/// `computeReducedPercents`: up to 5% more kept, and a vertical of 90% or more keeps all.
pub fn jittered(horizontal: f64, vertical: f64, jitter: f64) -> (f64, f64) {
    let h = if horizontal > 0.0 { (horizontal + 5.0 * jitter).min(100.0) } else { horizontal };
    let mut v = vertical;
    if v > 0.0 {
        v += 5.0 * jitter;
        if v >= 90.0 {
            v = 100.0;
        }
    }
    (h, v)
}

/// The packet rule, with the two random draws passed in (`roll`, `jitter` in 0..1).
pub fn rule(plan: &Plan, v: [f64; 3], roll: f64, jitter: f64) -> Outcome {
    // `rollChance`: an int in 0..100 at least 100 - chance.
    if plan.skip || (roll * 100.0).floor() < 100.0 - plan.chance {
        return Outcome::Keep(v);
    }
    if let Some((kh, kv)) = plan.kite {
        let (h, y) = (kh / 100.0, kv / 100.0);
        return Outcome::Keep([v[0] * h, v[1] * y, v[2] * h]);
    }
    if plan.delay > 0 {
        return if v.iter().any(|c| c.abs() >= 0.005) { Outcome::Delay } else { Outcome::Keep(v) };
    }
    let (h, y) = jittered(plan.horizontal, plan.vertical, jitter);
    Outcome::Keep([v[0] * h / 100.0, v[1] * y / 100.0, v[2] * h / 100.0])
}

/// The knockback that reached the player between its last tick's end (`end`) and now (`v`), given
/// the packets seen: `(knockback, added)`; an explosion adds to the velocity, a motion packet
/// replaces it.
pub fn received(signal: u8, end: Option<[f64; 3]>, v: [f64; 3]) -> Option<([f64; 3], bool)> {
    let end = end?;
    if signal == 0 || v.iter().zip(end).all(|(a, b)| (a - b).abs() < 1e-9) {
        return None;
    }
    if signal & SIGNAL_MOTION != 0 {
        Some((v, false))
    } else {
        Some(([v[0] - end[0], v[1] - end[1], v[2] - end[2]], true))
    }
}

/// The Java's delayed reduction: x and z scaled, y too when it points up.
pub fn scale_late(v: [f64; 3], horizontal: f64, vertical: f64) -> [f64; 3] {
    let y = if v[1] > 0.0 { v[1] * vertical } else { v[1] };
    [v[0] * horizontal, y, v[2] * horizontal]
}

fn kick(from: [f64; 3], to: [f64; 3]) -> [f64; 3] {
    [to[0] - from[0], to[1] - from[1], to[2] - from[2]]
}

pub struct Velocity {
    chance: NumberValue,
    horizontal: NumberValue,
    vertical: NumberValue,
    ticks: NumberValue,
    kite_mode: BoolValue,
    kite_horizontal: NumberValue,
    kite_vertical: NumberValue,
    always_kite: BoolValue,
    only_targeting: BoolValue,
    water_check: BoolValue,
    pending: bool,
    remaining: i32,
    end: Option<[f64; 3]>,
}

impl Default for Velocity {
    fn default() -> Self {
        Self {
            chance: NumberValue::new("Chance", "Chance", 40.0, 0.0, 100.0, 1.0),
            horizontal: NumberValue::new("Horizontal", "Horizontal", 90.0, 0.0, 100.0, 1.0),
            vertical: NumberValue::new("Vertical", "Vertical", 100.0, 0.0, 100.0, 1.0),
            ticks: NumberValue::new("Ticks", "Ticks", 1.0, 0.0, 10.0, 1.0),
            kite_mode: BoolValue::new("Kite mode", "Kite mode", false),
            kite_horizontal: NumberValue::new("Kite mode-Kite horizontal", "Kite horizontal", 120.0, 100.0, 300.0, 1.0),
            kite_vertical: NumberValue::new("Kite mode-Kite vertical", "Kite vertical", 120.0, 100.0, 300.0, 1.0),
            always_kite: BoolValue::new("Kite mode-Always Kite", "Always Kite", false),
            only_targeting: BoolValue::new("Only when targeting", "Only when targeting", false),
            water_check: BoolValue::new("Water check", "Water check", false),
            pending: false,
            remaining: 0,
            end: None,
        }
    }
}

/// `RotationUtil.P/o(entity, 6, 60)`: whether `from` (at `eye` looking along `rot`) has `to` within
/// half of a 60 degree cone.
pub fn faces(eye: [f64; 3], rot: (f32, f32), to: [f64; 3]) -> bool {
    let (yaw, _) = rotation::aim(eye, to);
    rotation::wrap(yaw - rot.0).abs() <= 30.0
}

impl Velocity {
    /// `(player faces an opponent, an opponent faces the player)` within 6 blocks.
    fn facing(&self, host: &dyn ClientHost, me: &Me, cx: &Cx) -> (bool, bool) {
        let h: &dyn Host = host;
        let mut mine = false;
        let mut theirs = false;
        for t in targets::scan(host, me, 6.0) {
            if t.kind != Kind::Player || t.distance >= 6.0 || !targets::is_valid_default(&t, host, cx.social, false) {
                continue;
            }
            mine |= faces(me.eye, me.rotation, t.center());
            if let Some([yaw, pitch]) = t.entity.rotation(h) {
                let eye = t.entity.eye_position(h).unwrap_or(t.center());
                theirs |= faces(eye, (yaw, pitch), me.pos);
            }
        }
        (mine, theirs)
    }
}

impl Module for Velocity {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Number(&mut self.chance),
            ValueRef::Number(&mut self.horizontal),
            ValueRef::Number(&mut self.vertical),
            ValueRef::Number(&mut self.ticks),
            ValueRef::Bool(&mut self.kite_mode),
            ValueRef::Number(&mut self.kite_horizontal),
            ValueRef::Number(&mut self.kite_vertical),
            ValueRef::Bool(&mut self.always_kite),
            ValueRef::Bool(&mut self.only_targeting),
            ValueRef::Bool(&mut self.water_check),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        !id.starts_with("Kite mode-") || self.kite_mode.get()
    }

    fn detailed_suffix(&self) -> Option<String> {
        Some(format!("{:.0}h {:.0}v", self.horizontal.get(), self.vertical.get()))
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let h: &dyn Host = host;
        let signal = native::take_signal();
        let Some(me) = Me::read(host) else {
            self.pending = false;
            self.end = None;
            return;
        };
        if self.water_check.get() && me.entity.is_in_water(h).unwrap_or(false) {
            self.pending = false;
            return;
        }
        let v = me.velocity;
        let kite = self.kite_mode.get();
        let (mine, mut theirs) = self.facing(host, &me, cx);
        if kite && self.always_kite.get() {
            theirs = false;
        }
        let plan = Plan {
            chance: self.chance.get(),
            horizontal: self.horizontal.get(),
            vertical: self.vertical.get(),
            delay: self.ticks.get() as u32,
            kite: (mine && !theirs && kite).then(|| (self.kite_horizontal.get(), self.kite_vertical.get())),
            skip: !mine && !theirs && !kite && self.only_targeting.get(),
        };
        if let Some((kb, added)) = received(signal, self.end, v) {
            match rule(&plan, kb, cx.rng.unit(), cx.rng.unit()) {
                Outcome::Keep(kept) => {
                    let base = if added { self.end.unwrap_or_default() } else { [0.0; 3] };
                    let target = [base[0] + kept[0], base[1] + kept[1], base[2] + kept[2]];
                    cx.actions.push(Action::Push(kick(v, target)));
                }
                Outcome::Delay => {
                    self.pending = true;
                    self.remaining = plan.delay as i32;
                }
            }
        }
        if self.pending {
            if self.remaining <= 0 {
                let (hz, vt) = jittered(plan.horizontal, plan.vertical, cx.rng.unit());
                cx.actions.push(Action::Push(kick(v, scale_late(v, hz / 100.0, vt / 100.0))));
                self.pending = false;
            }
            self.remaining -= 1;
        }
    }

    fn tick_post(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.end = Me::read(host).map(|m| m.velocity);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.pending = false;
        self.end = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        let v = [1.0, 0.5, -1.0];
        let plan = Plan { chance: 100.0, horizontal: 50.0, vertical: 0.0, ..Default::default() };
        assert_eq!(rule(&plan, v, 0.0, 0.0), Outcome::Keep([0.5, 0.0, -0.5]));
        let some = Plan { chance: 40.0, ..plan };
        assert_eq!(rule(&some, v, 0.59, 0.0), Outcome::Keep(v));
        assert_eq!(rule(&some, v, 0.60, 0.0), Outcome::Keep([0.5, 0.0, -0.5]));
        assert_eq!(rule(&Plan { skip: true, ..plan }, v, 0.9, 0.0), Outcome::Keep(v));
        assert_eq!(rule(&Plan { kite: Some((200.0, 100.0)), ..plan }, v, 0.9, 0.0), Outcome::Keep([2.0, 0.5, -2.0]));
        assert_eq!(rule(&Plan { delay: 2, ..plan }, v, 0.9, 0.0), Outcome::Delay);
        assert_eq!(jittered(90.0, 100.0, 1.0), (95.0, 100.0));
        assert_eq!(jittered(98.0, 80.0, 1.0), (100.0, 85.0));
        assert_eq!(jittered(50.0, 86.0, 1.0), (55.0, 100.0));
    }

    #[test]
    fn detection() {
        let end = Some([0.1, -0.08, 0.0]);
        assert_eq!(received(SIGNAL_MOTION, end, [0.1, -0.08, 0.0]), None);
        assert_eq!(received(0, end, [0.5, 0.4, 0.0]), None);
        assert_eq!(received(SIGNAL_MOTION, None, [0.5, 0.4, 0.0]), None);
        assert_eq!(received(SIGNAL_MOTION, end, [0.5, 0.4, 0.0]), Some(([0.5, 0.4, 0.0], false)));
        let (kb, added) = received(native::SIGNAL_EXPLODE, end, [0.6, 0.42, 0.0]).unwrap();
        assert!(added && (kb[0] - 0.5).abs() < 1e-9 && (kb[1] - 0.5).abs() < 1e-9);
        assert_eq!(scale_late([1.0, 0.4, 2.0], 0.5, 0.0), [0.5, 0.0, 1.0]);
        assert_eq!(scale_late([1.0, -0.4, 2.0], 0.5, 0.0), [0.5, -0.4, 1.0]);
    }

    #[test]
    fn facing_cone() {
        let eye = [0.0, 1.6, 0.0];
        assert!(faces(eye, (0.0, 0.0), [0.0, 1.6, 5.0]));
        assert!(faces(eye, (20.0, 0.0), [0.0, 1.6, 5.0]));
        assert!(!faces(eye, (45.0, 0.0), [0.0, 1.6, 5.0]));
        assert!(!faces(eye, (180.0, 0.0), [0.0, 1.6, 5.0]));
    }
}

//! HitFlick (`module/combat/HitFlick.java`). When an attack on a valid target would happen (the
//! player's click, SilentAura's or Killaura's), it is held back; the view flicks away from the target
//! by "Angle", the attack is sent at the flicked angle through the targeting override, and the view
//! comes back. The server takes the knockback direction from the attacker's yaw, so the target is
//! pushed off to the side.
//!
//! The Java flicks a silent rotation and the camera never moves; Horizon has no outgoing-rotation
//! override, so the real view flicks and is put back where it was afterwards. Gaps: "Blink" cannot
//! hold packets back and resend them (`client_packet_send` can only cancel); the sprint cancel and
//! the forced forward/back keys of the attack tick are left out; "Select hits" takes the expected
//! hurt time as 0 ticks (HitSelect's latency tracker is not shared).

use mod_api::{ClientAttackTargetEvent, ClientHost, EntityRef, Flow};

use crate::core::actions::Action;
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation;
use crate::core::targets::{self, Me, Target};
use crate::core::value::{BoolValue, FilterValue, ListValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "HitFlick",
    category: Category::Combat,
    description: "Flicks off and on target to displace knockback angle",
    default_key: None,
    visible_by_default: true,
    // -3580417
    color: 0xFFC9_5DFF,
};

const OFFSET_RANGE: &str = "Randomize offset-Randomize offset";
const ALLOWED_ITEMS: &str = "Limit to items-hitflick-alloweditems";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Idle,
    FlickingAway,
    Attacking,
}

/// `normalizeAngle`: into 0..360.
pub fn normalize(a: f32) -> f32 {
    let n = a % 360.0;
    if n < 0.0 { n + 360.0 } else { n }
}

/// `resolveStrafeAdjustedAngle`: with "Strafe invert", strafing towards the push side flips it.
pub fn strafe_adjusted(angle: f32, invert: bool, left: bool, right: bool) -> f32 {
    if !invert || left == right {
        return angle;
    }
    let signed = rotation::wrap(angle);
    if signed.abs() <= 0.001 || (signed.abs() - 180.0).abs() <= 0.001 {
        return angle;
    }
    if (left && signed < 0.0) || (right && signed > 0.0) { normalize(-signed) } else { angle }
}

/// One tick's turn from `cur` towards `goal` of at most `max` degrees per axis.
pub fn step_toward(cur: (f32, f32), goal: (f32, f32), max: f32) -> (f32, f32) {
    let dy = rotation::wrap(goal.0 - cur.0).clamp(-max, max);
    let dp = (goal.1 - cur.1).clamp(-max, max);
    (cur.0 + dy, (cur.1 + dp).clamp(-90.0, 90.0))
}

/// The larger of the yaw and pitch errors.
fn error(cur: (f32, f32), goal: (f32, f32)) -> f32 {
    rotation::wrap(cur.0 - goal.0).abs().max(rotation::wrap(cur.1 - goal.1).abs())
}

pub struct HitFlick {
    filter: FilterValue,
    angle: NumberValue,
    chance: NumberValue,
    flick_delay: NumberValue,
    randomize: BoolValue,
    randomize_range: NumberValue,
    strafe_invert: BoolValue,
    select_hits: BoolValue,
    blink: BoolValue,
    limit_to_items: BoolValue,
    allowed_items: ListValue,

    mode: Mode,
    ticks: u32,
    flick: f32,
    target: Option<EntityRef>,
    /// The view before the flick, put back once it is over.
    home: Option<(f32, f32)>,
    last_flick: Option<u64>,
    /// The attack HitFlick sends itself goes through.
    sending: bool,
}

impl Default for HitFlick {
    fn default() -> Self {
        Self {
            filter: FilterValue::new("Target Settings HitFlick"),
            angle: NumberValue::new("Angle", "Angle", 90.0, 0.0, 360.0, 1.0),
            chance: NumberValue::new("Chance", "Chance", 100.0, 0.0, 100.0, 1.0),
            flick_delay: NumberValue::new("Flick delay", "Flick delay", 250.0, 0.0, 2000.0, 25.0),
            randomize: BoolValue::new("Randomize offset", "Randomize offset", false),
            randomize_range: NumberValue::new(OFFSET_RANGE, "Randomize offset", 0.0, 0.0, 180.0, 1.0),
            strafe_invert: BoolValue::new("Strafe invert", "Strafe invert", false),
            select_hits: BoolValue::new("Select hits", "Select hits", true),
            blink: BoolValue::new("Blink", "Blink", false),
            limit_to_items: BoolValue::new("Limit to items", "Limit to items", false),
            allowed_items: ListValue::new(ALLOWED_ITEMS, "Allowed Items", &["swords"]),
            mode: Mode::Idle,
            ticks: 0,
            flick: 0.0,
            target: None,
            home: None,
            last_flick: None,
            sending: false,
        }
    }
}

impl HitFlick {
    fn configured(&self) -> f32 {
        normalize(self.angle.get() as f32)
    }

    fn has_angle(&self) -> bool {
        rotation::wrap(self.configured()).abs() > 0.001 || (self.randomize.get() && self.randomize_range.get() > 0.001)
    }

    fn can_start(&self, host: &dyn ClientHost, me: &Me, now: u64) -> bool {
        self.has_angle()
            && host.observed_screen_id().is_none()
            && (!self.limit_to_items.get() || items::held_matches(&self.allowed_items, host, me, false))
            && self.last_flick.is_none_or(|t| now.saturating_sub(t) >= self.flick_delay.get() as u64)
    }

    fn find(&self, host: &dyn ClientHost, me: &Me, cx: &Cx, entity: EntityRef) -> Option<Target> {
        targets::scan(host, me, 6.0)
            .into_iter()
            .find(|t| t.entity == entity)
            .filter(|t| t.health > 0.0 && t.distance <= 5.0 && targets::is_valid(&self.filter, t, me, host, cx.social))
    }

    /// `getTargetAimPoint`: the point of the target's box closest to the eye.
    fn aim(me: &Me, t: &Target) -> (f32, f32) {
        let [lo, hi] = t.bbox;
        let p = [me.eye[0].clamp(lo[0], hi[0]), me.eye[1].clamp(lo[1], hi[1]), me.eye[2].clamp(lo[2], hi[2])];
        rotation::aim(me.eye, p)
    }

    fn pick_angle(&self, host: &dyn ClientHost, cx: &mut Cx) -> f32 {
        let mut a = self.configured();
        let range = self.randomize_range.get() as f32;
        if self.randomize.get() && range > 0.0 {
            a = normalize(self.angle.get() as f32 + (cx.rng.unit() as f32 - 0.5) * range);
        }
        let down = |k: &str| host.mapping(k).ok().flatten().is_some_and(|m| m.down);
        strafe_adjusted(a, self.strafe_invert.get(), down("key.left"), down("key.right"))
    }

    fn reset(&mut self, cx: &mut Cx) {
        if let Some(home) = self.home.take() {
            cx.actions.push(Action::Rotate { yaw: home.0, pitch: home.1 });
        }
        if self.mode != Mode::Idle {
            cx.actions.push(Action::Target(None));
        }
        self.mode = Mode::Idle;
        self.ticks = 0;
        self.flick = 0.0;
        self.target = None;
        self.sending = false;
        cx.claims.rotation.release(INFO.name);
    }
}

impl Module for HitFlick {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Filter(&mut self.filter),
            ValueRef::Number(&mut self.angle),
            ValueRef::Number(&mut self.chance),
            ValueRef::Number(&mut self.flick_delay),
            ValueRef::Bool(&mut self.randomize),
            ValueRef::Number(&mut self.randomize_range),
            ValueRef::Bool(&mut self.strafe_invert),
            ValueRef::Bool(&mut self.select_hits),
            ValueRef::Bool(&mut self.blink),
            ValueRef::Bool(&mut self.limit_to_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            OFFSET_RANGE => self.randomize.get(),
            ALLOWED_ITEMS => self.limit_to_items.get(),
            _ => true,
        }
    }

    fn detailed_suffix(&self) -> Option<String> {
        let a = format!("{}deg", self.angle.get() as i64);
        Some(if self.mode == Mode::Idle { a } else { format!("§c{a}") })
    }

    /// `handleAttackInput` / `onClickMouse`: hold back an attack and start a flick instead.
    fn attack_target(&mut self, host: &dyn ClientHost, event: &mut ClientAttackTargetEvent<'_>, cx: &mut Cx) -> Flow {
        if self.sending {
            return Flow::Continue;
        }
        if self.mode != Mode::Idle {
            return Flow::Cancel;
        }
        let Some(me) = Me::read(host) else { return Flow::Continue };
        if !self.can_start(host, &me, cx.now) {
            return Flow::Continue;
        }
        let Some(t) = event.targets.iter().find_map(|&e| self.find(host, &me, cx, e)) else {
            return Flow::Continue;
        };
        if self.select_hits.get() && t.hurt_time > 1 {
            return Flow::Continue;
        }
        if self.chance.get() < cx.rng.unit() * 100.0 || !cx.claims.rotation.acquire(INFO.name) {
            return Flow::Continue;
        }
        self.flick = self.pick_angle(host, cx);
        self.target = Some(t.entity);
        self.home = Some(me.rotation);
        self.mode = Mode::FlickingAway;
        self.ticks = 0;
        self.last_flick = Some(cx.now);
        Flow::Cancel
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if self.mode == Mode::Idle {
            return;
        }
        let Some(me) = Me::read(host) else {
            self.home = None;
            return self.reset(cx);
        };
        let target = self.target.and_then(|e| self.find(host, &me, cx, e));
        let Some(t) = target.filter(|_| host.observed_screen_id().is_none()) else {
            return self.reset(cx);
        };
        if !cx.claims.rotation.is_owned_by(INFO.name) && !cx.claims.rotation.acquire(INFO.name) {
            return self.reset(cx);
        }
        let on_target = Self::aim(&me, &t);
        let flicked = (on_target.0 + self.flick, on_target.1);
        self.ticks += 1;
        match self.mode {
            Mode::FlickingAway => {
                if self.ticks >= 5 || error(me.rotation, flicked) <= 6.0 {
                    self.mode = Mode::Attacking;
                    self.ticks = 0;
                }
            }
            Mode::Attacking => {
                if self.ticks == 1 {
                    // `sendQueuedAttack`, at the flicked angle the server last saw.
                    self.sending = true;
                    cx.actions.push(Action::Target(Some(t.entity)));
                    cx.actions.push(Action::Click("key.attack"));
                    return;
                }
                self.sending = false;
                if self.ticks >= 2 {
                    return self.reset(cx);
                }
            }
            Mode::Idle => {}
        }
        if self.mode == Mode::FlickingAway {
            // `computeFlickAwayRotationSpeed`: the error to the target plus two degrees a tick.
            let speed = error(me.rotation, on_target) + 2.0;
            let (yaw, pitch) = step_toward(me.rotation, flicked, speed);
            cx.actions.push(Action::Rotate { yaw: rotation::continue_yaw(me.rotation.0, yaw), pitch });
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.reset(cx);
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 6);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles() {
        assert_eq!(normalize(-90.0), 270.0);
        assert_eq!(normalize(450.0), 90.0);
        assert_eq!(strafe_adjusted(90.0, true, false, true), 270.0);
        assert_eq!(strafe_adjusted(90.0, true, true, false), 90.0);
        assert_eq!(strafe_adjusted(270.0, true, true, false), 90.0);
        assert_eq!(strafe_adjusted(180.0, true, true, false), 180.0);
        assert_eq!(strafe_adjusted(90.0, false, false, true), 90.0);
    }

    #[test]
    fn steps_are_capped() {
        assert_eq!(step_toward((0.0, 0.0), (90.0, 10.0), 30.0), (30.0, 10.0));
        assert_eq!(step_toward((170.0, 0.0), (-170.0, 0.0), 30.0), (190.0, 0.0));
        assert_eq!(error((0.0, 0.0), (90.0, 10.0)), 90.0);
    }
}

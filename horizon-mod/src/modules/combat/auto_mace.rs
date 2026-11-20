//! AutoMace (`module/combat/AutoMace.java`). While falling far enough to smash, swaps to the
//! best mace on the hotbar for the hit; "Aim" turns toward the nearest target the fall can
//! reach, "Attack" swings by itself, and "Stun slam" opens a raised shield with an axe first.
//!
//! Horizon gaps: the fall is predicted with plain gravity and drag (the Java ran its movement
//! simulator, input included); a client reads no other entity's armour, so "Auto" mace selection
//! scores against no armour; another player's raised shield is seen only in single player; the
//! reach is the vanilla 3 blocks (the Java asked Reach). "Auto unequip Elytra" and "Re-equip
//! Elytra" are kept as settings but do nothing yet: they need the movement simulator to know
//! when a glide can still reach a target.

use mod_api::{ClientHost, CrosshairTarget, EntityRef, Flow, Host, InteractionKey, InteractionKeyMappingTriggeredEvent};

use crate::core::actions::Action;
use crate::core::inventory::{Inv, Stack, HOTBAR};
use crate::core::items;
use crate::core::local;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{self, Accel, Driver, Fixed};
use crate::core::targets::{self, Kind, Me, Target};
use crate::core::value::{BoolValue, FilterValue, ListValue, ModeValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoMace",
    category: Category::Combat,
    description: "",
    default_key: None,
    visible_by_default: true,
    // -16732037
    color: 0xFF00_B07B,
};

const ID_SILENT: &str = "Aim-Silent aim";
const ID_RANGE: &str = "Aim-Aim range";
const ID_EXTRA: &str = "Attack-Extra delay";
const ID_REEQUIP: &str = "Auto unequip Elytra-Re-equip Elytra";
const ID_TYPE: &str = "Mace selection-Mace type";
const ID_CHANCE: &str = "Stun slam-Chance";
const ID_ITEMS: &str = "Limit to items-am-alloweditems";
const PREDICTION_TICKS: u32 = 20;
const MAX_AIM_IMPACT_TICK: u32 = 6;
const REACH_MARGIN: f64 = 0.9;
const REACH: f64 = 3.0;

/// One tick of the predicted fall: the eye position and the fall so far.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub tick: u32,
    pub eye: [f64; 3],
    pub fall: f64,
    pub on_ground: bool,
}

/// Steps a falling player forward (gravity 0.08, drag 0.98 down and 0.91 across); `ground` says
/// whether the feet at a height have landed.
pub fn simulate(feet: [f64; 3], eye_height: f64, mut v: [f64; 3], mut fall: f64, ground: impl Fn([f64; 3]) -> bool) -> Vec<Sample> {
    let mut p = feet;
    let mut out = Vec::new();
    for tick in 1..=PREDICTION_TICKS {
        v = [v[0] * 0.91, (v[1] - 0.08) * 0.98, v[2] * 0.91];
        let next = [p[0] + v[0], p[1] + v[1], p[2] + v[2]];
        let on_ground = ground(next);
        if v[1] < 0.0 {
            fall += -v[1];
        }
        p = next;
        out.push(Sample { tick, eye: [p[0], p[1] + eye_height, p[2]], fall, on_ground });
        if on_ground {
            break;
        }
    }
    out
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    v.max(lo).min(hi)
}

/// The distance from `p` to a box moved by `off`.
pub fn box_distance(p: [f64; 3], lo: [f64; 3], hi: [f64; 3], off: [f64; 3]) -> f64 {
    let c = [clamp(p[0], lo[0] + off[0], hi[0] + off[0]), clamp(p[1], lo[1] + off[1], hi[1] + off[1]), clamp(p[2], lo[2] + off[2], hi[2] + off[2])];
    ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt()
}

/// `findImpact`: the first predicted tick the target is in reach mid-smash, the eye then, and
/// where to aim.
pub fn find_impact(samples: &[Sample], lo: [f64; 3], hi: [f64; 3], motion: [f64; 3], target_on_ground: bool, reach: f64) -> Option<(u32, [f64; 3], [f64; 3])> {
    for s in samples {
        let t = f64::from(s.tick);
        let (ox, oz) = (motion[0] * t.min(5.0), motion[2] * t.min(5.0));
        let oy = if target_on_ground { 0.0 } else { motion[1] * t.min(3.0) };
        let d = box_distance(s.eye, lo, hi, [ox, oy, oz]);
        if s.on_ground || d > reach * REACH_MARGIN || s.fall <= 1.5 {
            continue;
        }
        let (miny, maxy) = (lo[1] + oy, hi[1] + oy);
        return Some((s.tick, s.eye, [(lo[0] + hi[0]) * 0.5 + ox, miny + (maxy - miny) * 0.75, (lo[2] + hi[2]) * 0.5 + oz]));
    }
    None
}

/// `smashBonusDamage` and `estimateMaceDamage` (armour and toughness as given).
pub fn mace_damage(fall: f64, density: i32, breach: i32, armor: f64, toughness: f64) -> f64 {
    let bonus = if fall <= 3.0 {
        4.0 * fall
    } else if fall <= 8.0 {
        12.0 + 2.0 * (fall - 3.0)
    } else {
        22.0 + fall - 8.0
    };
    let damage = 6.0 + bonus + 0.5 * f64::from(density) * fall;
    let effective = clamp(armor - damage / (2.0 + toughness / 4.0), armor * 0.2, 20.0);
    let reduction = clamp(effective / 25.0 - 0.15 * f64::from(breach), 0.0, 1.0);
    damage * (1.0 - reduction)
}

fn is_mace(s: &Stack) -> bool {
    s.path() == "mace"
}

fn is_axe(s: &Stack) -> bool {
    s.path().ends_with("_axe")
}

/// How the mace is chosen.
#[derive(Clone, Copy)]
pub struct Choice {
    pub smash_only: bool,
    pub auto: bool,
    pub density: bool,
    pub smashing: bool,
    pub on_ground: bool,
    pub fall: f64,
}

impl Choice {
    fn configured(&self, s: &Stack) -> bool {
        is_mace(s)
            && if self.auto {
                s.enchant("density") > 0 || s.enchant("breach") > 0
            } else if self.density {
                s.enchant("density") > 0
            } else {
                s.enchant("breach") > 0
            }
    }

    /// `scoreMace`: below 0 when the stack is not to be used.
    pub fn score(&self, s: &Stack, filter: bool) -> f64 {
        if (self.smash_only && !self.smashing) || !is_mace(s) {
            return -1.0;
        }
        if !filter {
            return 0.0;
        }
        let (d, b) = (s.enchant("density"), s.enchant("breach"));
        if self.auto {
            if self.on_ground {
                return if b > 0 { 0.0 } else { -1.0 };
            }
            let mut score = -1.0f64;
            if d > 0 {
                score = mace_damage(self.fall, d, 0, 0.0, 0.0);
            }
            if b > 0 {
                score = score.max(mace_damage(self.fall, 0, b, 0.0, 0.0));
            }
            return score;
        }
        if (self.density && d > 0) || (!self.density && b > 0) { 0.0 } else { -1.0 }
    }

    /// `findBestMaceSlot`.
    pub fn best_slot(&self, bar: &[Option<Stack>], selected: usize, exclude_selected: bool) -> Option<u8> {
        let filter = bar.iter().flatten().any(|s| self.configured(s));
        let mut best: Option<(u8, f64)> = None;
        for (i, s) in bar.iter().enumerate() {
            if exclude_selected && i == selected {
                continue;
            }
            let Some(s) = s else { continue };
            let score = self.score(s, filter);
            if score < 0.0 {
                continue;
            }
            if !self.auto {
                return Some(i as u8);
            }
            if best.is_none_or(|(_, b)| score > b) {
                best = Some((i as u8, score));
            }
        }
        best.map(|b| b.0)
    }

    fn held_ready(&self, bar: &[Option<Stack>], selected: usize) -> bool {
        let filter = bar.iter().flatten().any(|s| self.configured(s));
        bar.get(selected).cloned().flatten().is_some_and(|s| self.score(&s, filter) >= 0.0)
    }
}

pub struct AutoMace {
    target_filter: FilterValue,
    aim: BoolValue,
    silent_aim: BoolValue,
    aim_range: NumberValue,
    attack: BoolValue,
    extra_delay: RangeValue,
    auto_unequip_elytra: BoolValue,
    re_equip_elytra: BoolValue,
    smash_only: BoolValue,
    mace_selection: ModeValue,
    mace_type: ModeValue,
    stun_slam: BoolValue,
    stun_slam_chance: NumberValue,
    limit_to_items: BoolValue,
    allowed_items: ListValue,
    /// A swap is on: the slot to go back to and ticks since.
    original: Option<u8>,
    swap_ticks: u32,
    attack_pending: bool,
    /// Stun slam: the mace follows the axe hit on this target.
    follow_up: Option<(u8, EntityRef)>,
    follow_tick: u64,
    own_clicks: u32,
    last_input: u64,
    ctrl: Option<Fixed>,
    driver: Driver,
    aiming: bool,
}

impl Default for AutoMace {
    fn default() -> Self {
        Self {
            target_filter: FilterValue::new("Target Settings AutoMace"),
            aim: BoolValue::new("Aim", "Aim", false),
            silent_aim: BoolValue::new(ID_SILENT, "Silent aim", false),
            aim_range: NumberValue::new(ID_RANGE, "Aim range", 6.0, 2.0, 10.0, 0.1),
            attack: BoolValue::new("Attack", "Attack", false),
            extra_delay: RangeValue::new(ID_EXTRA, "Extra delay", (0.0, 0.0), -20.0, 20.0, 0.1),
            auto_unequip_elytra: BoolValue::new("Auto unequip Elytra", "Auto unequip Elytra", false),
            re_equip_elytra: BoolValue::new(ID_REEQUIP, "Re-equip Elytra", false),
            smash_only: BoolValue::new("Smash only", "Smash only", true),
            mace_selection: ModeValue::new("Mace selection", "Mace selection", &["Manual", "Auto"], 0),
            mace_type: ModeValue::new(ID_TYPE, "Mace type", &["Density", "Breach"], 0),
            stun_slam: BoolValue::new("Stun slam", "Stun slam", false),
            stun_slam_chance: NumberValue::new(ID_CHANCE, "Chance", 100.0, 0.0, 100.0, 1.0),
            limit_to_items: BoolValue::new("Limit to items", "Limit to items", false),
            allowed_items: ListValue::new(ID_ITEMS, "Allowed Items", &["swords"]),
            original: None,
            swap_ticks: 0,
            attack_pending: false,
            follow_up: None,
            follow_tick: 0,
            own_clicks: 0,
            last_input: 0,
            ctrl: None,
            driver: Driver::default(),
            aiming: false,
        }
    }
}

fn hotbar(inv: &Inv) -> Vec<Option<Stack>> {
    (0..9).map(|i| inv.get(HOTBAR + i).cloned()).collect()
}

fn crosshair_entity(host: &dyn ClientHost) -> Option<EntityRef> {
    match host.crosshair_target()? {
        CrosshairTarget::Entity { entity, .. } => Some(entity),
        _ => None,
    }
}

impl AutoMace {
    fn choice(&self, me: &Me) -> Choice {
        let (_, fall) = local::my_fall();
        Choice {
            smash_only: self.smash_only.get(),
            auto: self.mace_selection.is("Auto"),
            density: self.mace_type.is("Density"),
            smashing: local::will_smash(),
            on_ground: me.on_ground,
            fall,
        }
    }

    fn can_operate(&self, host: &dyn ClientHost, me: &Me) -> bool {
        host.observed_screen_id().is_none() && (!self.limit_to_items.get() || items::held_matches(&self.allowed_items, host, me, false))
    }

    fn valid(&self, host: &dyn ClientHost, me: &Me, t: &Target, cx: &Cx) -> bool {
        t.entity != me.entity && t.health > 0.0 && targets::is_valid(&self.target_filter, t, me, host, cx.social) && t.pos[1] <= me.pos[1] + 1.0
    }

    fn crosshair_target(&self, host: &dyn ClientHost, me: &Me, cx: &Cx) -> Option<Target> {
        let e = crosshair_entity(host)?;
        targets::scan(host, me, 8.0).into_iter().find(|t| t.entity == e && targets::is_valid(&self.target_filter, t, me, host, cx.social))
    }

    fn shield_up(&self, host: &dyn ClientHost, t: &Target, cx: &mut Cx) -> bool {
        let chance = self.stun_slam_chance.get();
        if !self.stun_slam.get() || chance <= 0.0 || (chance < 100.0 && chance <= cx.rng.unit() * 100.0) || t.kind != Kind::Player {
            return false;
        }
        let h: &dyn Host = host;
        host.living(t.entity).and_then(|l| l.is_blocking(h)).unwrap_or(false)
    }

    fn click(&mut self, cx: &mut Cx) {
        cx.actions.push(Action::Click("key.attack"));
        self.own_clicks += 1;
    }

    /// `handleAttack`: an attack is about to land on `t`. Returns whether to cancel it, in which
    /// case the module clicks again itself once the slot is changed.
    fn handle_attack(&mut self, host: &dyn ClientHost, me: &Me, inv: &Inv, t: &Target, cx: &mut Cx) -> bool {
        let h: &dyn Host = host;
        if self.original.is_some() || !self.can_operate(host, me) || me.living.used_item_hand(h).is_some() {
            return false;
        }
        let bar = hotbar(inv);
        let sel = inv.selected;
        let choice = self.choice(me);
        if self.shield_up(host, t, cx) {
            let Some(mace) = choice.best_slot(&bar, sel, false) else { return false };
            if bar[sel].as_ref().is_some_and(is_axe) {
                // This hit is the axe's; the mace follows next tick.
                (self.original, self.swap_ticks, self.follow_up, self.follow_tick) = (Some(sel as u8), 0, Some((mace, t.entity)), local::now_tick());
                return false;
            }
            if let Some(axe) = bar.iter().enumerate().position(|(i, s)| i != sel && s.as_ref().is_some_and(is_axe)) {
                cx.actions.push(Action::SelectSlot(axe as u8));
                (self.original, self.swap_ticks, self.attack_pending) = (Some(sel as u8), 0, true);
                (self.follow_up, self.follow_tick) = (Some((mace, t.entity)), local::now_tick() + 1);
                return true;
            }
        }
        let Some(mace) = choice.best_slot(&bar, sel, true) else { return false };
        cx.actions.push(Action::SelectSlot(mace));
        (self.original, self.swap_ticks, self.attack_pending) = (Some(sel as u8), 0, true);
        true
    }

    fn release_aim(&mut self, cx: &mut Cx) {
        if self.aiming {
            cx.claims.rotation.release(INFO.name);
        }
        (self.aiming, self.ctrl) = (false, None);
    }

    fn update_aim(&mut self, host: &dyn ClientHost, me: &Me, inv: &Inv, cx: &mut Cx) {
        let h: &dyn Host = host;
        let gliding = me.living.is_gliding(h).unwrap_or(false);
        let flying = host.local_player().and_then(|p| p.abilities(h)).is_some_and(|a| a.flying);
        let has_mace = hotbar(inv).iter().flatten().any(is_mace);
        let in_water = me.entity.is_in_water(h).unwrap_or(false);
        if !self.aim.get() || !self.can_operate(host, me) || me.on_ground || gliding || flying || in_water || !has_mace {
            return self.release_aim(cx);
        }
        let range = self.aim_range.get();
        let Some(t) = targets::scan(host, me, range + 4.0)
            .into_iter()
            .filter(|t| self.valid(host, me, t, cx) && (t.pos[0] - me.pos[0]).hypot(t.pos[2] - me.pos[2]) <= range)
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
        else {
            return self.release_aim(cx);
        };
        let [lo, hi] = t.bbox;
        let direct = local::will_smash() && box_distance(me.eye, lo, hi, [0.0; 3]) <= REACH;
        let level = me.level;
        let eye_h = me.eye[1] - me.pos[1];
        let (_, fall) = local::my_fall();
        let samples = simulate(me.pos, eye_h, me.velocity, fall, |p| {
            level.has_collisions(h, [p[0] - 0.3, p[1] - 0.01, p[2] - 0.3, p[0] + 0.3, p[1] + 0.1, p[2] + 0.3]).unwrap_or(false)
        });
        let motion = t.entity.velocity(h).unwrap_or([0.0; 3]);
        let impact = find_impact(&samples, lo, hi, motion, t.on_ground, REACH);
        // Aimed from where the eye will be at the hit, so the view is on the target then.
        let (source, point) = match impact {
            Some((tick, eye, p)) if tick <= MAX_AIM_IMPACT_TICK => (eye, p),
            _ if direct => (me.eye, [(lo[0] + hi[0]) * 0.5, lo[1] + (hi[1] - lo[1]) * 0.75, (lo[2] + hi[2]) * 0.5]),
            _ => return self.release_aim(cx),
        };
        if cx.claims.rotation.is_blocked_for(INFO.name) || !cx.claims.rotation.acquire(INFO.name) {
            return self.release_aim(cx);
        }
        self.aiming = true;
        let (yaw, pitch) = rotation::aim(source, point);
        let target = (rotation::continue_yaw(me.rotation.0, yaw), pitch);
        let c = self.ctrl.get_or_insert_with(|| {
            let mut c = Fixed::new(target.0, target.1);
            c.speed = 10.0;
            c.tolerance = 0.5;
            c.accel = Accel::Linear;
            c.clamp_step_to_remaining = true;
            c
        });
        c.target = target;
        c.complete = false;
    }

    fn auto_attack(&mut self, host: &dyn ClientHost, me: &Me, inv: &Inv, cx: &mut Cx) {
        let h: &dyn Host = host;
        let falling = !me.on_ground && local::my_fall().0 < 0.0;
        if !self.attack.get() || self.original.is_some() || !falling || cx.now.saturating_sub(self.last_input) < 50 || !self.can_operate(host, me) {
            return;
        }
        if me.living.used_item_hand(h).is_some() {
            return;
        }
        let Some(t) = self.crosshair_target(host, me, cx) else { return };
        let bar = hotbar(inv);
        let choice = self.choice(me);
        let other = choice.best_slot(&bar, inv.selected, true).is_some();
        let held = choice.held_ready(&bar, inv.selected);
        let extra = crate::core::inventory::delay_ms(&self.extra_delay, cx.rng) as f32;
        let ready = (local::will_smash() && (other || held)) || local::attack_scale(-extra) >= 1.0;
        if !ready || (!held && !other) {
            return;
        }
        if !self.handle_attack(host, me, inv, &t, cx) {
            self.click(cx);
        }
    }
}

impl Module for AutoMace {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Filter(&mut self.target_filter),
            ValueRef::Bool(&mut self.aim),
            ValueRef::Bool(&mut self.silent_aim),
            ValueRef::Number(&mut self.aim_range),
            ValueRef::Bool(&mut self.attack),
            ValueRef::Range(&mut self.extra_delay),
            ValueRef::Bool(&mut self.auto_unequip_elytra),
            ValueRef::Bool(&mut self.re_equip_elytra),
            ValueRef::Bool(&mut self.smash_only),
            ValueRef::Mode(&mut self.mace_selection),
            ValueRef::Mode(&mut self.mace_type),
            ValueRef::Bool(&mut self.stun_slam),
            ValueRef::Number(&mut self.stun_slam_chance),
            ValueRef::Bool(&mut self.limit_to_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            ID_SILENT | ID_RANGE => self.aim.get(),
            ID_EXTRA => self.attack.get(),
            ID_REEQUIP => self.auto_unequip_elytra.get(),
            ID_TYPE => self.mace_selection.is("Manual"),
            ID_CHANCE => self.stun_slam.get(),
            ID_ITEMS => self.limit_to_items.get(),
            _ => true,
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(if self.mace_selection.is("Auto") { "Auto".into() } else { self.mace_type.get().to_owned() })
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 5);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.release_aim(cx);
        if let Some(o) = self.original.take() {
            cx.actions.push(Action::SelectSlot(o));
        }
        (self.attack_pending, self.follow_up, self.own_clicks) = (false, None, 0);
    }

    fn interaction(&mut self, host: &dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent, cx: &mut Cx) -> Flow {
        if event.key != InteractionKey::Attack {
            return Flow::Continue;
        }
        if self.own_clicks > 0 {
            self.own_clicks -= 1;
            return Flow::Continue;
        }
        self.last_input = cx.now;
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return Flow::Continue };
        let Some(t) = self.crosshair_target(host, &me, cx) else { return Flow::Continue };
        if self.handle_attack(host, &me, &inv, &t, cx) { Flow::Cancel } else { Flow::Continue }
    }

    fn debug(&self) -> String {
        format!("swap {:?} pending {} follow {:?} aiming {} fall {:?}", self.original, self.attack_pending, self.follow_up.map(|f| f.0), self.aiming, local::my_fall())
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return self.release_aim(cx) };
        self.update_aim(host, &me, &inv, cx);
        if self.attack_pending {
            self.click(cx);
            self.attack_pending = false;
            return;
        }
        if let Some((mace, target)) = self.follow_up {
            if local::now_tick() <= self.follow_tick {
                return;
            }
            self.follow_up = None;
            if crosshair_entity(host) == Some(target) && inv.get(HOTBAR + mace as usize).is_some_and(is_mace) {
                cx.actions.push(Action::SelectSlot(mace));
                self.click(cx);
                self.swap_ticks = 0;
                return;
            }
        }
        if self.original.is_some() {
            self.swap_ticks += 1;
            if self.swap_ticks > 1 {
                if let Some(o) = self.original.take() {
                    cx.actions.push(Action::SelectSlot(o));
                }
                self.swap_ticks = 0;
            }
            return;
        }
        self.own_clicks = 0;
        self.auto_attack(host, &me, &inv, cx);
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !self.aiming || !cx.claims.rotation.is_owned_by(INFO.name) {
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

    fn s(id: &str, enchants: &[(&str, i32)]) -> Option<Stack> {
        Some(Stack { id: id.into(), count: 1, enchants: enchants.iter().map(|(k, v)| (k.to_string(), *v)).collect(), ..Default::default() })
    }

    #[test]
    fn damage() {
        assert_eq!(mace_damage(0.0, 0, 0, 0.0, 0.0), 6.0);
        assert_eq!(mace_damage(5.0, 0, 0, 0.0, 0.0), 6.0 + 16.0);
        assert!(mace_damage(10.0, 0, 4, 20.0, 0.0) > mace_damage(10.0, 0, 0, 20.0, 0.0));
    }

    #[test]
    fn choose() {
        let bar = vec![s("minecraft:diamond_sword", &[]), s("minecraft:mace", &[]), s("minecraft:mace", &[("breach", 4)]), s("minecraft:mace", &[("density", 5)])];
        let mut c = Choice { smash_only: true, auto: false, density: true, smashing: false, on_ground: true, fall: 0.0 };
        assert_eq!(c.best_slot(&bar, 0, true), None);
        c.smashing = true;
        assert_eq!(c.best_slot(&bar, 0, true), Some(3));
        c.density = false;
        assert_eq!(c.best_slot(&bar, 0, true), Some(2));
        // Auto on a long fall: Density hits harder against no armour.
        c = Choice { smash_only: true, auto: true, density: true, smashing: true, on_ground: false, fall: 20.0 };
        assert_eq!(c.best_slot(&bar, 0, true), Some(3));
    }

    #[test]
    fn impact() {
        // Falling from 6 blocks over a target standing 1 block to the side.
        let samples = simulate([0.0, 70.0, 0.0], 1.62, [0.0, -0.5, 0.0], 3.0, |p| p[1] <= 64.0);
        assert!(samples.last().is_some_and(|s| s.on_ground));
        let hit = find_impact(&samples, [0.7, 64.0, -0.3], [1.3, 65.8, 0.3], [0.0; 3], true, REACH);
        assert!(hit.is_some_and(|(t, _, p)| t >= 1 && (p[0] - 1.0).abs() < 1e-9), "{hit:?}");
    }
}

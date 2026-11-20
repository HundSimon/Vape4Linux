//! CrystalAura (`module/combat/CrystalAura.java` and its `crystalaura` sub-modules). "Auto"
//! picks a target, finds the obsidian or bedrock spot (or crystal already standing) whose blast
//! hits it hardest while staying within the self-damage limit, places an end crystal there and
//! breaks it. "Manual" works while right-click is held on obsidian with a crystal: it places and
//! breaks crystals on that block over and over.
//!
//! Horizon gaps: the target's movement is not simulated (the Java ran three ticks of its
//! movement simulator); the "Predict" optimization cannot remove the crystal entity on the
//! client, so it acts as "None"; "Auto obsidian", "Place obsidian", "Center screen", "Show
//! target" and "Show target block" are kept as settings but do nothing yet. A client reads no
//! armour or protection of other entities, so target damage is the raw blast.

use mod_api::{ClientHost, ClipBlock, ClipFluid, CrosshairTarget, EntityRef, Host, LevelRef};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, BOOTS, HELMET, HOTBAR};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{self, Accel, Driver, Fixed};
use crate::core::targets::{self, Me, Target};
use crate::core::value::{BoolValue, ColorValue, FilterValue, ModeValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "CrystalAura",
    category: Category::Combat,
    description: "Automatically places crystals on obsidian and breaks them for you.",
    default_key: None,
    visible_by_default: true,
    // -4263937
    color: 0xFFBE_EFFF,
};

const CRYSTAL_ITEM: &str = "minecraft:end_crystal";
const CRYSTAL_ENTITY: &str = "minecraft:end_crystal";
/// An end crystal's blast power; the damage reach is twice it.
const POWER: f64 = 6.0;
const DAMAGE_SCALE: f64 = 7.0;
const OPTIMIZATION: &[&str] = &["None", "Rapid fire", "Predict"];

const A_RANGE: &str = "Mode-Auto-Range";
const A_RAPID: &str = "Mode-Auto-Rapid min efficiency";
const A_TARGET_COLOR: &str = "Mode-Auto-Target color";
const A_ATTACK_COLOR: &str = "Mode-Auto-Attack color";

type Pos = [i32; 3];

/// `calculateRawExplosionDamage`.
pub fn raw_damage(normalized_distance: f64, exposure: f64) -> f64 {
    let impact = (1.0 - normalized_distance) * exposure;
    (impact * impact + impact) / 2.0 * DAMAGE_SCALE * POWER * 2.0 + 1.0
}

/// The largest blast damage, at no distance with nothing in the way.
pub fn max_damage() -> f64 {
    DAMAGE_SCALE * POWER * 2.0 + 1.0
}

/// `reduceDamageByArmor`, then resistance (per level, a fifth less) and protection (`epf`,
/// at most 20).
pub fn reduce(damage: f64, armor: f64, toughness: f64, resistance: Option<i32>, epf: f64) -> f64 {
    let scale = 2.0 + toughness / 4.0;
    let effective = (armor - damage / scale).clamp(armor * 0.2, 20.0);
    let mut d = damage * (1.0 - effective / 25.0);
    if let Some(amp) = resistance {
        let left = 25 - (amp + 1) * 5;
        d = (d * f64::from(left) / 25.0).max(0.0);
    }
    if d <= 0.0 {
        return 0.0;
    }
    if epf > 0.0 {
        d *= 1.0 - epf.clamp(0.0, 20.0) / 25.0;
    }
    d.max(0.0)
}

/// `calculateBlockDensity`: the share of points on the box that see the blast.
fn exposure(h: &dyn Host, level: LevelRef, at: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> f64 {
    let step = |a: f64, b: f64| 1.0 / ((b - a) * 2.0 + 1.0);
    let (xs, ys, zs) = (step(lo[0], hi[0]), step(lo[1], hi[1]), step(lo[2], hi[2]));
    let xo = (1.0 - (1.0 / xs).floor() * xs) / 2.0;
    let zo = (1.0 - (1.0 / zs).floor() * zs) / 2.0;
    let (mut seen, mut all) = (0u32, 0u32);
    let mut x = 0.0;
    while x <= 1.0 {
        let mut y = 0.0;
        while y <= 1.0 {
            let mut z = 0.0;
            while z <= 1.0 {
                let p = [lo[0] + (hi[0] - lo[0]) * x + xo, lo[1] + (hi[1] - lo[1]) * y, lo[2] + (hi[2] - lo[2]) * z + zo];
                let hit = level.clip(h, p, at, ClipBlock::Collider, ClipFluid::None);
                seen += u32::from(hit.is_none_or(|c| c.miss));
                all += 1;
                z += zs;
            }
            y += ys;
        }
        x += xs;
    }
    if all == 0 { 0.0 } else { f64::from(seen) / f64::from(all) }
}

/// The blast at `at` on an entity at `pos` with box `lo`-`hi`: none out of reach.
fn blast(h: &dyn Host, level: LevelRef, at: [f64; 3], pos: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> Option<f64> {
    let d = ((pos[0] - at[0]).powi(2) + (pos[1] - at[1]).powi(2) + (pos[2] - at[2]).powi(2)).sqrt() / (POWER * 2.0);
    (d <= 1.0).then(|| raw_damage(d, exposure(h, level, at, lo, hi)))
}

fn is_base(level: LevelRef, h: &dyn Host, p: Pos) -> bool {
    level.block(h, p).is_some_and(|b| {
        let id = b.id(h);
        id == "minecraft:obsidian" || id == "minecraft:bedrock"
    })
}

fn is_air(level: LevelRef, h: &dyn Host, p: Pos) -> bool {
    level.block(h, p).is_none_or(|b| b.id(h).ends_with("air"))
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn top(p: Pos) -> [f64; 3] {
    [f64::from(p[0]) + 0.5, f64::from(p[1]) + 1.0, f64::from(p[2]) + 0.5]
}

/// End crystals in a box, with their positions.
fn crystals_in(h: &dyn Host, level: LevelRef, lo: [f64; 3], hi: [f64; 3]) -> Vec<(EntityRef, [f64; 3])> {
    level
        .entities_in(h, lo, hi)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.kind(h).is_some_and(|k| k.id(h) == CRYSTAL_ENTITY))
        .filter_map(|e| Some((e, e.position(h)?)))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Place(Pos),
    Attack(EntityRef),
}

pub struct CrystalAura {
    mode: ModeValue,
    // Auto
    a_filter: FilterValue,
    a_target_mode: ModeValue,
    a_range: NumberValue,
    a_max_angle: NumberValue,
    a_aim_speed: NumberValue,
    a_min_efficiency: NumberValue,
    a_delay: RangeValue,
    a_max_self: NumberValue,
    a_auto_obsidian: BoolValue,
    a_anti_suicide: BoolValue,
    a_optimization: ModeValue,
    a_rapid_min: NumberValue,
    a_predict_velocity: BoolValue,
    a_center_screen: BoolValue,
    a_show_target: BoolValue,
    a_target_color: ColorValue,
    a_attack_color: ColorValue,
    // Manual
    m_aim_speed: NumberValue,
    m_anti_suicide: BoolValue,
    m_max_self: NumberValue,
    m_delay: RangeValue,
    m_optimization: ModeValue,
    m_place_obsidian: BoolValue,
    m_show_target_block: BoolValue,
    act: Option<(Act, f64)>,
    act_at: u64,
    clicked_at: u64,
    wait: u64,
    target: Option<EntityRef>,
    base: Option<Pos>,
    prev_slot: Option<u8>,
    ctrl: Option<Fixed>,
    driver: Driver,
    aiming: bool,
    status: &'static str,
}

impl Default for CrystalAura {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["Auto", "Manual"], 0),
            a_filter: FilterValue::new("Mode-Auto-Target Settings Auto"),
            a_target_mode: ModeValue::new("Mode-Auto-Target Mode", "Target Mode", &["Distance", "Yaw", "Armor", "Health"], 0),
            a_range: NumberValue::new(A_RANGE, "Range", 4.5, 0.0, 6.0, 0.1),
            a_max_angle: NumberValue::new("Mode-Auto-Max angle", "Max angle", 120.0, 1.0, 360.0, 5.0),
            a_aim_speed: NumberValue::new("Mode-Auto-Aim speed", "Aim speed", 4.5, 1.0, 10.0, 0.1),
            a_min_efficiency: NumberValue::new("Mode-Auto-Min efficiency", "Min efficiency", 50.0, 0.0, 100.0, 1.0),
            a_delay: RangeValue::new("Mode-Auto-Delay", "Delay", (50.0, 150.0), 50.0, 500.0, 1.0),
            a_max_self: NumberValue::new("Mode-Auto-Max self damage", "Max self damage", 19.0, 0.0, 20.0, 1.0),
            a_auto_obsidian: BoolValue::new("Mode-Auto-Auto obsidian", "Auto obsidian", false),
            a_anti_suicide: BoolValue::new("Mode-Auto-Anti suicide", "Anti suicide", true),
            a_optimization: ModeValue::new("Mode-Auto-Optimization", "Optimization", OPTIMIZATION, 0),
            a_rapid_min: NumberValue::new(A_RAPID, "Rapid min efficiency", 50.0, 0.0, 100.0, 1.0),
            a_predict_velocity: BoolValue::new("Mode-Auto-Predict attack velocity", "Predict attack velocity", true),
            a_center_screen: BoolValue::new("Mode-Auto-Center screen", "Center screen", true),
            a_show_target: BoolValue::new("Mode-Auto-Show target", "Show target", false),
            a_target_color: ColorValue::new(A_TARGET_COLOR, "Target color", 0.833_333_3, 0.843_137_3, 1.0, 0.196_078_4),
            a_attack_color: ColorValue::new(A_ATTACK_COLOR, "Attack color", 0.777_124_2, 1.0, 1.0, 1.0),
            m_aim_speed: NumberValue::new("Mode-Manual-Aim speed", "Aim speed", 4.5, 1.0, 10.0, 0.1),
            m_anti_suicide: BoolValue::new("Mode-Manual-Anti suicide", "Anti suicide", true),
            m_max_self: NumberValue::new("Mode-Manual-Max self damage", "Max self damage", 19.0, 0.0, 20.0, 1.0),
            m_delay: RangeValue::new("Mode-Manual-Delay", "Delay", (0.0, 100.0), 0.0, 500.0, 1.0),
            m_optimization: ModeValue::new("Mode-Manual-Optimization", "Optimization", OPTIMIZATION, 0),
            m_place_obsidian: BoolValue::new("Mode-Manual-Place obsidian", "Place obsidian", false),
            m_show_target_block: BoolValue::new("Mode-Manual-Show target block", "Show target block", true),
            act: None,
            act_at: 0,
            clicked_at: 0,
            wait: 0,
            target: None,
            base: None,
            prev_slot: None,
            ctrl: None,
            driver: Driver::default(),
            aiming: false,
            status: "",
        }
    }
}

impl CrystalAura {
    fn auto(&self) -> bool {
        self.mode.is("Auto")
    }

    fn crystal_slot(inv: &Inv) -> Option<u8> {
        (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| s.id == CRYSTAL_ITEM)).map(|i| i as u8)
    }

    /// The blast on the local player after armour, resistance and protection.
    fn self_damage(h: &dyn Host, me: &Me, inv: &Inv, at: [f64; 3]) -> Option<f64> {
        let [lo, hi] = me.entity.bounding_box(h)?;
        let raw = blast(h, me.level, at, me.pos, lo, hi)?;
        let armor = me.living.attribute_value(h, "minecraft:armor").unwrap_or(0.0);
        let tough = me.living.attribute_value(h, "minecraft:armor_toughness").unwrap_or(0.0);
        let effects = me.living.effects(h).unwrap_or_default();
        let resistance = effects.iter().find(|e| e.id.id(h).ends_with(":resistance")).map(|e| e.amplifier);
        let epf: i32 = (HELMET..=BOOTS).filter_map(|i| inv.get(i)).map(|s| s.enchant("protection") + 2 * s.enchant("blast_protection")).sum();
        Some(reduce(raw, armor, tough, resistance, f64::from(epf)))
    }

    /// `isSelfDamageSafe`.
    fn safe(&self, h: &dyn Host, me: &Me, inv: &Inv, at: [f64; 3]) -> bool {
        let (anti, max) = if self.auto() { (self.a_anti_suicide.get(), self.a_max_self.get()) } else { (self.m_anti_suicide.get(), self.m_max_self.get()) };
        let Some(d) = Self::self_damage(h, me, inv, at).filter(|d| *d > 0.0) else { return true };
        let hp = f64::from(me.living.health(h).unwrap_or(20.0) + me.living.absorption(h).unwrap_or(0.0));
        !(anti && hp <= d) && d <= max
    }

    /// `computeDamageEfficiency`: the blast on the target as a share of the largest blast.
    fn efficiency(h: &dyn Host, level: LevelRef, t: &Target, at: [f64; 3]) -> f64 {
        let [lo, hi] = t.bbox;
        blast(h, level, at, t.pos, lo, hi).map_or(-1.0, |d| d / max_damage())
    }

    fn pick_target(&self, host: &dyn ClientHost, me: &Me, cx: &Cx) -> Option<Target> {
        let range = self.a_range.get();
        let half = self.a_max_angle.get() / 2.0;
        let mut all: Vec<Target> = targets::scan(host, me, range + 2.0)
            .into_iter()
            .filter(|t| t.distance <= range && t.health > 0.0 && targets::is_valid(&self.a_filter, t, me, host, cx.social))
            .filter(|t| f64::from(inventory::yaw_angle(me.pos, me.rotation.0, t.pos)) <= half)
            .collect();
        let yaw = |t: &Target| inventory::yaw_angle(me.pos, me.rotation.0, t.pos);
        match self.a_target_mode.get() {
            "Yaw" => all.sort_by(|a, b| yaw(a).total_cmp(&yaw(b))),
            "Health" => all.sort_by(|a, b| a.health.total_cmp(&b.health)),
            _ => all.sort_by(|a, b| a.distance.total_cmp(&b.distance)),
        }
        all.into_iter().next()
    }

    /// `findAction`: a standing crystal worth breaking, else the best spot to place one.
    fn find_action(&mut self, h: &dyn Host, me: &Me, inv: &Inv, t: &Target) -> Option<(Act, f64)> {
        let min_eff = self.a_min_efficiency.get() / 100.0;
        let (px, py, pz) = (me.pos[0].floor() as i32, me.pos[1].floor() as i32, me.pos[2].floor() as i32);
        let r = 4;
        let lo = [me.pos[0] - 5.0, me.pos[1] - 3.0, me.pos[2] - 5.0];
        let hi = [me.pos[0] + 5.0, me.pos[1] + 4.0, me.pos[2] + 5.0];
        for (e, at) in crystals_in(h, me.level, lo, hi) {
            if dist(me.eye, at) > 4.0 || !self.safe(h, me, inv, at) {
                continue;
            }
            let eff = Self::efficiency(h, me.level, t, at);
            if eff >= min_eff {
                return Some((Act::Attack(e), eff));
            }
        }
        let mut best: Option<(Pos, f64)> = None;
        let mut blocked = false;
        // The Java searched the player's level and the one above; the floor under the feet is
        // searched too, where a player usually stands on the obsidian.
        for y in [py, py + 1, py - 1] {
            for x in px - r..=px + r {
                for z in pz - r..=pz + r {
                    let base = [x, y, z];
                    if [x, z] == [px, pz] || !is_base(me.level, h, base) {
                        continue;
                    }
                    if !is_air(me.level, h, [x, y + 1, z]) || !is_air(me.level, h, [x, y + 2, z]) {
                        blocked = true;
                        continue;
                    }
                    let tp = top(base);
                    if dist(me.eye, tp) > 4.0 {
                        continue;
                    }
                    let (bx, by, bz) = (f64::from(x), f64::from(y), f64::from(z));
                    let occupied = me.level.entities_in(h, [bx, by + 1.0, bz], [bx + 1.0, by + 3.0, bz + 1.0]).unwrap_or_default();
                    if !occupied.is_empty() {
                        continue;
                    }
                    if !self.safe(h, me, inv, tp) {
                        continue;
                    }
                    let eff = Self::efficiency(h, me.level, t, tp);
                    if eff >= min_eff && best.is_none_or(|(_, b)| eff > b) {
                        best = Some((base, eff));
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
        if best.is_none() {
            self.status = if blocked { "blocked" } else { "no candidate" };
        }
        best.map(|(b, e)| (Act::Place(b), e))
    }

    fn release(&mut self, cx: &mut Cx) {
        if self.aiming {
            cx.claims.rotation.release(INFO.name);
        }
        (self.aiming, self.ctrl, self.act) = (false, None, None);
        if let Some(s) = self.prev_slot.take() {
            cx.actions.push(Action::SelectSlot(s));
        }
    }

    fn aim(&mut self, me: &Me, point: [f64; 3]) {
        let (yaw, pitch) = rotation::aim(me.eye, point);
        let target = (rotation::continue_yaw(me.rotation.0, yaw), pitch);
        let speed = if self.auto() { self.a_aim_speed.get() } else { self.m_aim_speed.get() } as f32;
        let c = self.ctrl.get_or_insert_with(|| {
            let mut c = Fixed::new(target.0, target.1);
            c.tolerance = 0.5;
            c.accel = Accel::Linear;
            c.clamp_step_to_remaining = true;
            c
        });
        c.speed = speed;
        if c.target != target {
            (c.target, c.complete) = (target, false);
        }
    }

    fn act_point(h: &dyn Host, me: &Me, act: Act) -> Option<[f64; 3]> {
        match act {
            Act::Place(b) => Some(top(b)),
            Act::Attack(e) => {
                let [lo, hi] = e.bounding_box(h)?;
                // The nearest point of the crystal to the eye.
                Some([me.eye[0].clamp(lo[0] + 0.01, hi[0] - 0.01), me.eye[1].clamp(lo[1], hi[1]), me.eye[2].clamp(lo[2] + 0.01, hi[2] - 0.01)])
            }
        }
    }

    fn crosshair(host: &dyn ClientHost) -> Option<CrosshairTarget> {
        host.crosshair_target()
    }

    /// Clicks for the action when the crosshair allows; true once it was clicked.
    fn try_act(&mut self, host: &dyn ClientHost, act: Act, eff: f64, cx: &mut Cx) -> bool {
        let h: &dyn Host = host;
        match (act, Self::crosshair(host)) {
            (Act::Place(b), Some(CrosshairTarget::Block { pos, hit, .. })) if [pos.x, pos.y, pos.z] == b && hit.face == [0, 1, 0] => {
                cx.actions.push(Action::Click("key.use"));
                true
            }
            (_, Some(CrosshairTarget::Entity { entity, .. })) if entity.kind(h).is_some_and(|k| k.id(h) == CRYSTAL_ENTITY) => {
                let opt = if self.auto() { &self.a_optimization } else { &self.m_optimization };
                let rapid = opt.is("Rapid fire") && (!self.auto() || eff >= self.a_rapid_min.get() / 100.0);
                cx.actions.push(Action::Click("key.attack"));
                if rapid {
                    cx.actions.push(Action::Click("key.use"));
                }
                true
            }
            _ => false,
        }
    }

    fn tick_auto(&mut self, host: &dyn ClientHost, me: &Me, inv: &Inv, cx: &mut Cx) {
        let h: &dyn Host = host;
        let Some(slot) = Self::crystal_slot(inv) else {
            self.status = "no crystal";
            return self.release(cx);
        };
        let Some(t) = self.pick_target(host, me, cx) else {
            self.status = "no target";
            self.target = None;
            return self.release(cx);
        };
        self.target = Some(t.entity);
        // Drop an action that went stale: placed and the crystal is up, gone, or too long ago.
        if let Some((act, _)) = self.act {
            let expired = cx.now.saturating_sub(self.act_at) > 1000;
            match act {
                Act::Place(b) => {
                    let (bx, by, bz) = (f64::from(b[0]), f64::from(b[1]), f64::from(b[2]));
                    let up = crystals_in(h, me.level, [bx, by + 1.0, bz], [bx + 1.0, by + 3.0, bz + 1.0]);
                    if let Some((e, _)) = up.first() {
                        self.act = Some((Act::Attack(*e), self.act.map_or(0.0, |a| a.1)));
                        self.act_at = cx.now;
                    } else if expired || dist(me.eye, top(b)) > 4.5 {
                        self.act = None;
                    }
                }
                Act::Attack(e) => {
                    if expired || e.position(h).is_none() {
                        self.act = None;
                        (self.clicked_at, self.wait) = (cx.now, inventory::delay_ms(&self.a_delay, cx.rng));
                    }
                }
            }
        }
        if self.act.is_none() && cx.now.saturating_sub(self.clicked_at) >= self.wait {
            self.act = self.find_action(h, me, inv, &t);
            self.act_at = cx.now;
        }
        let Some((act, eff)) = self.act else { return self.release(cx) };
        self.status = "";
        if cx.claims.rotation.owner() == Some("Freecam") || !cx.claims.rotation.acquire(INFO.name) {
            self.status = "aim lock";
            return;
        }
        self.aiming = true;
        if inv.selected != slot as usize {
            self.prev_slot.get_or_insert(inv.selected as u8);
            cx.actions.push(Action::SelectSlot(slot));
        }
        if let Some(p) = Self::act_point(h, me, act) {
            self.aim(me, p);
        }
        self.try_act(host, act, eff, cx);
    }

    fn tick_manual(&mut self, host: &dyn ClientHost, me: &Me, inv: &Inv, cx: &mut Cx) {
        let h: &dyn Host = host;
        let held_use = (host.window_focused() && cx.mouse[1]) || host.mapping("key.use").ok().flatten().is_some_and(|m| m.down);
        let holding = inv.get(HOTBAR + inv.selected).is_some_and(|s| s.id == CRYSTAL_ITEM);
        if !held_use || !holding {
            self.base = None;
            return self.release(cx);
        }
        if self.base.is_none() {
            match Self::crosshair(host) {
                Some(CrosshairTarget::Block { pos, .. }) if is_base(me.level, h, [pos.x, pos.y, pos.z]) => self.base = Some([pos.x, pos.y, pos.z]),
                Some(CrosshairTarget::Entity { entity, .. }) if entity.kind(h).is_some_and(|k| k.id(h) == CRYSTAL_ENTITY) => {
                    let base = entity.position(h).map(|p| [p[0].floor() as i32, p[1].floor() as i32 - 1, p[2].floor() as i32]);
                    self.base = base.filter(|b| is_base(me.level, h, *b));
                }
                _ => {}
            }
        }
        let Some(b) = self.base else { return };
        if !is_base(me.level, h, b) {
            self.base = None;
            return self.release(cx);
        }
        let (bx, by, bz) = (f64::from(b[0]), f64::from(b[1]), f64::from(b[2]));
        let up = crystals_in(h, me.level, [bx, by + 1.0, bz], [bx + 1.0, by + 3.0, bz + 1.0]);
        let act = match up.first() {
            Some((e, at)) if self.safe(h, me, inv, *at) => Act::Attack(*e),
            Some(_) => return,
            None => Act::Place(b),
        };
        if !cx.claims.rotation.acquire(INFO.name) {
            return;
        }
        self.aiming = true;
        if let Some(p) = Self::act_point(h, me, act) {
            self.aim(me, p);
        }
        if cx.now.saturating_sub(self.clicked_at) < self.wait {
            return;
        }
        if self.try_act(host, act, 1.0, cx) {
            (self.clicked_at, self.wait) = (cx.now, inventory::delay_ms(&self.m_delay, cx.rng));
        }
    }
}

impl Module for CrystalAura {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.mode),
            ValueRef::Filter(&mut self.a_filter),
            ValueRef::Mode(&mut self.a_target_mode),
            ValueRef::Number(&mut self.a_range),
            ValueRef::Number(&mut self.a_max_angle),
            ValueRef::Number(&mut self.a_aim_speed),
            ValueRef::Number(&mut self.a_min_efficiency),
            ValueRef::Range(&mut self.a_delay),
            ValueRef::Number(&mut self.a_max_self),
            ValueRef::Bool(&mut self.a_auto_obsidian),
            ValueRef::Bool(&mut self.a_anti_suicide),
            ValueRef::Mode(&mut self.a_optimization),
            ValueRef::Number(&mut self.a_rapid_min),
            ValueRef::Bool(&mut self.a_predict_velocity),
            ValueRef::Bool(&mut self.a_center_screen),
            ValueRef::Bool(&mut self.a_show_target),
            ValueRef::Color(&mut self.a_target_color),
            ValueRef::Color(&mut self.a_attack_color),
            ValueRef::Number(&mut self.m_aim_speed),
            ValueRef::Bool(&mut self.m_anti_suicide),
            ValueRef::Number(&mut self.m_max_self),
            ValueRef::Range(&mut self.m_delay),
            ValueRef::Mode(&mut self.m_optimization),
            ValueRef::Bool(&mut self.m_place_obsidian),
            ValueRef::Bool(&mut self.m_show_target_block),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        if let Some(rest) = id.strip_prefix("Mode-Auto-") {
            return self.auto()
                && match rest {
                    "Rapid min efficiency" => self.a_optimization.is("Rapid fire"),
                    "Target color" | "Attack color" => self.a_show_target.get(),
                    _ => true,
                };
        }
        if id.starts_with("Mode-Manual-") {
            return !self.auto();
        }
        let _ = (A_RANGE, A_RAPID, A_TARGET_COLOR, A_ATTACK_COLOR);
        true
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().to_owned())
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 6);
        (self.base, self.target, self.wait) = (None, None, 0);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.release(cx);
        self.base = None;
    }

    fn level_unload(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.release(cx);
        self.base = None;
    }

    fn debug(&self) -> String {
        format!("{} act {:?} status {:?} base {:?} aiming {}", self.mode.get(), self.act, self.status, self.base, self.aiming)
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return self.release(cx) };
        if host.observed_screen_id().is_some() {
            return self.release(cx);
        }
        if self.auto() { self.tick_auto(host, &me, &inv, cx) } else { self.tick_manual(host, &me, &inv, cx) }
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

    #[test]
    fn damage() {
        // Point blank with nothing in the way: the largest blast.
        assert_eq!(raw_damage(0.0, 1.0), max_damage());
        assert_eq!(raw_damage(1.0, 1.0), 1.0);
        assert!(raw_damage(0.5, 1.0) > raw_damage(0.5, 0.5));
        // Resistance V stops it all; full diamond takes a share off.
        assert_eq!(reduce(40.0, 0.0, 0.0, Some(4), 0.0), 0.0);
        assert!(reduce(40.0, 20.0, 8.0, None, 0.0) < 40.0);
        assert!(reduce(40.0, 0.0, 0.0, None, 16.0) < reduce(40.0, 0.0, 0.0, None, 0.0));
    }
}

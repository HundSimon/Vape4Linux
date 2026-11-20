//! AutoAnchor (`module/blatant/AutoAnchor.java`). Places a respawn anchor on the block under
//! the crosshair, charges it with glowstone and detonates it. "On bind" runs once when turned
//! on; "On place" takes over after the player places an anchor by hand. "Safe anchor" first puts
//! a glowstone block between the player and the anchor, "Double anchor" places and blows a
//! second one.
//!
//! Horizon has no outgoing-rotation override, so "Silent aim" turns the real view as well.

use mod_api::{
    ClientHost, ClipBlock, ClipFluid, CrosshairTarget, Flow, Host, InteractionKey, InteractionKeyMappingTriggeredEvent,
    LevelRef,
};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, Stack, HOTBAR};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{self, Accel, Driver, Fixed};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, ModeValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoAnchor",
    category: Category::Utility,
    description: "Places, charges, and detonates a respawn anchor",
    default_key: None,
    visible_by_default: true,
    // -8109323
    color: 0xFF84_42F5,
};

const ID_EXPLOSION_ITEM: &str = "Explosion item whitelist-autoanchor-explosionitemwhitelist";
const ID_SILENT: &str = "Aim assist-Silent aim";
const ID_SPEED: &str = "Aim assist-Aim speed";
const ANCHOR: &str = "minecraft:respawn_anchor";
const GLOWSTONE: &str = "minecraft:glowstone";
const REACH: f64 = 4.5;
const RETRIES: u32 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    FindItems,
    PlaceAnchor,
    WaitAnchor,
    Shield,
    Charge,
    SwapExplosion,
    Detonate,
    Finish,
}

type Pos = [i32; 3];

fn offset(p: Pos, f: [i32; 3]) -> Pos {
    [p[0] + f[0], p[1] + f[1], p[2] + f[2]]
}

fn fpos(p: Pos) -> [f64; 3] {
    [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]
}

/// Whether the segment `from`-`to` passes through the box `lo`-`hi` (slab test).
pub fn segment_hits_box(from: [f64; 3], to: [f64; 3], lo: [f64; 3], hi: [f64; 3]) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for i in 0..3 {
        let d = to[i] - from[i];
        if d.abs() < 1e-12 {
            if from[i] < lo[i] || from[i] > hi[i] {
                return false;
            }
            continue;
        }
        let (mut a, mut b) = ((lo[i] - from[i]) / d, (hi[i] - from[i]) / d);
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        t0 = t0.max(a);
        t1 = t1.min(b);
        if t0 > t1 {
            return false;
        }
    }
    true
}

fn block_box(p: Pos) -> ([f64; 3], [f64; 3]) {
    let lo = fpos(p);
    (lo, [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0])
}

/// `computeVisibilityRatio`: the share of sample points on the player's box that `shield`
/// hides from `from`.
pub fn hidden_share(from: [f64; 3], player: ([f64; 3], [f64; 3]), shield: Pos) -> f32 {
    let (lo, hi) = player;
    let (blo, bhi) = block_box(shield);
    let step = |a: f64, b: f64| 1.0 / ((b - a) * 2.0 + 1.0);
    let (xs, ys, zs) = (step(lo[0], hi[0]), step(lo[1], hi[1]), step(lo[2], hi[2]));
    let xo = (1.0 - (1.0 / xs).floor() * xs) / 2.0;
    let zo = (1.0 - (1.0 / zs).floor() * zs) / 2.0;
    let (mut hit, mut all) = (0u32, 0u32);
    let mut x = 0.0;
    while x <= 1.0 {
        let mut y = 0.0;
        while y <= 1.0 {
            let mut z = 0.0;
            while z <= 1.0 {
                let p = [lo[0] + (hi[0] - lo[0]) * x + xo, lo[1] + (hi[1] - lo[1]) * y, lo[2] + (hi[2] - lo[2]) * z + zo];
                hit += u32::from(segment_hits_box(from, p, blo, bhi));
                all += 1;
                z += zs;
            }
            y += ys;
        }
        x += xs;
    }
    if all == 0 { 0.0 } else { hit as f32 / all as f32 }
}

/// The points on an anchor the Java tries to look at: face centres, then off-centre spots.
fn anchor_points(a: Pos) -> [[f64; 3]; 14] {
    let [x, y, z] = fpos(a);
    [
        [x + 0.5, y + 1.0, z + 0.5],
        [x + 0.5, y, z + 0.5],
        [x, y + 0.5, z + 0.5],
        [x + 1.0, y + 0.5, z + 0.5],
        [x + 0.5, y + 0.5, z],
        [x + 0.5, y + 0.5, z + 1.0],
        [x + 0.25, y + 1.0, z + 0.5],
        [x + 0.75, y + 1.0, z + 0.5],
        [x, y + 0.25, z + 0.5],
        [x + 1.0, y + 0.75, z + 0.5],
        [x + 0.5, y + 0.25, z],
        [x + 0.5, y + 0.75, z + 1.0],
        [x + 0.25, y, z + 0.5],
        [x + 0.75, y, z + 0.5],
    ]
}

fn air(level: LevelRef, h: &dyn Host, p: Pos) -> bool {
    let id = level.block(h, p).map(|b| b.id(h));
    id.is_none_or(|i| i.ends_with(":air") || i.ends_with("_air")) || {
        let (lo, hi) = block_box(p);
        !level.has_collisions(h, [lo[0] + 0.01, lo[1] + 0.01, lo[2] + 0.01, hi[0] - 0.01, hi[1] - 0.01, hi[2] - 0.01]).unwrap_or(true)
            && level.fluid_height(h, p).is_none_or(|f| f <= 0.0)
    }
}

fn is_block(level: LevelRef, h: &dyn Host, p: Pos, id: &str) -> bool {
    level.block(h, p).is_some_and(|b| b.id(h) == id)
}

fn looking_at(host: &dyn ClientHost) -> Option<(Pos, [i32; 3])> {
    match host.crosshair_target()? {
        CrosshairTarget::Block { pos, hit, .. } => Some(([pos.x, pos.y, pos.z], hit.face)),
        _ => None,
    }
}

fn looking_at_anchor(host: &dyn ClientHost, me: &Me) -> Option<Pos> {
    let (p, _) = looking_at(host)?;
    is_block(me.level, host, p, ANCHOR).then_some(p)
}

/// A shield block: where it goes, the block it is placed against and that block's face.
#[derive(Clone, Copy, Debug)]
struct Shield {
    block: Pos,
    support: Pos,
    face: [i32; 3],
}

pub struct AutoAnchor {
    mode: ModeValue,
    double_anchor: BoolValue,
    safe_anchor: BoolValue,
    explosion_whitelist: BoolValue,
    explosion_item: ListValue,
    aim_assist: BoolValue,
    silent_aim: BoolValue,
    aim_speed: NumberValue,
    delay: RangeValue,
    state: State,
    anchor_slot: Option<u8>,
    glowstone_slot: Option<u8>,
    prev_slot: Option<u8>,
    base: Option<Pos>,
    face: Option<[i32; 3]>,
    anchor: Option<Pos>,
    shield: Option<Shield>,
    shield_started: bool,
    shield_step: u32,
    shield_placed: bool,
    placed: bool,
    double_done: bool,
    retries: u32,
    wait_retries: u32,
    charge_retries: u32,
    timer: u64,
    action_delay: u64,
    ctrl: Option<Fixed>,
    driver: Driver,
    off: bool,
}

impl Default for AutoAnchor {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["On bind", "On place"], 0),
            double_anchor: BoolValue::new("Double anchor", "Double anchor", false),
            safe_anchor: BoolValue::new("Safe anchor", "Safe anchor", false),
            explosion_whitelist: BoolValue::new("Explosion item whitelist", "Explosion item whitelist", false),
            explosion_item: ListValue::new(ID_EXPLOSION_ITEM, "Explosion item", &["totem of undying"]),
            aim_assist: BoolValue::new("Aim assist", "Aim assist", true),
            silent_aim: BoolValue::new(ID_SILENT, "Silent aim", true),
            aim_speed: NumberValue::new(ID_SPEED, "Aim speed", 12.0, 1.0, 15.0, 0.1),
            delay: RangeValue::new("Delay", "Delay", (50.0, 100.0), 0.0, 500.0, 1.0),
            state: State::FindItems,
            anchor_slot: None,
            glowstone_slot: None,
            prev_slot: None,
            base: None,
            face: None,
            anchor: None,
            shield: None,
            shield_started: false,
            shield_step: 0,
            shield_placed: false,
            placed: false,
            double_done: false,
            retries: 0,
            wait_retries: 0,
            charge_retries: 0,
            timer: 0,
            action_delay: 0,
            ctrl: None,
            driver: Driver::default(),
            off: false,
        }
    }
}

fn hotbar_slot(inv: &Inv, id: &str) -> Option<u8> {
    (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| s.id == id)).map(|i| i as u8)
}

fn list_has(list: &ListValue, s: &Stack) -> bool {
    list.items.iter().filter(|i| i.enabled).any(|i| {
        let e = i.text.trim().to_ascii_lowercase().replace(' ', "_");
        items::in_group(&e, &s.id, false) || s.id.eq_ignore_ascii_case(&e) || s.path().eq_ignore_ascii_case(&e)
    })
}

impl AutoAnchor {
    fn on_place(&self) -> bool {
        self.mode.is("On place")
    }

    fn reset_state(&mut self) {
        (self.state, self.anchor_slot, self.glowstone_slot, self.retries) = (State::FindItems, None, None, 0);
        (self.double_done, self.placed, self.wait_retries, self.charge_retries) = (false, false, 0, 0);
        (self.base, self.face, self.anchor, self.shield) = (None, None, None, None);
        (self.shield_started, self.shield_step, self.shield_placed) = (false, 0, false);
    }

    fn release(&mut self, cx: &mut Cx) {
        cx.claims.rotation.release(INFO.name);
        self.ctrl = None;
    }

    fn restore_slot(&mut self, cx: &mut Cx) {
        if let Some(s) = self.prev_slot.take() {
            cx.actions.push(Action::SelectSlot(s));
        }
    }

    fn finish(&mut self, cx: &mut Cx) {
        self.release(cx);
        self.restore_slot(cx);
        self.reset_state();
        if self.on_place() {
            self.state = State::Idle;
        } else {
            self.off = true;
        }
    }

    fn next_charge_state(&self) -> State {
        if self.safe_anchor.get() { State::Shield } else { State::Charge }
    }

    fn reset_timer(&mut self, cx: &mut Cx) {
        self.timer = cx.now;
        self.action_delay = inventory::delay_ms(&self.delay, cx.rng);
    }

    fn waited(&self, now: u64) -> bool {
        now.saturating_sub(self.timer) >= self.action_delay
    }

    fn to_charge(&mut self, cx: &mut Cx) {
        self.state = State::Charge;
        self.reset_timer(cx);
        self.retries = 0;
    }

    fn use_slot(&self, slot: Option<u8>, cx: &mut Cx) {
        if let Some(s) = slot {
            cx.actions.push(Action::SelectSlot(s));
        }
        cx.actions.push(Action::Click("key.use"));
    }

    fn aim(&mut self, me: &Me, point: [f64; 3]) {
        if !self.aim_assist.get() {
            return;
        }
        let (yaw, pitch) = rotation::aim(me.eye, point);
        let target = (rotation::continue_yaw(me.rotation.0, yaw), pitch);
        let ctrl = self.ctrl.get_or_insert_with(|| {
            let mut c = Fixed::new(target.0, target.1);
            c.tolerance = 0.0;
            c.clamp_step_to_remaining = true;
            c.accel = Accel::Linear;
            c
        });
        ctrl.speed = self.aim_speed.get() as f32;
        if ctrl.target != target {
            ctrl.target = target;
            ctrl.complete = false;
        }
    }

    /// `findBestAnchorFace`: the reachable point on the anchor nearest the current view,
    /// leaving out rays through `obstruction`.
    fn best_face(&self, host: &dyn ClientHost, me: &Me, obstruction: Option<Pos>) -> Option<[f64; 3]> {
        let a = self.anchor?;
        let h: &dyn Host = host;
        let mut best: Option<([f64; 3], f32)> = None;
        for p in anchor_points(a) {
            if let Some(o) = obstruction {
                let (lo, hi) = block_box(o);
                if segment_hits_box(me.eye, p, lo, hi) {
                    continue;
                }
            }
            let d = [p[0] - me.eye[0], p[1] - me.eye[1], p[2] - me.eye[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if len <= 1e-4 {
                continue;
            }
            let s = REACH / len;
            let reach = [me.eye[0] + d[0] * s, me.eye[1] + d[1] * s, me.eye[2] + d[2] * s];
            let hit = me.level.clip(h, me.eye, reach, ClipBlock::Outline, ClipFluid::None);
            if !hit.is_some_and(|c| !c.miss && c.block == a) {
                continue;
            }
            let (yaw, pitch) = rotation::aim(me.eye, p);
            let (dy, dp) = (rotation::wrap(yaw - me.rotation.0), pitch - me.rotation.1);
            let ang = (dy * dy + dp * dp).sqrt();
            if best.is_none_or(|(_, b)| ang < b) {
                best = Some((p, ang));
            }
        }
        best.map(|b| b.0)
    }

    fn anchor_aim_point(&self, host: &dyn ClientHost, me: &Me) -> Option<[f64; 3]> {
        let Some(a) = self.anchor else { return self.base.map(top_center) };
        Some(self.best_face(host, me, self.shield.map(|s| s.block)).unwrap_or([f64::from(a[0]) + 0.5, f64::from(a[1]) + 0.5, f64::from(a[2]) + 0.5]))
    }

    /// `findShieldCandidate`: an empty block on the line to the anchor, with something to place
    /// it against, that hides the most of the player from the anchor.
    fn shield_candidate(&self, host: &dyn ClientHost, me: &Me) -> Option<Shield> {
        let h: &dyn Host = host;
        let a = self.anchor?;
        let aim = self.best_face(host, me, None)?;
        let d = [aim[0] - me.pos[0], aim[1] - me.pos[1], aim[2] - me.pos[2]];
        let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if dist < 1.5 {
            return None;
        }
        let dir = [d[0] / dist, d[1] / dist, d[2] / dist];
        let mut cells: Vec<Pos> = Vec::new();
        let mut off = 0.8;
        while off < dist - 0.5 {
            let c = [(me.pos[0] + dir[0] * off).floor() as i32, (me.pos[1] + dir[1] * off).floor() as i32, (me.pos[2] + dir[2] * off).floor() as i32];
            if c != a && !cells.contains(&c) {
                cells.push(c);
            }
            off += 0.4;
        }
        let [plo, phi] = me.entity.bounding_box(h)?;
        let mut best: Option<(Shield, f32)> = None;
        for c in cells {
            if !air(me.level, h, c) {
                continue;
            }
            let (lo, hi) = block_box(c);
            let overlaps = (0..3).all(|i| plo[i] < hi[i] && phi[i] > lo[i]);
            if overlaps {
                continue;
            }
            const SIDES: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]];
            let Some(side) = SIDES.into_iter().find(|&s| !air(me.level, h, offset(c, s))) else { continue };
            // A block that hides none of the anchor is no use.
            let fully_visible = anchor_points(a).iter().take(6).chain(std::iter::once(&[f64::from(a[0]) + 0.5, f64::from(a[1]) + 0.5, f64::from(a[2]) + 0.5]))
                .all(|p| !segment_hits_box(me.eye, *p, lo, hi));
            if fully_visible {
                continue;
            }
            let Some(view) = self.best_face(host, me, Some(c)) else { continue };
            let shield = Shield { block: c, support: offset(c, side), face: [-side[0], -side[1], -side[2]] };
            let share = hidden_share(view, (plo, phi), c);
            if share >= 0.15 {
                return Some(shield);
            }
            if best.is_none_or(|(_, b)| share > b) {
                best = Some((shield, share));
            }
        }
        best.map(|b| b.0)
    }

    fn place_shield(&mut self, host: &dyn ClientHost, me: &Me, inv: &Inv, cx: &mut Cx) {
        if !self.shield_started {
            self.shield_started = true;
            let enough = self.glowstone_slot.and_then(|s| inv.get(HOTBAR + s as usize)).is_some_and(|s| s.count >= 2);
            self.shield = if enough { self.shield_candidate(host, me) } else { None };
            (self.shield_placed, self.shield_step) = (false, 0);
        }
        let Some(sh) = self.shield else { return self.to_charge(cx) };
        let c = [f64::from(sh.support[0]) + 0.5, f64::from(sh.support[1]) + 0.5, f64::from(sh.support[2]) + 0.5];
        self.aim(me, [c[0] + f64::from(sh.face[0]) * 0.5, c[1] + f64::from(sh.face[1]) * 0.5, c[2] + f64::from(sh.face[2]) * 0.5]);
        if !self.waited(cx.now) {
            return;
        }
        if self.shield_step < 1 {
            self.shield_step += 1;
            return;
        }
        if !self.shield_placed {
            if looking_at(host).is_none() {
                self.retries += 1;
                if self.retries > RETRIES {
                    self.to_charge(cx);
                }
                return;
            }
            self.use_slot(self.glowstone_slot, cx);
            self.shield_placed = true;
            self.charge_retries = 0;
            return;
        }
        if air(me.level, host, sh.block) {
            self.charge_retries += 1;
            if self.charge_retries <= RETRIES {
                return;
            }
        }
        self.to_charge(cx);
    }

    fn explosion_slot(&self, inv: &Inv) -> Option<u8> {
        let wl = self.explosion_whitelist.get().then(|| (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| list_has(&self.explosion_item, s))));
        wl.flatten().map(|i| i as u8).or(self.anchor_slot)
    }

    /// One aimed step at the anchor: false while waiting, retrying, or after giving up.
    fn at_anchor(&mut self, host: &dyn ClientHost, me: &Me, cx: &mut Cx) -> bool {
        if let Some(p) = self.anchor_aim_point(host, me) {
            self.aim(me, p);
        }
        if !self.waited(cx.now) {
            return false;
        }
        if looking_at_anchor(host, me).is_none() {
            self.retries += 1;
            if self.retries > RETRIES {
                self.state = State::Finish;
            }
            return false;
        }
        true
    }

    fn step(&mut self, host: &dyn ClientHost, me: &Me, inv: &Inv, cx: &mut Cx) {
        match self.state {
            State::Idle => {}
            State::FindItems => {
                self.anchor_slot = hotbar_slot(inv, ANCHOR);
                self.glowstone_slot = hotbar_slot(inv, GLOWSTONE);
                if self.anchor_slot.is_none() || self.glowstone_slot.is_none() {
                    for (missing, name) in [(self.anchor_slot.is_none(), "Respawn anchor"), (self.glowstone_slot.is_none(), "Glowstone")] {
                        if missing {
                            cx.notify.push("AutoAnchor", format!("{name} not in hotbar"), 0xFFFF_AA00, cx.now, 3000);
                        }
                    }
                    self.off = true;
                    return;
                }
                self.prev_slot = Some(inv.selected as u8);
                self.state = State::PlaceAnchor;
            }
            State::PlaceAnchor => {
                if self.anchor.is_none() || self.base.is_none() || self.face.is_none() {
                    if let Some(a) = looking_at_anchor(host, me) {
                        (self.base, self.anchor) = (Some(a), Some(a));
                        self.state = self.next_charge_state();
                        self.reset_timer(cx);
                        self.retries = 0;
                        return;
                    }
                    let Some((base, face)) = looking_at(host) else {
                        self.retries += 1;
                        if self.retries > 20 {
                            self.state = State::Finish;
                        }
                        return;
                    };
                    (self.base, self.face, self.anchor, self.retries) = (Some(base), Some(face), Some(offset(base, face)), 0);
                }
                let Some(base) = self.base else { return };
                self.aim(me, top_center(base));
                let on_base = looking_at(host).is_some_and(|(p, _)| Some(p) == self.base || Some(p) == self.anchor);
                if !self.placed && !on_base {
                    self.retries += 1;
                    if self.retries > 20 {
                        self.state = State::Finish;
                    }
                    return;
                }
                if !self.placed {
                    self.use_slot(self.anchor_slot, cx);
                    (self.placed, self.wait_retries) = (true, 0);
                    return;
                }
                let present = self.anchor.is_some_and(|a| is_block(me.level, host, a, ANCHOR));
                if !present {
                    self.wait_retries += 1;
                    if self.wait_retries <= RETRIES {
                        return;
                    }
                    (self.placed, self.wait_retries) = (false, 0);
                    self.charge_retries += 1;
                    if self.charge_retries > RETRIES {
                        self.state = State::Finish;
                    }
                    return;
                }
                (self.placed, self.wait_retries, self.charge_retries, self.retries) = (false, 0, 0, 0);
                self.state = self.next_charge_state();
                self.reset_timer(cx);
            }
            State::WaitAnchor => {
                let present = self.anchor.is_some_and(|a| is_block(me.level, host, a, ANCHOR));
                if !present && let Some(a) = looking_at_anchor(host, me) {
                    self.anchor = Some(a);
                }
                if present || looking_at_anchor(host, me).is_some() {
                    self.state = self.next_charge_state();
                    self.reset_timer(cx);
                    self.retries = 0;
                    return;
                }
                self.wait_retries += 1;
                if self.wait_retries > RETRIES {
                    self.finish(cx);
                }
            }
            State::Shield => self.place_shield(host, me, inv, cx),
            State::Charge => {
                if self.at_anchor(host, me, cx) {
                    self.use_slot(self.glowstone_slot, cx);
                    self.state = State::SwapExplosion;
                    self.reset_timer(cx);
                    self.retries = 0;
                }
            }
            State::SwapExplosion => {
                if self.at_anchor(host, me, cx) {
                    if let Some(s) = self.explosion_slot(inv) {
                        cx.actions.push(Action::SelectSlot(s));
                    }
                    self.state = State::Detonate;
                    self.reset_timer(cx);
                    self.retries = 0;
                }
            }
            State::Detonate => {
                if self.at_anchor(host, me, cx) {
                    cx.actions.push(Action::Click("key.use"));
                    if self.double_anchor.get() && !self.double_done {
                        // The second click puts a new anchor where the first one was.
                        cx.actions.push(Action::Click("key.use"));
                        self.double_done = true;
                        self.to_charge(cx);
                        return;
                    }
                    self.state = State::Finish;
                }
            }
            State::Finish => self.finish(cx),
        }
    }
}

fn top_center(p: Pos) -> [f64; 3] {
    [f64::from(p[0]) + 0.5, f64::from(p[1]) + 1.0, f64::from(p[2]) + 0.5]
}

impl Module for AutoAnchor {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.mode),
            ValueRef::Bool(&mut self.double_anchor),
            ValueRef::Bool(&mut self.safe_anchor),
            ValueRef::Bool(&mut self.explosion_whitelist),
            ValueRef::List(&mut self.explosion_item),
            ValueRef::Bool(&mut self.aim_assist),
            ValueRef::Bool(&mut self.silent_aim),
            ValueRef::Number(&mut self.aim_speed),
            ValueRef::Range(&mut self.delay),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            ID_EXPLOSION_ITEM => self.explosion_whitelist.get(),
            ID_SILENT | ID_SPEED => self.aim_assist.get(),
            _ => true,
        }
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 8);
        self.off = false;
        self.reset_state();
        if self.on_place() {
            self.state = State::Idle;
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.release(cx);
        self.restore_slot(cx);
        self.reset_state();
    }

    fn wants_disable(&self) -> bool {
        self.off
    }

    fn debug(&self) -> String {
        format!("{:?} anchor {:?} base {:?} shield {:?} retries {}", self.state, self.anchor, self.base, self.shield.map(|s| s.block), self.retries)
    }

    fn interaction(&mut self, host: &dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent, cx: &mut Cx) -> Flow {
        if event.key != InteractionKey::Use || !self.on_place() || self.state != State::Idle {
            return Flow::Continue;
        }
        let Some(inv) = Inv::read(host) else { return Flow::Continue };
        if !inv.get(HOTBAR + inv.selected).is_some_and(|s| s.id == ANCHOR) {
            return Flow::Continue;
        }
        let Some((base, face)) = looking_at(host) else { return Flow::Continue };
        let Some(glow) = hotbar_slot(&inv, GLOWSTONE) else {
            cx.notify.push("AutoAnchor", "Glowstone not in hotbar", 0xFFFF_AA00, cx.now, 3000);
            return Flow::Continue;
        };
        let sel = inv.selected as u8;
        (self.glowstone_slot, self.anchor_slot, self.prev_slot) = (Some(glow), Some(sel), Some(sel));
        (self.base, self.face, self.anchor) = (Some(base), Some(face), Some(offset(base, face)));
        (self.state, self.retries, self.wait_retries) = (State::WaitAnchor, 0, 0);
        Flow::Continue
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
        if self.state == State::Idle {
            if !self.on_place() {
                self.off = true;
            }
            return;
        }
        if !self.aim_assist.get() && self.ctrl.is_some() {
            self.release(cx);
        }
        if self.aim_assist.get() && !cx.claims.rotation.acquire(INFO.name) {
            return;
        }
        self.step(host, &me, &inv, cx);
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !self.aim_assist.get() || !cx.claims.rotation.is_owned_by(INFO.name) {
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
    fn boxes() {
        assert!(segment_hits_box([0.0, 0.5, -2.0], [0.0, 0.5, 2.0], [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]));
        assert!(!segment_hits_box([2.0, 0.5, -2.0], [2.0, 0.5, 2.0], [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]));
        // Too short to reach the box.
        assert!(!segment_hits_box([0.0, 0.5, -2.0], [0.0, 0.5, -1.0], [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]));
    }

    #[test]
    fn shield_share() {
        let player = ([-0.3, 0.0, -0.3], [0.3, 1.8, 0.3]);
        // A block straight between the anchor and the player's legs hides part of the player.
        let share = hidden_share([0.0, 0.5, 4.0], player, [-1, 0, 1]);
        assert!(share > 0.15 && share < 1.0, "{share}");
        assert_eq!(hidden_share([0.0, 0.5, 4.0], player, [10, 0, 10]), 0.0);
    }
}

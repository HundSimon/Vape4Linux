//! SilentAura (`module/combat/SilentAura.java`, with `silentaura/SilentAuraClicker`,
//! `SilentAuraRotationController` and `SilentAuraAimJitter`). Picks the best target in range and
//! angle, aims at it with a jittered proportional-integral controller and clicks the attack key
//! while the aim is within 3 degrees (the built-in clicker). With "Perfect swing" it attacks once
//! per full cooldown, and only while the crosshair is on the target.
//!
//! Horizon has no outgoing-rotation override, so the "silent" aim turns the real view. Gaps:
//! "Shield check" reads the target's blocking state where the host answers it (often not, for
//! other players on a client), and ShieldBreaker/HitSwap/AutoMace do not lift it; the "Ring" render is a flat circle at the target's feet; Perfect swing's
//! mace and falling-axe exceptions are left out; the Java's delayed disable (finishing the turn
//! before turning off) is not kept.

use mod_api::{ClientHost, CrosshairTarget, Host, RenderLevelStage, WorldDepth, WorldDrawContext, WorldLine, WorldRenderView};

use crate::core::actions::Action;
use crate::core::clicks::RandomClickDelay;
use crate::core::inventory;
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rng::Rng;
use crate::core::rotation::{self, Accel, Driver, Fixed};
use crate::core::targets::{self, Me, Target};
use crate::core::value::{BoolValue, ColorValue, FilterValue, ListValue, ModeValue, NumberValue, RangeValue, ValueRef};
use crate::render::world;

static INFO: ModuleInfo = ModuleInfo {
    name: "SilentAura",
    category: Category::Combat,
    description: "Simulates feel of Killaura\nAttacks and aims safely using built in AutoClicker to click, and Silent Aim system to aim",
    default_key: None,
    visible_by_default: true,
    // (int) 267655872188715318L
    color: 0xFFDB_1136,
};

const MODES: &[&str] = &["Distance", "Yaw", "Armor", "Threat", "Health"];
const RATE: &str = "Perfect swing-Attacks per Second";
const BREAK_DELAY: &str = "Break blocks-Break blocks delay";
const BREAK_WHITELIST: &str = "Break blocks-Break blocks whitelist";
const BREAK_ITEMS: &str = "Break blocks-Break blocks whitelist-SilentBlockBreakingItems";
const TARGET_COLOR: &str = "Show target-Target color";
const ATTACK_COLOR: &str = "Show target-Attack color";
const RENDER_TYPE: &str = "Show target-Render type";
const ALLOWED_ITEMS: &str = "Limit to items-silentaura-alloweditems";

/// `SilentAuraAimJitter`: an offset that drifts towards a new random goal every 0.1-1 s.
pub struct AimJitter {
    min: f64,
    max: f64,
    pub current: f64,
    goal: f64,
    next_goal_at: u64,
}

impl AimJitter {
    pub const fn new(min: f64, max: f64) -> Self {
        Self { min, max, current: 0.0, goal: 0.0, next_goal_at: 0 }
    }

    pub fn update(&mut self, now: u64, rng: &mut Rng) {
        if now >= self.next_goal_at {
            self.next_goal_at = now + rng.range(100, 1000) as u64;
            self.goal = self.min + rng.unit() * (self.max - self.min);
        }
        let step = 0.01 + rng.unit() * 0.05;
        if self.goal > self.current {
            self.current = (self.current + step).min(self.goal);
        } else if self.goal < self.current {
            self.current = (self.current - step).max(self.goal);
        }
    }
}

/// The controller gains, scaled at random each time the target changes (`randomizeGainFactors`).
#[derive(Clone, Copy)]
pub struct Gains {
    pub pitch_p: f32,
    pub pitch_i: f32,
    pub yaw_p: f32,
    pub yaw_i: f32,
}

impl Default for Gains {
    fn default() -> Self {
        Self { pitch_p: 1.0, pitch_i: 1.0, yaw_p: 1.0, yaw_i: 1.0 }
    }
}

impl Gains {
    fn random(rng: &mut Rng) -> Self {
        let mut f = |base: f64, span: f64| (base + rng.unit() * span) as f32;
        Self { pitch_p: f(0.85, 0.3), pitch_i: f(0.85, 0.3), yaw_p: f(0.8, 0.4), yaw_i: f(0.85, 0.3) }
    }
}

/// One tick of `updateAim`'s controller, everything as numbers.
pub struct AimInput {
    /// The view now and its change over the last tick.
    pub view: (f32, f32),
    pub last_step: (f32, f32),
    /// Yaw towards the jittered point, pitch towards the un-jittered x/z at the jittered height.
    pub desired: (f32, f32),
    pub distance: f64,
    /// Target and own horizontal speed, own vertical speed.
    pub target_speed: f64,
    pub own_speed: f64,
    pub own_vertical: f64,
    pub on_target: bool,
    pub screen_open: bool,
    /// Two random draws in 0..1: the pitch noise while moving vertically, and its sign.
    pub noise: (f64, f64),
}

/// The integral terms carried between ticks.
#[derive(Default, Clone, Copy)]
pub struct Integral {
    pub yaw: f32,
    pub pitch: f32,
}

/// `updateAim`: the rotation the controller should turn to this tick.
pub fn aim_step(i: &AimInput, g: Gains, acc: &mut Integral) -> (f32, f32) {
    let mut yaw_err = rotation::wrap(i.desired.0 - i.view.0);
    let mut pitch_err = rotation::wrap(i.desired.1 - i.view.1);
    let (prev_pitch, mut prev_yaw) = (i.last_step.1, i.last_step.0);
    let dt = 0.05f32;
    let same_direction = yaw_err.signum() == prev_yaw.signum();
    let pitch_p = 0.45 * g.pitch_p;
    let pitch_i = 0.91 * g.pitch_i;
    let mut yaw_p = (if i.on_target { 0.05 } else { 0.1 }) * g.yaw_p;
    let yaw_i = 0.33 * g.yaw_i;
    if i.own_vertical.abs() > 0.1 {
        pitch_err *= (1.0 + i.noise.0 * 0.32) as f32;
    }
    if same_direction && yaw_err.abs() < 20.0 {
        yaw_p *= 2.5;
        prev_yaw *= (1.0 + (i.target_speed + i.own_speed).min(0.25)) as f32;
    }
    if i.distance < 0.8 {
        let s = i.distance / 0.8;
        pitch_err *= (s * s) as f32;
        yaw_err *= s as f32;
    }
    let sign = if i.noise.1 >= 0.5 { -1.0 } else { 1.0 };
    let pitch_ctl = pitch_err - prev_pitch + prev_yaw * dt * sign;
    let yaw_ctl = yaw_err - prev_yaw;
    acc.pitch += pitch_ctl * dt;
    acc.yaw += yaw_ctl * dt;
    let pitch_adj = pitch_p * pitch_ctl + pitch_i * acc.pitch;
    let mut yaw_adj = yaw_p * yaw_ctl + yaw_i * acc.yaw;
    if yaw_err.abs() > 120.0 {
        acc.yaw = 0.0;
        yaw_adj = 0.0;
    }
    if i.screen_open {
        *acc = Integral::default();
    }
    (i.view.0 + yaw_err + yaw_adj / 3.0, i.view.1 + pitch_adj)
}

/// `SilentAuraRotationController.getSpeed`: aim speed times a log-normal draw clamped to 1.4-3,
/// slowed inside 0.8 blocks. `u1`, `u2` are uniform draws.
pub fn aim_speed(base: f64, u1: f64, u2: f64, distance: f64) -> f32 {
    let u1 = u1.max(1.0e-4);
    let gaussian = (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos();
    let mult = (0.65 + 0.25 * gaussian).exp().clamp(1.4, 3.0);
    let mut speed = base * mult;
    if distance < 0.8 {
        speed *= distance / 0.8;
    }
    speed as f32
}

/// The aim height (`updateAim`): below the target the jitter is halved; else the eye height,
/// capped at the top of the target, less 0.275.
pub fn aim_height(eye_y: f64, feet_y: f64, height: f64, jitter: f64) -> f64 {
    if eye_y < feet_y { feet_y + jitter * 0.5 } else { eye_y.min(feet_y + height) - 0.275 + jitter }
}

/// `RotationUtil.L`: how far, horizontally, the point `distance` along the view's yaw lands from
/// the target. Blocks, not degrees.
pub fn aim_miss(pos: [f64; 3], yaw: f32, target: [f64; 3], distance: f64) -> f64 {
    let a = (f64::from(yaw) + 90.0).to_radians();
    let (x, z) = (pos[0] + a.cos() * distance, pos[2] + a.sin() * distance);
    ((x - target[0]).powi(2) + (z - target[2]).powi(2)).sqrt()
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub struct SilentAura {
    filter: FilterValue,
    aim_speed: NumberValue,
    rate: RangeValue,
    extra_swing: NumberValue,
    max_angle: NumberValue,
    target_mode: ModeValue,
    target_area: ModeValue,
    shield_check: BoolValue,
    perfect_swing: BoolValue,
    disable_on_death: BoolValue,
    break_blocks: BoolValue,
    break_delay: RangeValue,
    break_whitelist: BoolValue,
    break_items: ListValue,
    require_mouse_down: BoolValue,
    show_target: BoolValue,
    target_color: ColorValue,
    attack_color: ColorValue,
    render_type: ModeValue,
    limit_to_items: BoolValue,
    allowed_items: ListValue,

    target: Option<Target>,
    ready: bool,
    on_target: bool,
    gains: Gains,
    acc: Integral,
    jitter: [AimJitter; 3],
    last_view: Option<(f32, f32)>,
    ctrl: Option<Fixed>,
    driver: Driver,
    delay: RandomClickDelay,
    last_click: u64,
    breaking: bool,
    next_break_check: u64,
    wants_off: bool,
}

impl Default for SilentAura {
    fn default() -> Self {
        Self {
            filter: FilterValue::new("Target Settings SilentAura"),
            aim_speed: NumberValue::new("Aim speed", "Aim speed", 7.0, 1.0, 10.0, 0.1),
            rate: RangeValue::new(RATE, "Attacks per Second", (6.0, 13.0), 1.0, 20.0, 1.0),
            extra_swing: NumberValue::new("Extra swing distance", "Extra swing distance", 1.0, 0.0, 3.0, 0.1),
            max_angle: NumberValue::new("Max angle", "Max angle", 120.0, 1.0, 360.0, 5.0),
            target_mode: ModeValue::new("Target mode", "Target mode", MODES, 0),
            target_area: ModeValue::new("Target area", "Target area", &["Center", "Closest"], 0),
            shield_check: BoolValue::new("Shield check", "Shield check", false),
            perfect_swing: BoolValue::new("Perfect swing", "Perfect swing", false),
            disable_on_death: BoolValue::new("Disable on death", "Disable on death", false),
            break_blocks: BoolValue::new("Break blocks", "Break blocks", false),
            break_delay: RangeValue::new(BREAK_DELAY, "Break blocks delay", (0.0, 10.0), 0.0, 2000.0, 1.0),
            break_whitelist: BoolValue::new(BREAK_WHITELIST, "Break blocks whitelist", false),
            break_items: ListValue::new(BREAK_ITEMS, "Block breaking items", &["pickaxes", "shovels"]),
            require_mouse_down: BoolValue::new("Require mouse down", "Require mouse down", false),
            show_target: BoolValue::new("Show target", "Show target", false),
            target_color: ColorValue::new(TARGET_COLOR, "Target color", 0.102_564_1, 0.560_784_3, 1.0, 50.0 / 255.0),
            attack_color: ColorValue::new(ATTACK_COLOR, "Attack color", 0.0, 1.0, 1.0, 100.0 / 255.0),
            render_type: ModeValue::new(RENDER_TYPE, "Render type", &["Ring", "Box"], 0),
            limit_to_items: BoolValue::new("Limit to items", "Limit to items", false),
            allowed_items: ListValue::new(ALLOWED_ITEMS, "Allowed Items", &[]),
            target: None,
            ready: false,
            on_target: false,
            gains: Gains::default(),
            acc: Integral::default(),
            jitter: [AimJitter::new(-0.3, 0.25), AimJitter::new(-0.15, 0.15), AimJitter::new(-0.15, 0.15)],
            last_view: None,
            ctrl: None,
            driver: Driver::default(),
            delay: RandomClickDelay::default(),
            last_click: 0,
            breaking: false,
            next_break_check: 0,
            wants_off: false,
        }
    }
}

impl SilentAura {
    /// `computeAimCoords`: the target's position, or the closest point of its box horizontally.
    fn aim_point(&self, me: &Me, t: &Target) -> [f64; 3] {
        if self.target_area.is("Closest") {
            let [lo, hi] = t.bbox;
            return [me.pos[0].clamp(lo[0], hi[0]), t.pos[1], me.pos[2].clamp(lo[2], hi[2])];
        }
        t.pos
    }

    fn range(&self) -> f64 {
        3.0 + self.extra_swing.get()
    }

    fn valid(&self, host: &dyn ClientHost, me: &Me, t: &Target, cx: &Cx) -> bool {
        if t.health <= 0.0 || dist(me.pos, self.aim_point(me, t)) > self.range() {
            return false;
        }
        let half = (self.max_angle.get() as i32 / 2) as f64;
        if inventory::yaw_angle(me.pos, me.rotation.0, t.pos) > half {
            return false;
        }
        let h: &dyn Host = host;
        if self.shield_check.get() && t.kind == targets::Kind::Player && t.living.and_then(|l| l.is_blocking(h)) == Some(true) {
            return false;
        }
        if self.limit_to_items.get() && !items::held_matches(&self.allowed_items, host, me, false) {
            return false;
        }
        targets::is_valid(&self.filter, t, me, host, cx.social)
    }

    fn reset(&mut self, cx: &mut Cx) {
        self.acc = Integral::default();
        self.target = None;
        self.ready = false;
        self.ctrl = None;
        self.driver.reset();
        cx.claims.rotation.release(INFO.name);
    }

    /// `handleBreakBlocks`: true while the player mines a block with the attack key.
    fn breaking_blocks(&mut self, host: &dyn ClientHost, me: &Me, cx: &mut Cx) -> bool {
        if !self.break_blocks.get() || cx.now < self.next_break_check {
            return false;
        }
        if self.break_whitelist.get() && !items::held_matches(&self.break_items, host, me, false) {
            return false;
        }
        if matches!(host.crosshair_target(), Some(CrosshairTarget::Block { .. })) && cx.mouse[0] {
            return true;
        }
        let (lo, hi) = (self.break_delay.low as i64, self.break_delay.high as i64);
        self.next_break_check = cx.now + if hi > lo { cx.rng.range(lo, hi) } else { lo } as u64;
        false
    }

    fn pick(&self, host: &dyn ClientHost, me: &Me, cx: &Cx) -> Option<Target> {
        let mut found: Vec<(f64, Target)> = targets::scan(host, me, self.range() + 3.0)
            .into_iter()
            .filter(|t| self.valid(host, me, t, cx))
            .map(|t| {
                let off = inventory::yaw_angle(me.pos, me.rotation.0, t.pos);
                let key = match self.target_mode.get() {
                    "Yaw" => off,
                    "Health" => f64::from(t.health),
                    _ => t.distance,
                };
                (key, t)
            })
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.into_iter().next().map(|(_, t)| t)
    }

    fn looking_at_target(&self, host: &dyn ClientHost) -> bool {
        let Some(t) = &self.target else { return false };
        matches!(host.crosshair_target(), Some(CrosshairTarget::Entity { entity, .. }) if entity == t.entity)
    }

    fn update_aim(&mut self, host: &dyn ClientHost, me: &Me, t: &Target, cx: &mut Cx) {
        for j in &mut self.jitter {
            j.update(cx.now, cx.rng);
        }
        let point = self.aim_point(me, t);
        let old = cx.positions.pair(t.entity).map_or(t.pos, |(old, _)| old);
        let (mx, mz) = (t.pos[0] - old[0], t.pos[2] - old[2]);
        let target_speed = (mx * mx + mz * mz).sqrt();
        let jx = point[0] + self.jitter[1].current * (1.0 + target_speed);
        let jz = point[2] + self.jitter[2].current * (1.0 + target_speed);
        let height = t.bbox[1][1] - t.bbox[0][1];
        let eye_y = me.pos[1] + 1.62;
        let jy = aim_height(eye_y, point[1], height, self.jitter[0].current);
        let (yaw, _) = rotation::aim(me.eye, [jx, jy, jz]);
        let (_, pitch) = rotation::aim(me.eye, [point[0], jy, point[2]]);
        let view = me.rotation;
        let last = self.last_view.unwrap_or(view);
        let input = AimInput {
            view,
            last_step: (view.0 - last.0, view.1 - last.1),
            desired: (yaw, pitch),
            distance: dist(me.pos, point),
            target_speed,
            own_speed: (me.velocity[0].powi(2) + me.velocity[2].powi(2)).sqrt(),
            own_vertical: me.velocity[1],
            on_target: self.on_target,
            screen_open: host.observed_screen_id().is_some(),
            noise: (cx.rng.unit(), cx.rng.unit()),
        };
        let goal = aim_step(&input, self.gains, &mut self.acc);
        let speed = aim_speed(self.aim_speed.get(), cx.rng.unit(), cx.rng.unit(), input.distance);
        let c = self.ctrl.get_or_insert_with(|| {
            let mut c = Fixed::new(goal.0, goal.1);
            c.tolerance = 0.0;
            c.accel = Accel::None;
            c.clamp_step_to_remaining = true;
            c
        });
        c.speed = speed;
        c.target = (rotation::continue_yaw(view.0, goal.0), goal.1.clamp(-90.0, 90.0));
        c.complete = false;
    }

    fn can_attack(&self, host: &dyn ClientHost) -> bool {
        self.ready && !self.breaking && host.observed_screen_id().is_none()
    }
}

impl Module for SilentAura {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Filter(&mut self.filter),
            ValueRef::Number(&mut self.aim_speed),
            ValueRef::Range(&mut self.rate),
            ValueRef::Number(&mut self.extra_swing),
            ValueRef::Number(&mut self.max_angle),
            ValueRef::Mode(&mut self.target_mode),
            ValueRef::Mode(&mut self.target_area),
            ValueRef::Bool(&mut self.shield_check),
            ValueRef::Bool(&mut self.perfect_swing),
            ValueRef::Bool(&mut self.disable_on_death),
            ValueRef::Bool(&mut self.break_blocks),
            ValueRef::Range(&mut self.break_delay),
            ValueRef::Bool(&mut self.break_whitelist),
            ValueRef::List(&mut self.break_items),
            ValueRef::Bool(&mut self.require_mouse_down),
            ValueRef::Bool(&mut self.show_target),
            ValueRef::Color(&mut self.target_color),
            ValueRef::Color(&mut self.attack_color),
            ValueRef::Mode(&mut self.render_type),
            ValueRef::Bool(&mut self.limit_to_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            RATE => !self.perfect_swing.get(),
            BREAK_DELAY | BREAK_WHITELIST => self.break_blocks.get(),
            BREAK_ITEMS => self.break_blocks.get() && self.break_whitelist.get(),
            TARGET_COLOR | ATTACK_COLOR | RENDER_TYPE => self.show_target.get(),
            ALLOWED_ITEMS => self.limit_to_items.get(),
            _ => true,
        }
    }

    fn detailed_suffix(&self) -> Option<String> {
        if self.perfect_swing.get() {
            return None;
        }
        Some(format!("{}-{}cps", self.rate.low as i64, self.rate.high as i64))
    }

    fn wants_disable(&self) -> bool {
        self.wants_off
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else {
            self.reset(cx);
            return;
        };
        self.breaking = self.breaking_blocks(host, &me, cx);
        let view = me.rotation;
        let h: &dyn Host = host;
        if self.breaking {
            self.reset(cx);
        } else if self.disable_on_death.get() && me.living.health(h).is_some_and(|hp| hp <= 0.0) {
            self.wants_off = true;
            self.reset(cx);
        } else if !host.window_focused() || (self.require_mouse_down.get() && !cx.mouse[0]) {
            self.reset(cx);
        } else if cx.claims.rotation.owner() == Some("Freecam") {
            self.reset(cx);
        } else {
            self.on_target = self.target.is_some() && self.looking_at_target(host);
            match self.pick(host, &me, cx) {
                Some(t) if cx.claims.rotation.acquire(INFO.name) => {
                    if self.target.as_ref().is_none_or(|old| old.entity != t.entity) {
                        self.gains = Gains::random(cx.rng);
                    }
                    let off = aim_miss(me.pos, view.0, t.pos, t.distance);
                    let in_range = dist(me.pos, self.aim_point(&me, &t)) <= self.range();
                    self.ready = if self.perfect_swing.get() {
                        matches!(host.crosshair_target(), Some(CrosshairTarget::Entity { entity, .. }) if entity == t.entity)
                    } else {
                        off < 3.0 && in_range
                    };
                    self.update_aim(host, &me, &t, cx);
                    self.target = Some(t);
                }
                _ => self.reset(cx),
            }
        }
        self.last_view = Some(view);

        // Perfect swing: one attack per full cooldown, through the attack key.
        if self.perfect_swing.get() && self.can_attack(host) && host.playing() {
            let full = host.local_player().and_then(|p| p.attack_strength_scale(h, 0.0)).unwrap_or_else(|| crate::core::local::attack_scale(0.0)) >= 1.0;
            if full {
                cx.actions.push(Action::Click("key.attack"));
            }
        }
    }

    /// The built-in clicker (`SilentAuraClicker`) and the aim, once a frame.
    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if self.target.is_none() || !cx.claims.rotation.is_owned_by(INFO.name) {
            return;
        }
        let Some(me) = Me::read(host) else { return };
        if let Some(ctrl) = self.ctrl.as_mut() {
            let sens = host.input_options().sensitivity;
            if let Some((yaw, pitch)) = self.driver.run(ctrl, me.rotation, sens, cx.now) {
                cx.actions.push(Action::Rotate { yaw, pitch });
            }
        }
        if self.perfect_swing.get() || !self.can_attack(host) || !host.playing() || cx.claims.mouse_buttons.is_locked() {
            return;
        }
        let since = cx.now.saturating_sub(self.last_click);
        if self.delay.elapsed(since, (self.rate.low, self.rate.high), cx.rng) {
            cx.actions.push(Action::Click("key.attack"));
            self.last_click = cx.now;
        }
    }

    fn world(
        &mut self,
        host: &dyn ClientHost,
        stage: RenderLevelStage,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel || !self.show_target.get() || host.observed_screen_id().is_some() {
            return;
        }
        let Some(t) = &self.target else { return };
        let color = if self.looking_at_target(host) { self.attack_color.argb(cx.now) } else { self.target_color.argb(cx.now) };
        let bbox = cx.positions.lerp_box(t.entity, t.bbox, view.partial_tick);
        if self.render_type.is("Box") {
            let mut quads = Vec::new();
            world::box_quads(bbox, color, WorldDepth::ThroughWalls, &mut quads);
            world::flush(draw, &[], &quads);
            return;
        }
        let radius = if t.kind == targets::Kind::Player { 0.7 } else { (bbox[1][0] - bbox[0][0]) as f64 };
        let c = [(bbox[0][0] + bbox[1][0]) / 2.0, bbox[0][1] + 0.05, (bbox[0][2] + bbox[1][2]) / 2.0];
        let ring = |i: i32| {
            let a = f64::from(i) / 50.0 * std::f64::consts::TAU;
            [c[0] + a.cos() * radius, c[1], c[2] + a.sin() * radius]
        };
        let lines: Vec<WorldLine> =
            (0..50).map(|i| WorldLine::new(ring(i), ring(i + 1), color | 0xFF00_0000, 2.0, WorldDepth::ThroughWalls)).collect();
        world::flush(draw, &lines, &[]);
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 5);
        self.wants_off = false;
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.wants_off = false;
        self.last_view = None;
        self.reset(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(view: (f32, f32), desired: (f32, f32)) -> AimInput {
        AimInput {
            view,
            last_step: (0.0, 0.0),
            desired,
            distance: 3.0,
            target_speed: 0.0,
            own_speed: 0.0,
            own_vertical: 0.0,
            on_target: false,
            screen_open: false,
            noise: (0.0, 0.0),
        }
    }

    #[test]
    fn aim_step_turns_towards_the_target() {
        let mut acc = Integral::default();
        let (yaw, pitch) = aim_step(&input((0.0, 0.0), (30.0, 10.0)), Gains::default(), &mut acc);
        assert!(yaw > 30.0 && yaw < 32.0, "{yaw}");
        assert!(pitch > 0.0 && pitch < 10.0, "{pitch}");
        // Past 120 degrees the yaw integral is dropped.
        let mut acc = Integral { yaw: 5.0, pitch: 0.0 };
        aim_step(&input((0.0, 0.0), (150.0, 0.0)), Gains::default(), &mut acc);
        assert_eq!(acc.yaw, 0.0);
    }

    #[test]
    fn speed_and_height() {
        assert!((aim_speed(7.0, 0.5, 0.25, 3.0) - 7.0 * (0.65f64).exp().clamp(1.4, 3.0) as f32).abs() < 1e-3);
        assert!(aim_speed(7.0, 0.5, 0.25, 0.4) < aim_speed(7.0, 0.5, 0.25, 3.0));
        assert_eq!(aim_height(1.0, 2.0, 1.8, 0.2), 2.1);
        assert!((aim_height(71.62, 70.0, 1.95, 0.0) - (71.62 - 0.275)).abs() < 1e-9);
        assert!((aim_height(75.0, 70.0, 1.95, 0.0) - (71.95 - 0.275)).abs() < 1e-9);
    }

    #[test]
    fn miss_is_horizontal_blocks() {
        // Yaw 0 looks along +Z.
        assert!(aim_miss([0.0, 0.0, 0.0], 0.0, [0.0, 5.0, 3.0], 3.0) < 1e-9);
        assert!((aim_miss([0.0, 0.0, 0.0], 90.0, [0.0, 0.0, 3.0], 3.0) - 18f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn jitter_stays_in_bounds() {
        let mut rng = Rng::seeded(7);
        let mut j = AimJitter::new(-0.3, 0.25);
        for t in 0..500 {
            j.update(t * 20, &mut rng);
            assert!((-0.3..=0.25).contains(&j.current));
        }
    }
}

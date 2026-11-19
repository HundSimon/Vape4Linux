//! AimAssist (`module/combat/AimAssist.java` and `aimassist/`; spec `combat/AimAssist.md`).
//! Two engines selected by `Mode`: Simple (`AimAssistRotationSubModule`) and Adaptive
//! (`AimAssistTargetingSubModule`). The Java runs each on a 1 ms worker thread; here a fixed
//! 1 ms step accumulator runs inside the `frame` hook (at most 50 catch-up steps), and the
//! collected mouse units become one `Action::Rotate` per frame on the sensitivity grid.
//!
//! Adaptive replicates the Java literally: 1 kHz steps with `dt` pinned at 1/120 s.

use mod_api::{ClientHost, CrosshairTarget, EquipmentSlot, EntityRef, Host};

use crate::core::actions::Action;
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rng::Rng;
use crate::core::rotation::unit_deg;
use crate::core::social::Social;
use crate::core::targets::{self, Kind, Me, Target};
use crate::core::value::{BoolValue, FilterValue, ListValue, ModeValue, NumberValue, ValueRef};
use mod_api::MovementInputEvent;

static INFO: ModuleInfo = ModuleInfo {
    name: "AimAssist",
    category: Category::Combat,
    description: "Smoothly aims to closest valid target",
    default_key: None,
    visible_by_default: true,
    // -327674
    color: 0xFFFB_0006,
};

/// Worker steps per frame at most (a stutter does not loop for long).
const MAX_STEPS: u64 = 50;
/// Rotation claim priority: below KillAura and Scaffold, so they win.
const CLAIM_PRIORITY: i32 = -10;

// ---------------------------------------------------------------- shared maths

fn wrap180(a: f64) -> f64 {
    let mut a = a % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// `clamp` that tolerates `lo > hi`.
fn cl(x: f64, lo: f64, hi: f64) -> f64 {
    x.max(lo).min(hi)
}

fn lerp(f: f64, a: f64, b: f64) -> f64 {
    a + f * (b - a)
}

fn smooth_step(e0: f64, e1: f64, x: f64) -> f64 {
    let t = cl((x - e0) / (e1 - e0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Yaw of the bearing from `(x, z)` to `(tx, tz)` (`RotationUtil.C` without the wrapping).
fn bearing(x: f64, z: f64, tx: f64, tz: f64) -> f64 {
    (tz - z).atan2(tx - x).to_degrees() - 90.0
}

/// `RotationUtil.a`: whole degrees between the view yaw and the bearing to the target.
fn yaw_diff(x: f64, z: f64, yaw: f64, tx: f64, tz: f64) -> i32 {
    wrap180(bearing(x, z, tx, tz) - yaw).abs() as i32
}

/// Pitch that looks from `(x, y, z)` to the point (`desiredPitch`, positive looks down).
fn desired_pitch(x: f64, y: f64, z: f64, tx: f64, ty: f64, tz: f64) -> f64 {
    -(ty - y).atan2((tx - x).hypot(tz - z)).to_degrees()
}

/// Mouse counts of whole units; the remainder stays in `acc` (`trunc` toward zero).
fn take_steps(acc: &mut f64) -> f64 {
    let steps = acc.trunc();
    *acc -= steps;
    steps
}

/// Armour defence points of a worn item, from its id.
fn armor_points(id: &str) -> f64 {
    let path = id.rsplit(':').next().unwrap_or(id);
    let Some((material, piece)) = path.rsplit_once('_') else { return 0.0 };
    let table: [f64; 4] = match material {
        "leather" => [1.0, 3.0, 2.0, 1.0],
        "golden" | "gold" => [2.0, 5.0, 3.0, 1.0],
        "chainmail" => [2.0, 5.0, 4.0, 1.0],
        "iron" => [2.0, 6.0, 5.0, 2.0],
        "diamond" | "netherite" => [3.0, 8.0, 6.0, 3.0],
        "turtle" => [2.0, 0.0, 0.0, 0.0],
        _ => return 0.0,
    };
    match piece {
        "helmet" => table[0],
        "chestplate" => table[1],
        "leggings" => table[2],
        "boots" => table[3],
        _ => 0.0,
    }
}

// ---------------------------------------------------------------- Simple engine

/// What one Simple step reads.
struct SimpleIn {
    player: [f64; 3],
    yaw: f64,
    pitch: f64,
    /// Target position (x, feet y, z) after the Target area rule, before prediction.
    target: [f64; 3],
    dist: f64,
    /// `leftImpulse`: +1 left (A), -1 right (D).
    strafe: f64,
    horizontal_speed: f64,
    vertical_speed: f64,
    aim_vertically: bool,
    strafe_increase: bool,
}

#[derive(Default)]
struct Simple {
    h_acc: f64,
    v_acc: f64,
    hv: f64,
    hvb: f64,
    vv: f64,
    vvb: f64,
    last_angle_diff: f64,
    prev_target: [f64; 2],
    prev_on_left: bool,
    prev_above: bool,
    sample_counter: u32,
    swap_counter: u32,
    retarget_counter: u32,
    /// `pitchBoost` (used by the horizontal axis) and `yawBoost` (vertical axis).
    pitch_boost: f64,
    yaw_boost: f64,
    drift_timer: i32,
    random_offset: (i32, i32),
    drift: (f64, f64),
}

impl Simple {
    /// `resetRotationState`.
    fn reset(&mut self) {
        self.h_acc = 0.0;
        self.v_acc = 0.0;
        self.random_offset = (0, 0);
        self.drift = (0.0, 0.0);
    }

    fn update_buffers(&mut self) {
        self.swap_counter += 1;
        if self.swap_counter > 10 {
            self.vvb = self.vv;
            self.hv = self.hvb;
            self.hvb = 0.0;
            self.vv = 0.0;
            self.swap_counter = 0;
        }
    }

    fn update_drift(&mut self, rng: &mut Rng) {
        self.drift_timer += 1;
        if self.drift_timer >= 250 + rng.below(50) as i32 {
            self.drift_timer = rng.range(-100, -50) as i32;
            self.random_offset = (rng.range(-1, 2) as i32, rng.range(-1, 2) as i32);
        }
        let (mut hs, mut vs) = (f64::from(self.random_offset.0), f64::from(self.random_offset.1));
        if rng.below(10) < 2 {
            hs = 0.0;
        }
        if rng.below(10) < 2 {
            vs = 0.0;
        }
        if self.drift_timer < 0 {
            hs = 0.0;
            vs = 0.0;
        }
        if rng.below(20) == 1 {
            self.drift.0 += hs;
            self.drift.1 += vs;
        }
        if (self.h_acc > 0.0 && self.drift.0 < 0.0) || (self.h_acc < 0.0 && self.drift.0 > 0.0) {
            self.drift.0 = 0.0;
        }
    }

    fn queue_horizontal(&mut self, adj: f64, a: i32, speed: f64) {
        if adj == 0.0 {
            self.h_acc = 0.0;
            return;
        }
        let adj = adj * 5.0;
        let mut speed = speed;
        if a <= 10 {
            self.pitch_boost = speed;
        }
        if self.pitch_boost > 0.0 {
            speed -= self.pitch_boost / 3.0;
            self.pitch_boost -= f64::from(a) / 200.0;
        }
        self.h_acc += speed * adj;
    }

    fn queue_vertical(&mut self, adj: f64, diff: f64, speed: f64) {
        if adj == 0.0 {
            self.v_acc = 0.0;
            return;
        }
        let adj = adj * 5.0;
        let mut speed = speed;
        if diff.abs() <= 10.0 {
            self.yaw_boost = speed;
        }
        if self.yaw_boost > 0.0 {
            speed -= self.yaw_boost / 3.0;
            self.yaw_boost -= diff.abs() / 200.0;
        }
        self.v_acc += speed * adj;
    }

    /// `updateVelocityBuffers(); applyRotation()`.
    fn step(&mut self, i: &SimpleIn, rng: &mut Rng) {
        self.update_buffers();
        self.update_drift(rng);
        let [tx, ty, tz] = i.target;
        let mot = (tx - self.prev_target[0], tz - self.prev_target[1]);
        self.prev_target = [tx, tz];
        let (px, pz) = (tx + mot.0 * 1.7, tz + mot.1 * 1.7);
        let signed = wrap180(bearing(i.player[0], i.player[2], px, pz) - i.yaw);
        let h = signed.abs();
        let on_left = (signed as i32) < 0;
        let v_diff = f64::from(wrap180(i.pitch - desired_pitch(i.player[0], i.player[1], i.player[2], tx, ty, tz)) as i32);
        let pitch_down = v_diff < 0.0;
        let dead = v_diff.abs() - 10.0;

        let mut hf = 1.0 + rng.unit() * 2.0 + h / 50.0;
        let vf = 1.0 + rng.unit() * 2.0 + dead.abs() / 50.0;
        if (h - self.last_angle_diff).abs() > 6.0 {
            hf += h / 35.0;
        }
        hf += ((9.0 - i.dist) / 2.5 - 2.0).max(0.0);
        let strafe = i.strafe;
        let away = if on_left { strafe < 0.0 } else { strafe > 0.0 };
        if i.strafe_increase && away {
            hf *= 1.6;
        }
        if i.dist < 0.5 {
            hf /= 5.0;
        }
        let mut ha = hf / 90.0 * if on_left { -1.0 } else { 1.0 };
        let mut va = vf / 90.0 * if pitch_down { 1.0 } else { -1.0 };
        if h < 5.0 {
            ha = 0.0;
            self.hv *= 0.7;
            if if on_left { strafe > 0.0 } else { strafe < 0.0 } {
                self.hv *= 0.5;
            }
        }
        if on_left != self.prev_on_left {
            self.hv = -self.hv;
            self.hvb = -self.hvb;
            self.h_acc = 0.0;
        }
        if pitch_down != self.prev_above {
            self.vvb = -self.vvb;
            self.vv = -self.vv;
            self.v_acc = 0.0;
        }
        if dead < 5.0 {
            va = 0.0;
            self.vvb *= 0.7;
        }
        self.hvb += ha;
        self.vv += va;
        let (sh, sv) = (self.hv, self.vvb);
        if sh.abs() > 10.0 {
            self.hvb = 0.0;
            self.hv = 0.0;
            return;
        }
        let mut h_adj = sh * 0.15;
        if h <= 9.0 {
            h_adj /= 10.0 - h;
        }
        if h_adj.is_nan() {
            self.hvb = 0.0;
            self.hv = 0.0;
            return;
        }
        let a = yaw_diff(i.player[0], i.player[2], i.yaw, tx, tz);
        self.queue_horizontal(h_adj, a, i.horizontal_speed);
        if i.aim_vertically {
            let v_adj = sv * 0.15;
            if v_adj.is_nan() {
                self.vv = 0.0;
                self.vvb = 0.0;
                return;
            }
            self.queue_vertical(v_adj, v_diff, i.vertical_speed);
        }
        self.prev_above = pitch_down;
        self.prev_on_left = on_left;
        self.sample_counter += 1;
        if self.sample_counter > 10 {
            self.last_angle_diff = h;
            self.sample_counter = 0;
        }
    }

    /// Per frame: whole mouse units `(yaw_steps, pitch_steps)` (positive pitch looks down).
    fn take_frame(&mut self) -> (f64, f64) {
        self.h_acc += self.drift.0;
        self.v_acc += self.drift.1;
        let out = (take_steps(&mut self.h_acc), take_steps(&mut self.v_acc));
        self.drift = (0.0, 0.0);
        out
    }
}

// ---------------------------------------------------------------- Adaptive engine

struct AdaptiveIn {
    player: [f64; 3],
    eye_y: f64,
    on_ground: bool,
    player_motion: [f64; 3],
    yaw: f64,
    pitch: f64,
    target_pos: [f64; 3],
    bbox: [[f64; 3]; 2],
    target_motion: [f64; 3],
    dist: f64,
    strafe: f64,
    /// Seconds since the engine was reset.
    t: f64,
    now_ms: u64,
    closest: bool,
    h_speed: f64,
    v_speed: f64,
    aim_vertically: bool,
    strafe_increase: bool,
    /// Degrees per mouse unit.
    unit: f64,
}

#[derive(Default)]
struct Adaptive {
    initialized: bool,
    aim_init: bool,
    pred_init: bool,
    prev_closest: [f64; 3],
    aim: [f64; 3],
    lead_v: [f64; 3],
    air_factor: f64,
    vertical_velocity: f64,
    last_eye_y: f64,
    last_ground_eye_y: f64,
    overshoot: f64,
    aim_strength: f64,
    last_target: (f64, f64),
    last_player: (f64, f64),
    last_diff: (f64, f64),
    accel: (f64, f64),
    bias: (f64, f64),
    velocity: (f64, f64),
    flick: (f64, f64),
    last_sign: (f64, f64),
    pending: (f64, f64),
    drift_target: f64,
    drift_pos: f64,
    drift_vel: f64,
    drift_noise: f64,
    drift_next: u64,
    noise_start: u64,
}

/// The Java clamps `dt` to at least 1/120 s and steps every ~1 ms, so `dt` is always this.
const ADAPTIVE_DT: f64 = 1.0 / 120.0;

impl Adaptive {
    fn reset(&mut self, now: u64) {
        *self = Self::default();
        self.noise_start = now;
    }

    fn resolve_aim(&mut self, i: &AdaptiveIn) -> [f64; 3] {
        let (min_y, max_y) = (i.bbox[0][1], i.bbox[1][1]);
        let center_y = min_y + (max_y - min_y) * 0.65;
        let air_off = self.air_factor.min(0.85);
        let eye_off = 0.1 + air_off;
        let eye_aligned = cl(i.eye_y - eye_off, min_y + 0.01, max_y - 0.01);
        let blend = cl(air_off / 0.55, 0.0, 1.0);
        let t_y = cl(eye_aligned + (center_y - eye_aligned) * blend, min_y + 0.01, max_y - 0.01);
        if !i.closest {
            return [i.target_pos[0], t_y, i.target_pos[2]];
        }
        let from = [i.player[0], i.eye_y, i.player[2]];
        let mut p = [0.0; 3];
        for k in 0..3 {
            p[k] = from[k].clamp(i.bbox[0][k].min(i.bbox[1][k]), i.bbox[0][k].max(i.bbox[1][k]));
        }
        let mut cy = cl(p[1] - eye_off, min_y + 0.01, max_y - 0.01);
        cy += (center_y - cy) * blend;
        p[1] = cl(cy, min_y + 0.01, max_y - 0.01);
        if self.pred_init {
            for k in 0..3 {
                p[k] = self.prev_closest[k] + (p[k] - self.prev_closest[k]) * 0.35;
            }
        }
        self.pred_init = true;
        self.prev_closest = p;
        p
    }

    /// Slow pitch wander, added to the pitch rate every step (`computePitchDrift`).
    fn pitch_drift(&mut self, i: &AdaptiveIn, rng: &mut Rng, dt: f64) -> f64 {
        let s = 0.65 + 0.35 * self.aim_strength;
        if self.drift_next == 0 || i.now_ms >= self.drift_next {
            let amp = lerp(s, 0.05, 0.15);
            let corr = if i.pitch > 22.0 {
                -0.18
            } else if i.pitch < -22.0 {
                0.18
            } else {
                0.0
            };
            self.drift_target = cl((rng.unit() * 2.0 - 1.0) * amp + corr, -0.5, 0.5);
            self.drift_next = i.now_ms + 300 + rng.below(420) as u64;
        }
        let spring = lerp(s, 2.0, 5.0);
        let damp = 0.04f64.powf(dt);
        self.drift_vel += (self.drift_target - self.drift_pos) * spring * dt;
        self.drift_vel *= damp;
        self.drift_pos += self.drift_vel * dt;
        let lim = lerp(s, 0.45, 0.8);
        if self.drift_pos > lim {
            self.drift_pos = lim;
            self.drift_vel = self.drift_vel.min(0.0);
        } else if self.drift_pos < -lim {
            self.drift_pos = -lim;
            self.drift_vel = self.drift_vel.max(0.0);
        }
        self.drift_noise += ((rng.unit() * 2.0 - 1.0) - self.drift_noise) * cl(dt * 5.0, 0.02, 0.18);
        let t = i.t;
        let noise = 0.35 * (8.7 * t + 0.4).sin()
            + 0.22 * (13.1 * t + 2.2).sin()
            + 0.12 * (19.6 * t + 1.1).sin()
            + self.drift_noise * 0.3;
        let out = self.drift_vel * 0.25 - self.drift_pos * lerp(s, 1.4, 3.0) + noise * lerp(s, 0.35, 0.9);
        let limit = lerp(s, 0.25, 0.55) * (1.0 - 0.85 * smooth_step(72.0, 88.0, i.pitch.abs()));
        cl(out, -limit, limit)
    }

    fn step(&mut self, i: &AdaptiveIn, rng: &mut Rng) {
        self.step_dt(i, rng, ADAPTIVE_DT);
    }

    fn step_dt(&mut self, i: &AdaptiveIn, rng: &mut Rng, dt: f64) {
        // 1. aim point
        let resolved = self.resolve_aim(i);

        // 2. smoothing and lead
        let tm = i.target_motion;
        let rm = [tm[0] - i.player_motion[0], tm[1] - i.player_motion[1], tm[2] - i.player_motion[2]];
        let lead = [tm[0] + rm[0] * 0.08, tm[1] + rm[1] * 0.1, tm[2] + rm[2] * 0.08];
        if !self.aim_init {
            self.aim = resolved;
            self.lead_v = lead;
            self.aim_init = true;
        }
        let target_hs = tm[0].hypot(tm[2]);
        let rel_hs = rm[0].hypot(rm[2]);
        let dist = i.dist;
        let aim_sm = cl((if i.closest { 0.30 } else { 0.28 }) + (rel_hs * 0.5).min(0.35), 0.08, 0.75);
        let lead_sm = cl(0.18 + ((target_hs + rel_hs * 0.25) * 0.72).min(0.42), 0.12, 0.68);
        let frame_scale = cl(dt * 60.0, 0.45, 2.4);
        let aim_blend = 1.0 - (1.0 - aim_sm).powf(frame_scale);
        let lead_blend = 1.0 - (1.0 - lead_sm).powf(frame_scale);
        for k in 0..3 {
            self.aim[k] += (resolved[k] - self.aim[k]) * aim_blend;
            self.lead_v[k] += (lead[k] - self.lead_v[k]) * lead_blend;
        }
        if (resolved[0] - self.aim[0]).hypot(resolved[2] - self.aim[2]) > 0.3 + target_hs * 1.3 + rel_hs * 0.4 {
            self.aim = resolved;
            self.lead_v = lead;
        }
        // `leadAmount` only shapes the vertical lead below.
        let mut lead_amount = cl(0.35 + dist * 0.045 + target_hs * 0.95 + (rel_hs * 0.12).min(0.18), 0.1, 1.05);
        lead_amount *= 0.3 + 0.7 * cl((dist - 0.8) / 2.5, 0.0, 1.0);
        lead_amount = lead_amount.max(0.05);

        // 3. player air state
        let eye_y = i.eye_y;
        let measured = if self.initialized && self.last_eye_y != 0.0 { (eye_y - self.last_eye_y) / dt } else { 0.0 };
        self.vertical_velocity += (measured - self.vertical_velocity) * 0.65;
        self.last_eye_y = eye_y;
        if i.on_ground {
            self.last_ground_eye_y = eye_y;
            self.air_factor *= 0.35;
        } else {
            if self.last_ground_eye_y == 0.0 {
                self.last_ground_eye_y = eye_y;
            }
            let h = (eye_y - self.last_ground_eye_y).max(0.0);
            self.air_factor = (self.air_factor * 0.92)
                .max((self.vertical_velocity.max(0.0) * 0.34).min(0.7).max((h * 0.58).min(0.82)));
        }

        // 4. vertical lead and angles
        let v_off = cl((self.aim[1] - eye_y).abs() / 0.7, 0.0, 1.0);
        let mut v_lead = self.lead_v[1] * lead_amount.min(0.7 + dist * 0.04) * (0.28 + 0.52 * v_off);
        let lim = 0.16 + dist * 0.055;
        v_lead = cl(v_lead, -lim, lim);
        let adj = [self.aim[0], self.aim[1] + v_lead, self.aim[2]];
        let dx = adj[0] - i.player[0];
        let dz = adj[2] - i.player[2];
        let dy = adj[1] - eye_y;
        let hd = dx.hypot(dz);
        let mut target_yaw = dz.atan2(dx).to_degrees() - 90.0;
        let mut target_pitch = -dy.atan2(hd.max(1e-4)).to_degrees();

        // 5. target-rate limiting
        if self.initialized {
            let yaw_chg = wrap180(target_yaw - self.last_target.0).abs();
            let pit_chg = wrap180(target_pitch - self.last_target.1).abs();
            let thr = if i.closest { 20.0 } else { 12.0 };
            let abrupt = cl((yaw_chg.max(pit_chg) - thr) / 50.0, 0.0, 1.0);
            self.overshoot = self.overshoot.max(abrupt);
            if abrupt > 0.3 {
                self.aim_strength *= 0.3;
                self.aim = resolved;
                self.lead_v = lead;
            }
            let yaw_scale = 1.0 + (yaw_chg / 60.0).min(2.0);
            let pit_scale = 1.0 + (pit_chg / 60.0).min(2.0);
            let mut max_yaw = (120.0 + rel_hs * 700.0) * yaw_scale;
            let mut max_pit = (95.0 + self.lead_v[1].abs() * 550.0) * pit_scale;
            let view_diff = wrap180(target_yaw - i.yaw).abs();
            let wide = smooth_step(10.0, 35.0, view_diff);
            max_yaw = cl(max_yaw * (1.0 + wide * 1.5), 90.0, 1080.0);
            max_pit = cl(max_pit, 70.0, 500.0);
            let yaw_step = cl(wrap180(target_yaw - self.last_target.0), -max_yaw * dt, max_yaw * dt);
            let pit_step = cl(wrap180(target_pitch - self.last_target.1), -max_pit * dt, max_pit * dt);
            target_yaw = self.last_target.0 + yaw_step;
            target_pitch = self.last_target.1 + pit_step;
        }
        self.overshoot *= 0.02f64.powf(dt);
        if self.overshoot < 0.01 {
            self.overshoot = 0.0;
        }
        let overshoot_mul = 1.0 + 3.0 * self.overshoot;

        // 6. errors and aim strength
        let (player_yaw, player_pitch) = (i.yaw, i.pitch);
        let yaw_err = wrap180(target_yaw - player_yaw);
        let pit_err = if i.aim_vertically { wrap180(target_pitch - player_pitch) } else { 0.0 };
        let (ay, ap) = (yaw_err.abs(), pit_err.abs());
        let comb = ay.hypot(ap);
        let mut desired = 1.0 - smooth_step(1.5, 8.0, comb);
        if self.initialized {
            let closing = -(ay - self.last_diff.0.abs()) / dt;
            desired = cl(desired + cl(closing / 20.0, -0.3, 0.3), 0.0, 1.0);
        }
        let blend = if desired > self.aim_strength { cl(dt * 3.0, 0.01, 0.25) } else { cl(dt * 20.0, 0.05, 0.8) };
        self.aim_strength += (desired - self.aim_strength) * blend;
        let cs = self.aim_strength;

        // 7. target rates
        let (mut s_ty, mut s_tp) = (0.0, 0.0);
        let (mut player_yaw_rate, mut player_pit_rate) = (0.0, 0.0);
        if self.initialized {
            let target_yaw_rate = wrap180(target_yaw - self.last_target.0) / dt;
            let target_pit_rate = wrap180(target_pitch - self.last_target.1) / dt;
            player_yaw_rate = wrap180(player_yaw - self.last_player.0) / dt;
            player_pit_rate = wrap180(player_pitch - self.last_player.1) / dt;
            let ab = cl(dt * 12.0, 0.05, 0.45);
            self.accel.0 += (target_yaw_rate - self.accel.0) * ab;
            self.accel.1 += (target_pit_rate - self.accel.1) * ab;
            s_ty = self.accel.0;
            s_tp = self.accel.1;
        }

        // 8. speed factors and bias
        let hs = i.h_speed * 0.75;
        let vs = i.v_speed * 0.75;
        let hsf = cl((hs - 10.0) / 90.0, 0.0, 1.0);
        let vsf = cl((vs - 10.0) / 90.0, 0.0, 1.0);
        if sign(yaw_err) != sign(self.last_diff.0) && yaw_err.abs() > 0.1 && self.last_diff.0.abs() > 0.1 {
            self.bias.0 *= 0.3;
        }
        if sign(pit_err) != sign(self.last_diff.1) && pit_err.abs() > 0.1 && self.last_diff.1.abs() > 0.1 {
            self.bias.1 *= 0.3;
        }
        self.bias.0 += yaw_err * dt * cs * cs * (1.0 - hsf);
        self.bias.1 += pit_err * dt * cs * cs * (1.0 - vsf);
        let ret = 1.0 - (1.0 - cs) * cl(dt * 5.0, 0.0, 0.5);
        self.bias.0 *= ret;
        self.bias.1 *= ret;
        let yb = 15.0 * (1.0 - hsf * 0.9);
        let pb = 10.0 * (1.0 - vsf * 0.9);
        self.bias.0 = cl(self.bias.0, -yb, yb);
        self.bias.1 = cl(self.bias.1, -pb, pb);
        let (yaw_err_vel, pit_err_vel) = if self.initialized {
            ((yaw_err - self.last_diff.0) / dt, (pit_err - self.last_diff.1) / dt)
        } else {
            (0.0, 0.0)
        };
        self.velocity.0 = self.velocity.0 * 0.85 + yaw_err_vel * 0.15;
        self.velocity.1 = self.velocity.1 * 0.85 + pit_err_vel * 0.15;

        // 9. flicks
        let ft = if i.closest { 1.5 } else { 0.5 };
        let yaw_sign = sign(yaw_err);
        self.flick.0 = if yaw_sign != self.last_sign.0 && yaw_err.abs() > ft {
            (self.flick.0 + 1.0).min(8.0)
        } else {
            (self.flick.0 - dt * 3.0).max(0.0)
        };
        self.last_sign.0 = yaw_sign;
        let pit_sign = sign(pit_err);
        self.flick.1 = if pit_sign != self.last_sign.1 && pit_err.abs() > ft {
            (self.flick.1 + 1.0).min(8.0)
        } else {
            (self.flick.1 - dt * 3.0).max(0.0)
        };
        self.last_sign.1 = pit_sign;
        let yf = cl(self.flick.0 / 5.0, 0.0, 1.0);
        let pf = cl(self.flick.1 / 5.0, 0.0, 1.0);

        // 10. gains
        let lh = hs.min(10.0);
        let lv = vs.min(10.0);
        let hg = ((lh - 1.0) / 9.0).powi(2);
        let vg = ((lv - 1.0) / 9.0).powi(2);
        let h_scale = 0.15 + 0.85 * cl(hg, 0.0, 1.0);
        let v_scale = 0.15 + 0.85 * cl(vg, 0.0, 1.0);
        let mut yaw_err_gain = lerp(cs, 8.0, 2.5 + lh * 0.15) * h_scale;
        let mut pit_err_gain = lerp(cs, 7.0, 2.2 + lv * 0.13) * v_scale;
        let yaw_bias_gain = lerp(cs, 0.15, 0.8 + lh * 0.04) * h_scale;
        let pit_bias_gain = lerp(cs, 0.12, 0.65 + lv * 0.035) * v_scale;
        let mut yaw_vel_gain = lerp(cs, 0.08, 0.25) * h_scale;
        let mut pit_vel_gain = lerp(cs, 0.06, 0.2) * v_scale;
        let t_yaw_gain = (0.85 + lh * 0.015) * h_scale;
        let t_pit_gain = (0.82 + lv * 0.013) * v_scale;
        let yaw_comp = lerp(cs, 0.1, 0.3);
        let pit_comp = lerp(cs, 0.08, 0.25);
        yaw_err_gain *= 1.0 - 0.6 * yf;
        yaw_vel_gain *= 1.0 + 2.0 * yf;
        pit_err_gain *= 1.0 - 0.6 * pf;
        pit_vel_gain *= 1.0 + 2.0 * pf;

        // 11. rates in degrees per second
        let mut yaw_rate = yaw_err_gain * yaw_err + yaw_bias_gain * self.bias.0 + yaw_vel_gain * self.velocity.0
            + t_yaw_gain * s_ty
            - yaw_comp * player_yaw_rate;
        let mut pit_rate = if i.aim_vertically {
            pit_err_gain * pit_err + pit_bias_gain * self.bias.1 + pit_vel_gain * self.velocity.1 + t_pit_gain * s_tp
                - pit_comp * player_pit_rate
        } else {
            self.bias.1 = 0.0;
            self.velocity.1 = 0.0;
            0.0
        };
        pit_rate += self.pitch_drift(i, rng, dt);
        let strafe = i.strafe;
        if i.strafe_increase && strafe.abs() > 0.01 && (if yaw_err > 0.0 { strafe < 0.0 } else { strafe > 0.0 }) {
            yaw_rate *= 1.15;
        }
        let wide_yaw = smooth_step(8.0, 40.0, ay);
        let wide_mul = 1.0 + wide_yaw * 2.5;
        let yaw_base = (22.0 + lh * 15.0) * h_scale * overshoot_mul * wide_mul;
        let pit_base = (18.0 + lv * 13.0) * v_scale * overshoot_mul;
        let yaw_mot = (s_ty.abs() * 0.4 + 18.0) * (0.35 + h_scale * 0.65) * wide_mul;
        let pit_mot = (s_tp.abs() * 0.38 + 14.0) * (0.35 + v_scale * 0.65);
        let max_yaw = (400.0 * overshoot_mul * wide_mul).min(yaw_base.max(yaw_mot));
        let max_pit = (300.0 * overshoot_mul).min(pit_base.max(pit_mot));
        yaw_rate = cl(yaw_rate, -max_yaw, max_yaw);
        pit_rate = cl(pit_rate, -max_pit, max_pit);
        let dist_scale = smooth_step(0.5, 3.0, dist);
        let w_base = lerp(wide_yaw, 0.15, 0.65);
        yaw_rate *= lerp(cs, w_base + (1.0 - w_base) * dist_scale, 0.4 + 0.6 * dist_scale);
        pit_rate *= lerp(cs, 0.2 + 0.8 * dist_scale, 0.45 + 0.55 * dist_scale);

        // 12. noise
        let t = i.t;
        let hi_yaw = 0.4 * (62.83 * t).sin() + 0.25 * (47.12 * t).sin() + 0.15 * (78.54 * t).sin();
        let hi_pitch = 0.35 * (56.55 * t + 1.3).sin() + 0.2 * (43.98 * t + 0.7).sin() + 0.12 * (72.26 * t + 2.1).sin();
        let mid_yaw = 0.8 * (12.57 * t).sin() + 0.5 * (7.85 * t).sin();
        let mid_pitch = 0.6 * (10.47 * t + 0.9).sin() + 0.4 * (5.65 * t + 1.8).sin();
        let lo_yaw = 0.3 * (1.26 * t).sin();
        let lo_pitch = 0.2 * (0.94 * t + 0.5).sin();
        let ns = 0.15 + 0.85 * cs;
        let sp = 0.5 + 0.5 * (1.0 - hg);
        yaw_rate += (hi_yaw + mid_yaw + lo_yaw) * ns * sp * 1.5;
        if i.aim_vertically {
            pit_rate += (hi_pitch + mid_pitch + lo_pitch) * ns * sp;
        }

        // 14. mouse counts (13 is `pitch_drift` above)
        let (yaw_delta, pit_delta) = (yaw_rate * dt, pit_rate * dt);
        if i.unit > 1e-5 {
            let (yaw_u, pit_u) = (yaw_delta / i.unit, pit_delta / i.unit);
            // `hsf` and `vsf` are 0 for every value the GUI allows (speed <= 10): no blending.
            self.pending.0 += yaw_u;
            self.pending.1 += pit_u;
        }
        self.initialized = true;
        self.last_diff = (yaw_err, pit_err);
        self.last_target = (target_yaw, target_pitch);
        self.last_player = (player_yaw, player_pitch);
    }

    /// Per frame: whole mouse units `(yaw_steps, pitch_steps)`.
    fn take_frame(&mut self) -> (f64, f64) {
        (take_steps(&mut self.pending.0), take_steps(&mut self.pending.1))
    }
}

// ---------------------------------------------------------------- module

/// One frame's reads, shared by every worker step of the frame.
struct Env {
    me: Me,
    sens: f32,
    targets: Vec<Target>,
}

pub struct AimAssist {
    dbg: String,
    mode: ModeValue,
    target_filter: FilterValue,
    require_mouse_down: BoolValue,
    strafe_increase: BoolValue,
    check_block_break: BoolValue,
    break_whitelist: BoolValue,
    break_items: ListValue,
    aim_vertically: BoolValue,
    vertical_speed: NumberValue,
    horizontal_speed: NumberValue,
    max_angle: NumberValue,
    distance: NumberValue,
    limit_items: BoolValue,
    allowed_items: ListValue,
    target_area: ModeValue,
    target_mode: ModeValue,

    simple: Simple,
    adaptive: Adaptive,
    target: Option<EntityRef>,
    block_break_cooldown: i32,
    /// `leftImpulse`, from the last `movement_input`.
    strafe: f64,
    last_ms: Option<u64>,
}

impl Default for AimAssist {
    fn default() -> Self {
        Self {
            dbg: String::new(),
            mode: ModeValue::new("Mode", "Mode", &["Simple", "Adaptive"], 0),
            target_filter: FilterValue::new("Target Settings AimAssist"),
            require_mouse_down: BoolValue::new("Require mouse down", "Require mouse down", true),
            strafe_increase: BoolValue::new("Strafe increase", "Strafe increase", false),
            check_block_break: BoolValue::new("Check block break", "Check block break", false),
            break_whitelist: BoolValue::new(
                "Check block break-Break blocks whitelist",
                "Break blocks whitelist",
                false,
            ),
            break_items: ListValue::new(
                "Check block break-Break blocks whitelist-aimassist-blockbreak-items",
                "Items",
                &["pickaxes", "shovels"],
            ),
            aim_vertically: BoolValue::new("Aim vertically", "Aim vertically", false),
            vertical_speed: NumberValue::new("Aim vertically-Vertical speed", "Vertical speed", 5.0, 1.0, 10.0, 0.1),
            horizontal_speed: NumberValue::new("Horizontal speed", "Horizontal speed", 5.0, 1.0, 10.0, 0.1),
            max_angle: NumberValue::new("Max angle", "Max angle", 180.0, 1.0, 360.0, 1.0),
            distance: NumberValue::new("Distance", "Distance", 5.0, 1.0, 8.0, 0.1),
            limit_items: BoolValue::new("Limit to items", "Limit to items", false),
            allowed_items: ListValue::new("Limit to items-aimassist-alloweditems", "Allowed Items", &["swords"]),
            target_area: ModeValue::new("Target area", "Target area", &["Center", "Closest"], 0),
            target_mode: ModeValue::new(
                "Target mode",
                "Target mode",
                &["Yaw", "Distance", "Armor", "Threat", "Health"],
                0,
            ),
            simple: Simple::default(),
            adaptive: Adaptive::default(),
            target: None,
            block_break_cooldown: 0,
            strafe: 0.0,
            last_ms: None,
        }
    }
}

impl AimAssist {
    fn adaptive_mode(&self) -> bool {
        self.mode.is("Adaptive")
    }

    fn reset_engine(&mut self, now: u64) {
        self.simple.reset();
        if self.adaptive_mode() {
            self.adaptive.reset(now);
        }
    }

    fn clear(&mut self, now: u64) {
        self.target = None;
        self.simple = Simple::default();
        self.adaptive.reset(now);
        self.block_break_cooldown = 0;
        self.last_ms = None;
    }

    fn has_required_item(&self, host: &dyn ClientHost, me: &Me) -> bool {
        !self.limit_items.get() || items::held_matches(&self.allowed_items, host, me, false)
    }

    /// `canAim`, once per worker step.
    fn can_aim(&mut self, host: &dyn ClientHost, me: &Me, cx: &Cx) -> bool {
        if cx.claims.movement_input.is_locked_for(INFO.name) {
            return false;
        }
        let mut check = self.check_block_break.get();
        if check && self.break_whitelist.get() {
            check = items::held_matches(&self.break_items, host, me, false);
        }
        if check {
            if matches!(host.crosshair_target(), Some(CrosshairTarget::Block { .. })) {
                self.block_break_cooldown = 250;
                return false;
            }
            if self.block_break_cooldown > 0 {
                self.block_break_cooldown -= 1;
            }
            if self.block_break_cooldown > 0 {
                return false;
            }
        }
        self.has_required_item(host, me)
    }

    fn is_valid(&self, host: &dyn ClientHost, env: &Env, social: &Social, t: &Target) -> bool {
        let me = &env.me;
        if t.entity == me.entity || t.health <= 0.0 {
            return false;
        }
        if t.distance >= f64::from(self.distance.get() as i32) {
            return false;
        }
        let a = yaw_diff(me.pos[0], me.pos[2], f64::from(me.rotation.0), t.pos[0], t.pos[2]);
        if a > self.max_angle.get() as i32 / 2 {
            return false;
        }
        let h: &dyn Host = host;
        if me.entity.vehicle(h) == Some(t.entity) {
            return false;
        }
        if !self.has_required_item(host, me) {
            return false;
        }
        targets::is_valid(&self.target_filter, t, me, host, social)
    }

    fn armor_score(host: &dyn ClientHost, t: &Target) -> f64 {
        let h: &dyn Host = host;
        [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet]
            .into_iter()
            .filter_map(|s| t.living.and_then(|l| l.equipment(h, s)))
            .map(|stack| armor_points(&stack.item().id(h)))
            .sum()
    }

    /// `findBestTarget`.
    fn find_best(&self, host: &dyn ClientHost, env: &Env, social: &Social) -> Option<EntityRef> {
        let me = &env.me;
        let yaw = f64::from(me.rotation.0);
        let mode = self.target_mode.get();
        let key = |t: &Target| -> f64 {
            match mode {
                "Yaw" => f64::from(yaw_diff(me.pos[0], me.pos[2], yaw, t.pos[0], t.pos[2])),
                "Health" => f64::from(t.health),
                "Armor" | "Threat" if t.kind == Kind::Player => Self::armor_score(host, t),
                _ => t.distance,
            }
        };
        env.targets
            .iter()
            .filter(|t| self.is_valid(host, env, social, t))
            .min_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal))
            .map(|t| t.entity)
    }

    fn find<'e>(env: &'e Env, e: EntityRef) -> Option<&'e Target> {
        env.targets.iter().find(|t| t.entity == e)
    }

    /// The Simple engine's target position after the Target area rule.
    fn simple_target(&self, t: &Target, env: &Env, cx: &Cx) -> [f64; 3] {
        if !self.target_area.is("Closest") {
            return [t.pos[0], t.pos[1], t.pos[2]];
        }
        let me = &env.me;
        let [lo, hi] = t.bbox;
        let mut cx_ = me.pos[0].clamp(lo[0], hi[0]);
        let mut cz = me.pos[2].clamp(lo[2], hi[2]);
        if cx_ == me.pos[0] {
            cx_ += 0.01;
        }
        if cz == me.pos[2] {
            cz += 0.01;
        }
        // Aim where the target is drawn this frame.
        let at = cx.positions.lerp(t.entity, t.pos, cx.partial);
        [cx_ + at[0] - t.pos[0], at[1], cz + at[2] - t.pos[2]]
    }

    /// One worker step (`tick()`).
    fn tick(&mut self, host: &dyn ClientHost, env: &Env, cx: &mut Cx) {
        let now = cx.now;
        let adaptive = self.adaptive_mode();
        let req = self.require_mouse_down.get();
        if !self.can_aim(host, &env.me, cx) {
            self.reset_engine(now);
            if adaptive {
                self.target = None;
            }
            return;
        }
        if req && !cx.mouse[0] {
            self.target = None;
            self.reset_engine(now);
            return;
        }
        if let Some(e) = self.target {
            let gone = Self::find(env, e).is_none_or(|t| t.health <= 0.0 || t.distance > self.distance.get());
            if gone {
                self.reset_engine(now);
                self.target = None;
            }
        }
        let down = cx.mouse[0];
        if (req && down && self.target.is_none()) || !req {
            if !req {
                self.simple.retarget_counter += 1;
            }
            let counter = self.simple.retarget_counter;
            let need = if req {
                true
            } else if adaptive {
                counter > 700 || self.target.is_none()
            } else {
                counter > 700
                    || self.target.is_none()
                    || self.target.and_then(|e| Self::find(env, e)).is_none_or(|t| !self.is_valid(host, env, cx.social, t))
            };
            if need {
                let candidate = self.find_best(host, env, cx.social);
                if adaptive && (self.target.is_none() || self.target != candidate) {
                    self.adaptive.reset(now);
                }
                self.target = candidate;
                if !req {
                    self.simple.retarget_counter = 0;
                }
            }
        }
        let Some(t) = self.target.and_then(|e| Self::find(env, e)) else {
            if adaptive {
                self.target = None;
            }
            self.reset_engine(now);
            return;
        };
        self.aim_step(t, env, cx);
    }

    fn aim_step(&mut self, t: &Target, env: &Env, cx: &mut Cx) {
        let me = &env.me;
        let h_speed = self.horizontal_speed.get();
        let v_speed = self.vertical_speed.get();
        let aim_vertically = self.aim_vertically.get();
        let strafe_increase = self.strafe_increase.get();
        if self.adaptive_mode() {
            let (old, cur) = cx.positions.pair(t.entity).unwrap_or((t.pos, t.pos));
            let input = AdaptiveIn {
                player: me.pos,
                eye_y: me.eye[1],
                on_ground: me.on_ground,
                player_motion: me.velocity,
                yaw: f64::from(me.rotation.0),
                pitch: f64::from(me.rotation.1),
                target_pos: t.pos,
                bbox: t.bbox,
                target_motion: [cur[0] - old[0], cur[1] - old[1], cur[2] - old[2]],
                dist: t.distance,
                strafe: self.strafe,
                t: cx.now.saturating_sub(self.adaptive.noise_start) as f64 / 1000.0,
                now_ms: cx.now,
                closest: self.target_area.is("Closest"),
                h_speed,
                v_speed,
                aim_vertically,
                strafe_increase,
                unit: f64::from(unit_deg(env.sens)),
            };
            self.adaptive.step(&input, cx.rng);
        } else {
            let input = SimpleIn {
                player: me.pos,
                yaw: f64::from(me.rotation.0),
                pitch: f64::from(me.rotation.1),
                target: self.simple_target(t, env, cx),
                dist: t.distance,
                strafe: self.strafe,
                horizontal_speed: h_speed,
                vertical_speed: v_speed,
                aim_vertically,
                strafe_increase,
            };
            self.simple.step(&input, cx.rng);
        }
    }
}

impl Module for AimAssist {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.mode),
            ValueRef::Filter(&mut self.target_filter),
            ValueRef::Bool(&mut self.require_mouse_down),
            ValueRef::Bool(&mut self.strafe_increase),
            ValueRef::Bool(&mut self.check_block_break),
            ValueRef::Bool(&mut self.break_whitelist),
            ValueRef::List(&mut self.break_items),
            ValueRef::Bool(&mut self.aim_vertically),
            ValueRef::Number(&mut self.vertical_speed),
            ValueRef::Number(&mut self.horizontal_speed),
            ValueRef::Number(&mut self.max_angle),
            ValueRef::Number(&mut self.distance),
            ValueRef::Bool(&mut self.limit_items),
            ValueRef::List(&mut self.allowed_items),
            ValueRef::Mode(&mut self.target_area),
            ValueRef::Mode(&mut self.target_mode),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            "Check block break-Break blocks whitelist" => self.check_block_break.get(),
            "Check block break-Break blocks whitelist-aimassist-blockbreak-items" => {
                self.check_block_break.get() && self.break_whitelist.get()
            }
            "Aim vertically-Vertical speed" => self.aim_vertically.get(),
            "Limit to items-aimassist-alloweditems" => self.limit_items.get(),
            _ => true,
        }
    }

    fn detailed_suffix(&self) -> Option<String> {
        Some(format!("{:.0}", self.horizontal_speed.get()))
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.clear(cx.now);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.clear(cx.now);
    }

    fn debug(&self) -> String {
        self.dbg.clone()
    }

    fn movement_input(&mut self, _: &dyn ClientHost, event: &mut MovementInputEvent) {
        self.strafe = f64::from(event.strafe);
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let now = cx.now;
        let elapsed = self.last_ms.map_or(0, |l| now.saturating_sub(l));
        self.last_ms = Some(now);
        cx.claims.rotation.set_priority(INFO.name, CLAIM_PRIORITY);

        let me = if host.playing() { Me::read(host) } else { None };
        let Some(me) = me else {
            self.target = None;
            self.reset_engine(now);
            cx.claims.rotation.release(INFO.name);
            return;
        };
        let env = Env {
            sens: host.input_options().sensitivity,
            targets: targets::scan(host, &me, self.distance.get() + 1.0),
            me,
        };
        for _ in 0..elapsed.min(MAX_STEPS) {
            self.tick(host, &env, cx);
        }
        self.dbg = format!(
            "elapsed={elapsed} targets={} valid={} target={:?} mouse0={} can_aim_item={} sens={:.2}",
            env.targets.len(),
            env.targets.iter().filter(|t| self.is_valid(host, &env, cx.social, t)).count(),
            self.target.is_some(),
            cx.mouse[0],
            self.has_required_item(host, &env.me),
            env.sens
        );

        // The aim only runs while a target is held: a claim another module owns wins.
        if self.target.is_none() {
            cx.claims.rotation.release(INFO.name);
            return;
        }
        if !cx.claims.rotation.acquire(INFO.name) {
            return;
        }
        let (yaw_steps, pitch_steps) = if self.adaptive_mode() { self.adaptive.take_frame() } else { self.simple.take_frame() };
        if yaw_steps != 0.0 || pitch_steps != 0.0 {
            let unit = unit_deg(env.sens);
            let (yaw, pitch) = env.me.rotation;
            cx.actions.push(Action::Rotate {
                yaw: yaw + yaw_steps as f32 * unit,
                pitch: (pitch + pitch_steps as f32 * unit).clamp(-90.0, 90.0),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles() {
        assert!((wrap180(190.0) + 170.0).abs() < 1e-9);
        // Facing +Z is yaw 0; a target at +X needs yaw -90.
        assert!(bearing(0.0, 0.0, 0.0, 5.0).abs() < 1e-9);
        assert!((bearing(0.0, 0.0, 5.0, 0.0) + 90.0).abs() < 1e-9);
        assert_eq!(yaw_diff(0.0, 0.0, 0.0, 0.0, 5.0), 0);
        assert_eq!(yaw_diff(0.0, 0.0, 0.0, 5.0, 0.0), 90);
        assert!((desired_pitch(0.0, 0.0, 0.0, 0.0, -1.0, 1.0) - 45.0).abs() < 1e-9, "below is positive");
        let mut acc = -2.7;
        assert_eq!(take_steps(&mut acc), -2.0);
        assert!((acc + 0.7).abs() < 1e-12);
        assert!((smooth_step(0.0, 1.0, 0.5) - 0.5).abs() < 1e-12);
        assert_eq!(armor_points("minecraft:diamond_chestplate"), 8.0);
        assert_eq!(armor_points("minecraft:diamond_sword"), 0.0);
    }

    fn simple_in(yaw: f64) -> SimpleIn {
        SimpleIn {
            player: [0.0, 0.0, 0.0],
            yaw,
            pitch: 0.0,
            target: [0.0, 0.0, 4.0],
            dist: 4.0,
            strafe: 0.0,
            horizontal_speed: 5.0,
            vertical_speed: 5.0,
            aim_vertically: false,
            strafe_increase: false,
        }
    }

    #[test]
    fn simple_turns_towards_the_target() {
        // Target straight ahead (yaw 0); the view is 40 degrees to the right of it.
        let mut s = Simple::default();
        let mut rng = Rng::seeded(3);
        let mut total = 0.0;
        for _ in 0..600 {
            s.step(&simple_in(40.0), &mut rng);
            total += s.take_frame().0;
        }
        assert!(total < 0.0, "yaw has to decrease, got {total}");
        let mut s = Simple::default();
        let mut total = 0.0;
        for _ in 0..600 {
            s.step(&simple_in(-40.0), &mut rng);
            total += s.take_frame().0;
        }
        assert!(total > 0.0, "yaw has to increase, got {total}");
    }

    #[test]
    fn simple_reset_keeps_velocity() {
        let mut s = Simple { h_acc: 3.0, hv: 2.0, ..Simple::default() };
        s.reset();
        assert_eq!((s.h_acc, s.hv), (0.0, 2.0));
    }

    fn adaptive_in(yaw: f64, t: f64) -> AdaptiveIn {
        AdaptiveIn {
            player: [0.0, 0.0, 0.0],
            eye_y: 1.62,
            on_ground: true,
            player_motion: [0.0; 3],
            yaw,
            pitch: 0.0,
            target_pos: [0.0, 0.0, 4.0],
            bbox: [[-0.3, 0.0, 3.7], [0.3, 1.8, 4.3]],
            target_motion: [0.0; 3],
            dist: 4.0,
            strafe: 0.0,
            t,
            now_ms: (t * 1000.0) as u64,
            closest: false,
            h_speed: 5.0,
            v_speed: 5.0,
            aim_vertically: false,
            strafe_increase: false,
            unit: 0.15 * 1.0,
        }
    }

    #[test]
    fn adaptive_converges_on_the_target_yaw() {
        let mut a = Adaptive::default();
        let mut rng = Rng::seeded(5);
        let mut yaw = 30.0f64;
        let unit = 0.15;
        for n in 0..6000 {
            a.step(&adaptive_in(yaw, n as f64 / 1000.0), &mut rng);
            if n % 16 == 0 {
                let (ys, _) = a.take_frame();
                yaw += ys * unit;
            }
        }
        assert!(yaw.abs() < 4.0, "view ends near the target: {yaw}");
        assert!(a.aim_strength.is_finite() && a.pending.0.is_finite());
    }

    #[test]
    fn adaptive_pitch_drift_is_bounded() {
        let mut a = Adaptive::default();
        let mut rng = Rng::seeded(9);
        for n in 0..3000u64 {
            let mut i = adaptive_in(0.0, n as f64 / 1000.0);
            i.pitch = 85.0;
            let d = a.pitch_drift(&i, &mut rng, ADAPTIVE_DT);
            assert!(d.abs() <= 0.55 * 0.2 + 1e-9, "{d}");
        }
    }
}

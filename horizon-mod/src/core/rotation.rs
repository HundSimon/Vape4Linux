//! Rotation maths (spec `core.md` section 6). Degrees, Minecraft convention: yaw 0 faces +Z, pitch
//! is positive looking down. Rotations are never set to raw angles: a controller collects
//! fractional "mouse units" and only whole units become a turn, so every result sits on the
//! player's sensitivity grid like a real mouse movement.
//!
//! Horizon has no outgoing-rotation override, so Vape's silent (adaptive) rotation is not
//! available; modules that used it turn the real view with [`Fixed`] instead.

/// Degrees per mouse unit at scale 1 (vanilla's 0.15).
pub const DEG_PER_UNIT: f32 = 0.15;
/// An axis target of `UNSET` means "leave this axis alone".
pub const UNSET: f32 = -999.0;

/// Folds an angle into `[-180, 180)`.
pub fn wrap(a: f32) -> f32 {
    let mut a = a % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// Mouse-units-to-delta scale for the 0..1 sensitivity option: `(s*0.6+0.2)^3 * 8`.
pub fn grid(sensitivity: f32) -> f32 {
    let s = sensitivity * 0.6 + 0.2;
    s * s * s * 8.0
}

/// Degrees one mouse unit turns at this sensitivity.
pub fn unit_deg(sensitivity: f32) -> f32 {
    grid(sensitivity) * DEG_PER_UNIT
}

/// Rounds a turn in degrees down to whole mouse units (towards zero).
pub fn snap_to_grid(delta: f32, sensitivity: f32) -> f32 {
    let u = unit_deg(sensitivity);
    if u <= 0.0 { delta } else { (delta / u).trunc() * u }
}

/// Yaw and pitch that look from `eye` at `target` (`RotationVectorMath.H` without its normalising branch).
pub fn aim(eye: [f64; 3], target: [f64; 3]) -> (f32, f32) {
    let d = [eye[0] - target[0], eye[1] - target[1], eye[2] - target[2]];
    let yaw = d[0].atan2(-d[2]).to_degrees();
    let pitch = d[1].atan2(d[0].hypot(d[2])).to_degrees();
    (yaw as f32, pitch as f32)
}

/// Total angle (|dyaw| + |dpitch|) between the current view and an aim.
pub fn angle_between(cur: (f32, f32), aim: (f32, f32)) -> f32 {
    wrap(aim.0 - cur.0).abs() + (aim.1 - cur.1).abs()
}

/// `cur_yaw` turned by the shortest way to face `target_yaw`, keeping the unbounded yaw continuous.
pub fn continue_yaw(cur_yaw: f32, target_yaw: f32) -> f32 {
    cur_yaw + wrap(target_yaw - cur_yaw)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Accel {
    #[default]
    None,
    AngleBased,
    Linear,
    Cubic,
}

/// `FixedRotationController`: turns towards a fixed target at `speed`.
pub struct Fixed {
    pub target: (f32, f32),
    pub speed: f32,
    /// Degrees within which an axis counts as done.
    pub tolerance: f32,
    pub accel: Accel,
    pub clamp_step_to_remaining: bool,
    pub scale_axes_proportionally: bool,
    pending: (f32, f32),
    /// Degrees turned so far on each axis.
    pub moved: (f32, f32),
    pub complete: bool,
}

impl Fixed {
    pub fn new(yaw: f32, pitch: f32) -> Self {
        Self {
            target: (yaw, pitch),
            speed: 1.0,
            tolerance: 3.0,
            accel: Accel::None,
            clamp_step_to_remaining: false,
            scale_axes_proportionally: false,
            pending: (0.0, 0.0),
            moved: (0.0, 0.0),
            complete: false,
        }
    }

    /// One controller update. The Java runs one per game millisecond at sensitivity 0.5; use
    /// [`Driver`] to run the right number. Returns true when both axes are done.
    pub fn update(&mut self, cur: (f32, f32), sensitivity: f32) -> bool {
        let unit = unit_deg(sensitivity);
        let pred_yaw = cur.0 + self.pending.0.trunc() * unit;
        let cur_pitch = if cur.1 == -90.0 { -89.99 } else { cur.1 };
        let pred_pitch = cur_pitch + self.pending.1.trunc() * unit;
        let yaw_err = wrap(self.target.0 - pred_yaw);
        let pitch_err = wrap(self.target.1 - pred_pitch);
        let outside = |e: f32| (e.abs() / unit).round() > (self.tolerance / unit).round().max(0.0);

        let mut done = (true, true);
        if self.target.0 != UNSET && outside(yaw_err) {
            done.0 = false;
            let mut step = self.speed * 0.25;
            let ratio = yaw_err.abs() / pitch_err.abs();
            if self.scale_axes_proportionally && ratio < 1.0 {
                step *= ratio;
            }
            step = accel_yaw(self.accel, step, yaw_err.abs());
            if self.clamp_step_to_remaining {
                step = step.min(yaw_err.abs() / unit);
            }
            self.pending.0 += yaw_err.signum() * step;
        }
        if self.target.1 != UNSET && outside(pitch_err) {
            done.1 = false;
            let mut step = self.speed * 0.25;
            let ratio = pitch_err.abs() / yaw_err.abs();
            if self.scale_axes_proportionally && ratio < 1.0 {
                step *= ratio;
            }
            step = accel_pitch(self.accel, step, pitch_err.abs());
            if self.clamp_step_to_remaining {
                step = step.min(pitch_err.abs() / unit);
            }
            self.pending.1 += pitch_err.signum() * step;
        }
        self.complete = done.0 && done.1 && self.pending.0.abs() < 1.0 && self.pending.1.abs() < 1.0;
        done.0 && done.1
    }

    /// Whole mouse units collected so far as a turn in degrees `(dyaw, dpitch)`; the fraction stays.
    pub fn take_turn(&mut self, sensitivity: f32) -> (f32, f32) {
        let unit = unit_deg(sensitivity);
        let (wy, wp) = (self.pending.0.trunc(), self.pending.1.trunc());
        self.pending.0 -= wy;
        self.pending.1 -= wp;
        let turn = (wy * unit, wp * unit);
        self.moved.0 += turn.0.abs();
        self.moved.1 += turn.1.abs();
        turn
    }
}

fn accel_yaw(mode: Accel, step: f32, e: f32) -> f32 {
    match mode {
        Accel::None => step,
        Accel::AngleBased => step * (225.0 + e) / 180.0,
        Accel::Linear => step + e * 0.05,
        Accel::Cubic => {
            let n = e / 100.0 + 0.7;
            step * (0.4 + 2.0 * n * n * n + n * n).clamp(1.0, 4.0)
        }
    }
}

fn accel_pitch(mode: Accel, step: f32, e: f32) -> f32 {
    match mode {
        Accel::None => step,
        Accel::AngleBased => step * (135.0 + e) / 90.0,
        Accel::Linear => step + e * 0.05,
        Accel::Cubic => {
            let n = e / 75.0 + 0.7;
            step * (0.4 + 2.0 * n * n * n + n * n).max(1.0)
        }
    }
}

/// Runs a controller at the Java's rate: `elapsed_ms * time_scale` updates, where
/// `time_scale = 1 / grid(sensitivity)` (sensitivity 0.5 is the reference). Call it once a frame.
#[derive(Default)]
pub struct Driver {
    last: Option<u64>,
    carry: f64,
}

/// Most updates one frame runs, so a long hitch does not snap the view.
const MAX_UPDATES: u32 = 250;

impl Driver {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Advances `ctrl` to `now` and returns the new absolute rotation when it turned.
    pub fn run(&mut self, ctrl: &mut Fixed, cur: (f32, f32), sensitivity: f32, now: u64) -> Option<(f32, f32)> {
        let elapsed = self.last.map_or(0, |l| now.saturating_sub(l));
        self.last = Some(now);
        let scale = f64::from(grid(sensitivity)).max(1e-3);
        self.carry += elapsed as f64 / scale;
        let n = self.carry.round().max(0.0);
        self.carry -= n;
        let n = (n as u32).min(MAX_UPDATES);
        for _ in 0..n {
            ctrl.update(cur, sensitivity);
        }
        let (dy, dp) = ctrl.take_turn(sensitivity);
        if dy == 0.0 && dp == 0.0 {
            return None;
        }
        Some((cur.0 + dy, (cur.1 + dp).clamp(-90.0, 90.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_and_aim() {
        assert_eq!(wrap(190.0), -170.0);
        assert_eq!(wrap(-180.0), -180.0);
        assert_eq!(wrap(540.0), -180.0);
        let (yaw, pitch) = aim([0.0, 0.0, 0.0], [0.0, 0.0, 5.0]);
        assert!(yaw.abs() < 1e-4 && pitch.abs() < 1e-4, "+Z is yaw 0");
        let (yaw, _) = aim([0.0, 0.0, 0.0], [-5.0, 0.0, 0.0]);
        assert!((yaw - 90.0).abs() < 1e-4, "-X is yaw 90");
        let (_, pitch) = aim([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        assert!((pitch - 45.0).abs() < 1e-4, "below is positive pitch");
        assert_eq!(continue_yaw(720.0, 10.0), 730.0);
    }

    #[test]
    fn fixed_controller_reaches_target_on_grid() {
        let sens = 0.5;
        let mut c = Fixed::new(30.0, 10.0);
        c.accel = Accel::AngleBased;
        let mut d = Driver::default();
        let mut cur = (0.0f32, 0.0f32);
        let unit = unit_deg(sens);
        let mut now = 0;
        d.run(&mut c, cur, sens, now);
        for _ in 0..200 {
            now += 16;
            if let Some(next) = d.run(&mut c, cur, sens, now) {
                let turned = (next.0 - cur.0) / unit;
                assert!((turned - turned.round()).abs() < 1e-3, "turns are whole mouse units");
                cur = next;
            }
        }
        assert!((cur.0 - 30.0).abs() <= 3.0 + unit && (cur.1 - 10.0).abs() <= 3.0 + unit, "{cur:?}");
    }
}

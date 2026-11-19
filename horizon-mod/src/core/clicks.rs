//! Click timing (spec `core.md` section 7): the clickers' delay engine, KillAura's
//! `RandomClickDelayValue`, the press/release cycle and click jitter.
//!
//! The Java runs the click cycle on a worker thread every 5 ms. Here [`ClickCycle::poll`] runs
//! from the `frame` hook and returns the presses due since the last frame; each press becomes one
//! `Action::Click`, which the game drains at its next tick like a physical click.

use super::rng::Rng;

/// `ClickEngine`'s delay sources, one per `Randomization` mode (Normal, Extra, Extra+).
#[derive(Default)]
pub struct Engine {
    pub legacy: LegacyDelay,
    pub timing: TimingState,
}

impl Engine {
    /// `calculate_next_click_delay()`: ms until the next click (spec `ClickerMod.md`).
    pub fn next_delay(&mut self, mode: usize, cps: (f64, f64), now: u64, rng: &mut Rng) -> i64 {
        let (min, max) = (cps.0 as i64, cps.1 as i64);
        let span = max - min;
        let selected = if span <= 0 { min } else { rng.below(span) + min + 1 };
        match mode {
            0 => 1000 / selected.max(1),
            1 => self.legacy.next_delay(selected, rng),
            _ => {
                self.timing.configure(cps.0, cps.1);
                self.timing.next_delay(now, rng)
            }
        }
    }
}

/// Mode "Extra" (`calculateLegacyRandomizedDelay`): bursts plus alternating fast and slow phases.
pub struct LegacyDelay {
    burst_active: bool,
    burst_length: i64,
    burst_clicks: i64,
    fast_phase: bool,
    fast_clicks: i64,
    fast_length: i64,
    slow_length: i64,
    slow_clicks: i64,
    last_delay: i64,
}

impl Default for LegacyDelay {
    fn default() -> Self {
        Self {
            burst_active: false,
            burst_length: 0,
            burst_clicks: 0,
            fast_phase: true,
            fast_clicks: 0,
            fast_length: 0,
            slow_length: 0,
            slow_clicks: 0,
            last_delay: 0,
        }
    }
}

impl LegacyDelay {
    pub fn next_delay(&mut self, selected: i64, rng: &mut Rng) -> i64 {
        let sel = selected.max(1);
        if !self.burst_active {
            self.last_delay = 1000 / sel;
            if rng.below(4) == 1 {
                self.burst_active = true;
                self.burst_length = 1 + rng.below(5);
            } else if rng.below(10) != 1 && rng.below(10) == 1 {
                self.burst_active = true;
                self.burst_length = 5 + rng.below(10);
            }
        }
        if self.burst_active {
            self.burst_clicks += 1;
            if self.burst_clicks >= self.burst_length {
                self.burst_clicks = 0;
                self.burst_active = false;
            }
        }
        let modulus = if self.fast_phase { 6 } else { 10 };
        if rng.below(48) % modulus == 0 && !self.burst_active {
            self.last_delay += rng.below(45) + 40;
        }
        if self.fast_phase {
            self.fast_clicks += 1;
            if self.fast_clicks >= self.fast_length {
                self.slow_length = 75 + rng.below(125);
                self.fast_phase = false;
                self.fast_clicks = 0;
            }
            return self.last_delay + if rng.below(5) == 3 { 50 } else { 25 };
        }
        self.slow_clicks += 1;
        if self.slow_clicks >= self.slow_length {
            self.fast_phase = true;
            self.fast_length = 7 + rng.below(8);
            self.slow_clicks = 0;
        }
        self.last_delay
    }
}

/// `AutoClickerTimingState`: a drifting CPS with bursts, fatigue, repeats and pauses.
pub struct TimingState {
    min: f64,
    max: f64,
    configured: bool,
    started: bool,
    target: f64,
    current: f64,
    target_offset: f64,
    next_drift: u64,
    next_target: u64,
    last_click: u64,
    fatigue: f64,
    burst_clicks: u32,
    repeat_delay_chance: f64,
    pause_offset: f64,
    clicks_since_variation: u32,
    prev_delay: i64,
}

impl Default for TimingState {
    fn default() -> Self {
        Self {
            min: 0.5,
            max: 0.6,
            configured: false,
            started: false,
            target: 0.0,
            current: 0.0,
            target_offset: 0.0,
            next_drift: 0,
            next_target: 0,
            last_click: 0,
            fatigue: 0.0,
            burst_clicks: 0,
            repeat_delay_chance: 0.06,
            pause_offset: 0.0,
            clicks_since_variation: 0,
            prev_delay: 0,
        }
    }
}

const MAX_FATIGUE: f64 = 0.4;
const IDLE_RESET_MS: u64 = 1200;

impl TimingState {
    /// The engine aims at 1.5x the configured CPS.
    pub fn configure(&mut self, min: f64, max: f64) {
        let lo_raw = min.max(0.0);
        let lo = (lo_raw * 1.5).max(0.5);
        let hi = (lo_raw.max(max) * 1.5).max(0.5);
        self.min = lo;
        self.max = (lo + 0.1).max(hi);
        if !self.configured {
            self.configured = true;
            self.target = self.mid();
        }
    }

    fn mid(&self) -> f64 {
        (self.min + self.max) / 2.0
    }

    fn clamp(&self, v: f64) -> f64 {
        v.clamp(self.min, self.max)
    }

    fn noise(rng: &mut Rng) -> f64 {
        let p = rng.unit();
        if p < 0.12 {
            (rng.unit() - 0.5) * 3.0
        } else if p < 0.17 {
            rng.normal() * (1.4 + 0.6 * rng.unit())
        } else {
            rng.normal()
        }
    }

    fn reroll(&mut self, rng: &mut Rng) {
        self.repeat_delay_chance = 0.03 + 0.06 * rng.unit();
        self.pause_offset = 0.04 * rng.unit();
        self.clicks_since_variation = 0;
    }

    pub fn next_delay(&mut self, now: u64, rng: &mut Rng) -> i64 {
        if !self.started {
            self.started = true;
            self.next_drift = now + rng.range(1200, 3200) as u64;
            self.next_target = now + rng.range(30_000, 90_000) as u64;
            self.target_offset = (2.0 * rng.unit() - 1.0) * 0.75;
            self.target = self.clamp(self.mid() + self.target_offset);
            self.current = self.clamp(self.target + 0.25 * rng.normal());
            self.last_click = now;
        }
        let idle = now.saturating_sub(self.last_click);
        if idle >= IDLE_RESET_MS {
            self.fatigue = (self.fatigue - 0.004 * idle.min(5000) as f64 / 10.0).max(0.0);
            self.burst_clicks = if rng.chance(0.7) { 2 + rng.below(4) as u32 } else { 0 };
            self.repeat_delay_chance = 0.03 + 0.06 * rng.unit();
            self.pause_offset = 0.04 * rng.unit();
        }
        self.clicks_since_variation += 1;
        if i64::from(self.clicks_since_variation) > 80 + rng.below(120) {
            self.reroll(rng);
        }
        if now >= self.next_drift {
            self.current += 0.25 * (self.target - self.current) + 0.45 * rng.normal();
            if rng.chance(0.03) {
                self.current += (rng.unit() - 0.5) * 1.2;
            }
            self.current = self.clamp(self.current);
            self.next_drift = now + rng.range(1200, 3200) as u64;
        }
        if now >= self.next_target {
            self.target_offset = (2.0 * rng.unit() - 1.0) * 0.75;
            self.target = self.clamp(self.mid() + self.target_offset);
            self.next_target = now + rng.range(30_000, 90_000) as u64;
        }
        let mut eff = self.current;
        let burst = self.burst_clicks > 0;
        if burst {
            eff *= 1.0 + 0.05 * (0.4 + 0.8 * rng.unit());
            self.burst_clicks -= 1;
        }
        eff *= 1.0 - self.fatigue.min(MAX_FATIGUE);
        eff = self.clamp(eff);

        let jitter_span = (35 + (rng.below(11) - 5)).max(1);
        let mut delay = (1000.0 / eff) * (0.24 * Self::noise(rng)).exp() + rng.below(jitter_span + 1) as f64;
        if burst {
            delay += rng.below(15) as f64;
        }
        if self.prev_delay > 0 && rng.chance(self.repeat_delay_chance) {
            delay = (self.prev_delay + rng.below(7) - 3) as f64;
        }
        if rng.chance(0.07) {
            delay *= 0.7 + 0.2 * rng.unit();
        }
        let pause_chance = (0.04 + 0.12 * self.fatigue + self.pause_offset).min(0.18);
        if rng.chance(pause_chance) {
            delay += (50 + rng.below(101)) as f64;
        }
        self.fatigue = (self.fatigue + 0.015).min(MAX_FATIGUE);
        self.last_click = now;
        self.prev_delay = (delay.min(f64::from(i32::MAX)) as i64).max(1);
        self.prev_delay
    }
}

/// The hold/release split of one click cycle (`runClickCycle`): `(hold_ms, release_ms)`.
pub fn split(next_delay: i64, cps_min: f64, rng: &mut Rng) -> (u64, u64) {
    let mut d = next_delay - 5;
    if cps_min <= 20.0 && d - 50 <= 0 {
        d = 45;
    }
    let scale = (100.0 - d.min(99) as f64 + 45.0) / 100.0;
    let release_fraction = (f64::from(30 + rng.next_i32() % 10) + 40.0 * scale) / 100.0;
    let d = d.max(1) as f64;
    let hold = (d * (1.0 - release_fraction)).max(0.0) as u64;
    let release = (d * release_fraction).max(0.0) as u64;
    (hold, release)
}

/// What a poll of the cycle asks the clicker to do this frame.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Poll {
    /// Presses due now; one `Action::Click` each.
    pub presses: u32,
    /// The button went up (for modules that hold a mapping during the press).
    pub released: bool,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Idle,
    Starting { at: u64 },
    Holding { release_at: u64, next_at: u64 },
    Released { next_at: u64 },
}

/// The press/release cycle of a clicker.
pub struct ClickCycle {
    phase: Phase,
}

impl Default for ClickCycle {
    fn default() -> Self {
        Self { phase: Phase::Idle }
    }
}

/// A frame later than this does not try to catch up on the clicks it missed.
const MAX_CATCH_UP_MS: u64 = 150;

impl ClickCycle {
    pub fn reset(&mut self) {
        self.phase = Phase::Idle;
    }

    pub fn is_holding(&self) -> bool {
        matches!(self.phase, Phase::Holding { .. })
    }

    /// `held`: the activation (mouse button or attack key) is down. `can_click`: everything else
    /// allows a click now. `start_delay_ms` is added to the 50 ms wait after the first held poll.
    /// `next` gives the next cycle's `(hold, release)`.
    pub fn poll(
        &mut self,
        now: u64,
        held: bool,
        can_click: bool,
        start_delay_ms: u64,
        mut next: impl FnMut() -> (u64, u64),
    ) -> Poll {
        let mut out = Poll::default();
        if !held {
            if self.is_holding() {
                out.released = true;
            }
            self.phase = Phase::Idle;
            return out;
        }
        for _ in 0..8 {
            match self.phase {
                Phase::Idle => {
                    self.phase = Phase::Starting { at: now + 50 + start_delay_ms };
                    return out;
                }
                Phase::Holding { release_at, next_at } => {
                    if now < release_at {
                        return out;
                    }
                    out.released = true;
                    self.phase = Phase::Released { next_at };
                }
                Phase::Starting { at: due } | Phase::Released { next_at: due } => {
                    if now < due {
                        return out;
                    }
                    if !can_click {
                        self.phase = Phase::Released { next_at: now };
                        return out;
                    }
                    // Schedule from when the click was due, so frame time does not slow the rate.
                    let from = if now - due > MAX_CATCH_UP_MS { now } else { due };
                    let (hold, release) = next();
                    out.presses += 1;
                    self.phase = Phase::Holding { release_at: from + hold, next_at: from + hold + release.max(1) };
                }
            }
        }
        out
    }
}

/// `RandomClickDelayValue` (KillAura, SilentAura): a new delay per poll with bursts and spikes.
#[derive(Default)]
pub struct RandomClickDelay {
    burst_active: bool,
    burst_len: i64,
    burst_progress: i64,
    delay: i64,
}

impl RandomClickDelay {
    /// `calculate_next_delay_millis`, ported as recovered: with `min <= max` the pick is always
    /// the max CPS (the recovered code likely swapped the names).
    pub fn next_delay(&mut self, cps: (f64, f64), rng: &mut Rng) -> i64 {
        let (min, max) = (cps.0 as i64, cps.1 as i64);
        let span = min - max;
        let mut selected = if span <= 0 { max } else { rng.below(span) + max + 1 };
        if selected == 0 {
            selected = 1;
        }
        if !self.burst_active {
            self.delay = 1000 / selected;
            if rng.below(4) == 1 {
                self.burst_active = true;
                self.burst_len = 1 + rng.below(5);
            } else if rng.below(10) != 1 && rng.below(10) == 1 {
                self.burst_active = true;
                self.burst_len = 5 + rng.below(10);
            }
        }
        if self.burst_active {
            self.burst_progress += 1;
            if self.burst_progress >= self.burst_len {
                self.burst_progress = 0;
                self.burst_active = false;
            }
        }
        if rng.below(48) % 10 == 0 && !self.burst_active {
            self.delay += rng.below(45) + 25;
        }
        self.delay
    }

    /// `has_click_delay_elapsed`: draws a new delay on every poll.
    pub fn elapsed(&mut self, since_last_ms: u64, cps: (f64, f64), rng: &mut Rng) -> bool {
        since_last_ms as i64 >= self.next_delay(cps, rng)
    }
}

/// Click jitter (`generate_jitter`): a small random turn spread over a few ticks.
#[derive(Default)]
pub struct Jitter {
    step: (f32, f32),
    steps_left: u32,
    pending: (f32, f32),
}

impl Jitter {
    /// Called on each press when jitter is on.
    pub fn generate(&mut self, rng: &mut Rng) {
        let h = (rng.unit() * 14.0 - 7.0) as f32;
        let v = (rng.unit() * 14.0 - 7.0) as f32;
        let steps = ((h.abs() + v.abs()) * 0.45).max(1.0);
        self.step = (h / steps, v / steps);
        self.steps_left = steps as u32;
    }

    /// Once a tick: adds this tick's share in mouse units.
    pub fn tick(&mut self) {
        if self.steps_left > 0 {
            self.steps_left -= 1;
            self.pending.0 += self.step.0;
            self.pending.1 += self.step.1;
        }
    }

    /// Once a frame: the whole mouse units as `(yaw_units, pitch_units)`. The fraction is dropped,
    /// as in the recovered code.
    pub fn take_units(&mut self) -> (f32, f32) {
        let out = (self.pending.0.trunc(), self.pending.1.trunc());
        self.pending = (0.0, 0.0);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_mode_is_integer_division() {
        let mut e = Engine::default();
        let mut rng = Rng::seeded(1);
        assert_eq!(e.next_delay(0, (10.0, 10.0), 0, &mut rng), 100);
        // Extra: the first fast phase lasts one click and adds 25 or 50 ms.
        let d = e.next_delay(1, (10.0, 10.0), 0, &mut rng);
        assert!(d == 125 || d == 150 || d >= 165, "{d}");
    }

    #[test]
    fn timing_model_stays_in_a_sane_band() {
        let mut e = Engine::default();
        let mut rng = Rng::seeded(42);
        let mut now = 1000;
        let mut total = 0;
        let n = 2000;
        for _ in 0..n {
            let d = e.next_delay(2, (8.0, 12.0), now, &mut rng);
            assert!((1..1000).contains(&d), "{d}");
            total += d;
            now += d as u64;
        }
        let cps = 1000.0 * n as f64 / total as f64;
        assert!((6.0..20.0).contains(&cps), "average cps {cps}");
    }

    #[test]
    fn cycle_presses_at_the_delay() {
        let mut c = ClickCycle::default();
        let mut presses = 0;
        let mut now = 0;
        while now < 1050 {
            presses += c.poll(now, true, true, 0, || (40, 60)).presses;
            now += 5;
        }
        // 50 ms start wait, then one press per 100 ms.
        assert_eq!(presses, 10);
        assert_eq!(c.poll(now, false, true, 0, || (40, 60)).presses, 0);
        assert!(!c.is_holding());
    }

    #[test]
    fn split_adds_up() {
        let mut rng = Rng::seeded(3);
        let (h, r) = split(100, 10.0, &mut rng);
        assert!(h + r <= 95 && h + r >= 93, "{h} {r}");
        let (h, r) = split(40, 10.0, &mut rng);
        assert!(h + r <= 45, "short delays are raised to 45 ms: {h} {r}");
    }
}

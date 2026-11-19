//! Fullbright (`module/render/Fullbright.java`; spec `render/Fullbright.md`). The Java raises the
//! gamma option to 10 and adds a client-side night vision effect. Horizon has no setter for the
//! gamma option and no client-side effect add (`LivingRef::add_effect` needs a `ServerHost`), so
//! this module runs the Java's state machine and exposes the gamma it wants; nothing applies it
//! yet (see the report).

use mod_api::ClientHost;

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ModeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Fullbright",
    category: Category::Render,
    description: "",
    default_key: None,
    visible_by_default: true,
    color: 0xFFFF_FF00,
};

/// Gamma the Java sets.
pub const FULL_GAMMA: f32 = 10.0;
const FADE_STEP: f32 = 0.4;
/// Minimum time between fade steps.
const FADE_EVERY_MS: u64 = 10;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fade {
    Idle,
    In,
}

pub struct Fullbright {
    mode: ModeValue,
    fade: BoolValue,
    original: f32,
    current: f32,
    state: Fade,
    last_step: u64,
    /// The gamma the module wants right now; None when it wants nothing.
    wanted: Option<f32>,
}

impl Default for Fullbright {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["Night Vision", "Gamma"], 0),
            fade: BoolValue::new("Mode-Fade", "Fade", false),
            original: 0.5,
            current: 0.5,
            state: Fade::Idle,
            last_step: 0,
            wanted: None,
        }
    }
}

/// One fade step towards `target`; returns the new gamma and whether the target was reached.
pub fn fade_step(current: f32, target: f32) -> (f32, bool) {
    if target >= current {
        let next = current + FADE_STEP;
        if next >= target { (target, true) } else { (next, false) }
    } else {
        let next = current - FADE_STEP;
        if next <= target { (target, true) } else { (next, false) }
    }
}

impl Module for Fullbright {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Mode(&mut self.mode), ValueRef::Bool(&mut self.fade)]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Mode-Fade" || self.mode.is("Gamma")
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().to_owned())
    }

    fn detailed_suffix(&self) -> Option<String> {
        match self.wanted {
            Some(g) => Some(format!("{} {g:.1}", self.mode.get())),
            None => self.suffix(),
        }
    }

    fn on_enable(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.original = host.graphics_options().brightness;
        if !self.fade.get() {
            self.wanted = Some(FULL_GAMMA);
            self.state = Fade::Idle;
        } else {
            self.current = self.original;
            self.state = Fade::In;
            self.wanted = Some(self.current);
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        // The Java fades out first when Fade is on in Gamma mode; the registry disables at once, so
        // the gamma goes straight back.
        self.wanted = None;
        self.state = Fade::Idle;
    }

    fn frame(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if !self.mode.is("Gamma") || cx.now.saturating_sub(self.last_step) < FADE_EVERY_MS {
            return;
        }
        match self.state {
            Fade::In => {
                self.last_step = cx.now;
                let (g, done) = fade_step(self.current, FULL_GAMMA);
                self.current = g;
                self.wanted = Some(g);
                if done {
                    self.state = Fade::Idle;
                }
            }
            Fade::Idle => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_reaches_the_target_in_steps() {
        let (mut g, mut steps) = (0.5, 0);
        loop {
            let (next, done) = fade_step(g, FULL_GAMMA);
            g = next;
            steps += 1;
            if done {
                break;
            }
        }
        assert_eq!(g, FULL_GAMMA);
        assert_eq!(steps, 24);
        assert_eq!(fade_step(10.0, 0.5).0, 9.6);
        assert_eq!(fade_step(0.7, 0.5), (0.5, true));
    }
}

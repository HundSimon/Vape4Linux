//! Reach Display (`module/render/hud/ReachDisplayHudModule.java`, spec `render/hud/ReachDisplay.md`).
//! The reach is the distance from the eye to where the crosshair ray meets the target when an
//! attack goes out (`client_attack_target`, which gives the targets and fires before the swing).

use mod_api::{ClientAttackTargetEvent, ClientHost, CrosshairTarget, DrawContext, Flow, Host};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};
use crate::ui::frame::{self, FOREGROUND};

const FRAME: &str = "ReachDisplayFrame";
const SIZE: [f32; 2] = [50.0, 20.0];
const HOLD_MS: u64 = 5000;

static INFO: ModuleInfo = ModuleInfo {
    name: "Reach Display",
    category: Category::Render,
    description: "Shows how far away your last attack was",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct ReachDisplayHud {
    background: BoolValue,
    last_reach: f32,
    last_attack: u64,
}

impl Default for ReachDisplayHud {
    fn default() -> Self {
        Self { background: BoolValue::new("Render background", "Render background", true), last_reach: 0.0, last_attack: 0 }
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `getLastReach`: the value, reset after five seconds.
fn reach_text(reach: f32) -> String {
    format!("{reach:.2} blocks")
}

impl ReachDisplayHud {
    fn current(&mut self, now: u64) -> f32 {
        if now.saturating_sub(self.last_attack) >= HOLD_MS {
            self.last_reach = 0.0;
            self.last_attack = 0;
        }
        self.last_reach
    }
}

impl Module for ReachDisplayHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.background)]
    }

    fn attack_target(&mut self, host: &dyn ClientHost, event: &mut ClientAttackTargetEvent<'_>, cx: &mut Cx) -> Flow {
        let Some(me) = Me::read(host) else { return Flow::Continue };
        let Some(CrosshairTarget::Entity { entity, point }) = host.crosshair_target() else { return Flow::Continue };
        if entity == me.entity || (!event.targets.is_empty() && !event.targets.contains(&entity)) {
            return Flow::Continue;
        }
        let h: &dyn Host = host;
        if host.living(entity).is_none() || entity.position(h).is_none() {
            return Flow::Continue;
        }
        self.last_reach = dist(me.eye, point) as f32;
        self.last_attack = cx.now;
        Flow::Continue
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [4.0, 30.0], SIZE, screen);
        let bg = self.background.get();
        cx.frames.background(draw, [p[0], p[1], SIZE[0], SIZE[1]], bg);
        let reach = self.current(host.millis());
        let color = cx.frames.alpha(FOREGROUND);
        frame::text(draw, &reach_text(reach), [p[0] + 5.0, p[1] + 5.5], 1.0, color, !bg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_expiry() {
        assert_eq!(reach_text(0.0), "0.00 blocks");
        assert_eq!(reach_text(2.876), "2.88 blocks");
        let mut m = ReachDisplayHud::default();
        m.last_reach = 3.0;
        m.last_attack = 1000;
        assert_eq!(m.current(5999), 3.0);
        assert_eq!(m.current(6000), 0.0);
    }

    #[test]
    fn distance() {
        assert!((dist([0.0; 3], [3.0, 4.0, 0.0]) - 5.0).abs() < 1e-9);
    }
}

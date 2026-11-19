//! FPS (`module/render/hud/FpsDisplayHudModule.java`, spec `render/hud/FpsDisplay.md`).
//! Horizon has no FPS accessor, so the counter is measured here from the HUD frames.

use mod_api::{ClientHost, DrawContext};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ValueRef};
use crate::ui::frame::{self, FOREGROUND};

const FRAME: &str = "FpsFrame";
const SIZE: [f32; 2] = [50.0, 20.0];
const SCALE: f32 = 1.2;

static INFO: ModuleInfo = ModuleInfo {
    name: "FPS",
    category: Category::Render,
    description: "Shows your current frames per second",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

/// Counts frames over one-second windows.
#[derive(Default)]
pub struct FpsCounter {
    window_start: u64,
    frames: u32,
    pub fps: u32,
}

impl FpsCounter {
    /// One rendered frame at `now` ms.
    pub fn frame(&mut self, now: u64) {
        if now < self.window_start {
            self.window_start = now;
            self.frames = 0;
        }
        self.frames += 1;
        let dt = now - self.window_start;
        if dt >= 1000 {
            self.fps = (self.frames as f64 * 1000.0 / dt as f64).round() as u32;
            self.frames = 0;
            self.window_start = now;
        }
    }
}

pub struct FpsDisplayHud {
    background: BoolValue,
    counter: FpsCounter,
}

impl Default for FpsDisplayHud {
    fn default() -> Self {
        Self { background: BoolValue::new("Render background", "Render background", true), counter: FpsCounter::default() }
    }
}

impl Module for FpsDisplayHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.background)]
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        self.counter.frame(host.millis());
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [4.0, 4.0], SIZE, screen);
        let bg = self.background.get();
        cx.frames.background(draw, [p[0], p[1], SIZE[0], SIZE[1]], bg);
        let text = format!("{} FPS", self.counter.fps);
        let w = frame::text_width(draw, &text, SCALE);
        let h = frame::line_height(SCALE);
        let at = [(p[0] + 25.0 - w / 2.0).trunc(), (p[1] + 10.0 - h / 2.0).trunc()];
        let color = cx.frames.alpha(FOREGROUND);
        frame::text(draw, &text, at, SCALE, color, !bg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_frames_per_second() {
        let mut c = FpsCounter::default();
        for i in 0..=100u64 {
            c.frame(i * 10);
        }
        assert_eq!(c.fps, 101);
    }
}

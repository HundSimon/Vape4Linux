//! Keystrokes (`module/render/hud/KeystrokesHudModule.java`, spec `render/hud/Keystrokes.md`):
//! movement keys, the mouse buttons and the spacebar with a press fade, and a CPS counter.
//! Key state is read from the vanilla mappings every frame; clicks are counted from the physical
//! mouse (`mouse_button`) and from attacks nobody pressed for (`interaction`, the auto clicker).
//! The `lmb`/`rmb`/`mmb` icon sprites of the Icon style are not available, so that style draws the
//! same two cells as Button.

use mod_api::{ClientHost, DrawContext, Flow, InteractionKey, InteractionKeyMappingTriggeredEvent, MouseButtonPreEvent};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ModeValue, ValueRef};
use crate::render::{gui, lerp_color};
use crate::ui::frame::{self, Frames, LIGHT};

const FRAME: &str = "KeystrokesFrame";
const FADE_MS: u64 = 50;
const OFF_BG: u32 = 0xB414_1414;
const ON_BG: u32 = 0xFFFF_FFFF;
const OFF_TEXT: u32 = 0xFFFF_FFFF;
const ON_TEXT: u32 = 0xFF14_1414;

static INFO: ModuleInfo = ModuleInfo {
    name: "Keystrokes",
    category: Category::Render,
    description: "Shows when your movement keys or mouse buttons are pressed\nAs well as mouse clicks per second",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

/// Press/release fade of one key.
#[derive(Clone, Copy, Default, Debug)]
pub struct Fade {
    pressed: bool,
    since: u64,
}

impl Fade {
    pub fn set(&mut self, pressed: bool, now: u64) {
        if pressed != self.pressed {
            self.pressed = pressed;
            self.since = now;
        }
    }

    /// 0 = released look, 1 = pressed look.
    pub fn level(&self, now: u64) -> f32 {
        let t = (now.saturating_sub(self.since) as f32 / FADE_MS as f32).min(1.0);
        if self.pressed { t } else if self.since == 0 { 0.0 } else { 1.0 - t }
    }
}

/// Clicks per second: a click at `t` lives until `t + 1000`.
#[derive(Default)]
pub struct CpsCounter {
    left: Vec<u64>,
    right: Vec<u64>,
}

impl CpsCounter {
    pub fn record(&mut self, button: usize, now: u64) {
        match button {
            0 => self.left.push(now + 1000),
            1 => self.right.push(now + 1000),
            _ => {}
        }
    }

    pub fn cps(&mut self, button: usize, now: u64) -> usize {
        let q = if button == 0 { &mut self.left } else { &mut self.right };
        q.retain(|&t| t >= now);
        q.len()
    }
}

pub struct KeystrokesHud {
    key_style: ModeValue,
    mouse_style: ModeValue,
    show_space: BoolValue,
    cps_only: BoolValue,
    background: BoolValue,
    // forward, left, backward, right, space, lmb, rmb
    fades: [Fade; 7],
    cps: CpsCounter,
    /// A synthetic attack shows the left button until then (25 ms).
    synthetic_until: u64,
}

impl Default for KeystrokesHud {
    fn default() -> Self {
        Self {
            key_style: ModeValue::new("Key Style", "Key Style", &["Keyboard", "Arrow"], 0),
            mouse_style: ModeValue::new("Mouse Style", "Mouse Style", &["Button", "Icon"], 0),
            show_space: BoolValue::new("Show Spacebar", "Show Spacebar", true),
            cps_only: BoolValue::new("Show CPS Only", "Show CPS Only", false),
            background: BoolValue::new("Render background", "Render background", true),
            fades: [Fade::default(); 7],
            cps: CpsCounter::default(),
            synthetic_until: 0,
        }
    }
}

/// Frame size for the current options.
pub fn frame_size(cps_only: bool, icon: bool, space: bool) -> [f32; 2] {
    if cps_only {
        return [75.0, 20.0];
    }
    [54.0 + if icon { 48.0 } else { 0.0 }, if icon { 40.0 } else { 72.0 } + if space { 14.0 } else { 0.0 }]
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Letter(&'static str),
    Up,
    Left,
    Down,
    Right,
}

fn cell(draw: &mut dyn DrawContext, frames: &Frames, fade: Fade, now: u64, rect: [f32; 4], glyph: Glyph, label_scale: f32) {
    let t = fade.level(now);
    let [x, y, w, h] = rect;
    gui::rounded_rect(draw, [x, y - 0.5, w, h + 0.5], 3.0, frames.alpha(lerp_color(OFF_BG, ON_BG, t)));
    let text = lerp_color(OFF_TEXT, ON_TEXT, t);
    let text = frames.alpha(text);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    match glyph {
        Glyph::Letter(s) => {
            let tw = frame::text_width(draw, s, label_scale);
            frame::text(draw, s, [cx - tw / 2.0, y + 3.0], label_scale, text, false);
        }
        arrow => {
            let (dx, dy) = match arrow {
                Glyph::Up => (0.0, -1.0),
                Glyph::Down => (0.0, 1.0),
                Glyph::Left => (-1.0, 0.0),
                _ => (1.0, 0.0),
            };
            let s = 3.0;
            let tip = [cx + dx * s, cy + dy * s];
            let a = [cx - dx * s - dy * s, cy - dy * s + dx * s];
            let b = [cx - dx * s + dy * s, cy - dy * s - dx * s];
            draw.quad([tip, a, b, b], text);
        }
    }
}

impl Module for KeystrokesHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.key_style),
            ValueRef::Mode(&mut self.mouse_style),
            ValueRef::Bool(&mut self.show_space),
            ValueRef::Bool(&mut self.cps_only),
            ValueRef::Bool(&mut self.background),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Render background" || !self.cps_only.get()
    }

    fn mouse_button(&mut self, host: &dyn ClientHost, event: &mut MouseButtonPreEvent, cx: &mut Cx) -> Flow {
        if event.pressed && host.playing() {
            if let Ok(b) = usize::try_from(event.button) {
                self.cps.record(b, cx.now);
            }
        }
        Flow::Continue
    }

    fn interaction(&mut self, _host: &dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent, cx: &mut Cx) -> Flow {
        // A synthetic attack: the button is not physically down (a held button repeats the event).
        if event.key == InteractionKey::Attack && !cx.mouse[0] {
            self.cps.record(0, cx.now);
            self.synthetic_until = cx.now + 25;
        }
        Flow::Continue
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let now = host.millis();
        let down = |name: &str| host.mapping(name).ok().flatten().is_some_and(|m| m.down);
        let states = [down("key.forward"), down("key.left"), down("key.back"), down("key.right"), down("key.jump")];
        for (f, s) in self.fades.iter_mut().zip(states) {
            f.set(s, now);
        }
        self.fades[5].set(cx.mouse[0] || now < self.synthetic_until, now);
        self.fades[6].set(cx.mouse[1], now);

        let icon = self.mouse_style.is("Icon");
        let space = self.show_space.get();
        let cps_only = self.cps_only.get();
        let size = frame_size(cps_only, icon, space);
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [4.0, screen[1] - size[1] - 4.0], size, screen);
        let bg = self.background.get();
        let (x, y) = (p[0], p[1]);
        let fg = cx.frames.alpha(LIGHT);
        let (l, r) = (self.cps.cps(0, now), self.cps.cps(1, now));

        if cps_only {
            let w = frame::text_width(draw, "CPS", 1.0);
            if bg {
                draw.fill([x, y, 10.0 + w + 1.5 + 8.0, 12.0], cx.frames.alpha(0x6400_0000));
            }
            let n = l.to_string();
            let nw = frame::text_width(draw, &n, 1.0);
            frame::text(draw, &n, [x + 11.0 - nw, y + 2.0], 1.0, fg, !bg);
            frame::text(draw, "CPS", [x + 12.5, y + 2.0], 1.0, fg, !bg);
            return;
        }
        cx.frames.background(draw, [x, y, size[0], size[1]], bg);

        let arrows = self.key_style.is("Arrow");
        let keys_y = if icon { y + 4.0 } else { y + 2.0 };
        let glyph = |letter: &'static str, g: Glyph| if arrows { g } else { Glyph::Letter(letter) };
        let f = self.fades;
        let k = [17.0, 17.0];
        let movement = [
            ([x + 19.0, keys_y - 2.0], f[0], glyph("W", Glyph::Up)),
            ([x, keys_y + 19.0], f[1], glyph("A", Glyph::Left)),
            ([x + 19.0, keys_y + 19.0], f[2], glyph("S", Glyph::Down)),
            ([x + 38.0, keys_y + 19.0], f[3], glyph("D", Glyph::Right)),
        ];
        for (at, fade, g) in movement {
            cell(draw, &cx.frames, fade, now, [at[0], at[1], k[0], k[1]], g, 0.9);
        }
        let mut my = if icon { keys_y - 6.0 } else { keys_y + 40.0 };
        let mx = if icon { x + 61.0 } else { x };
        if space {
            let by = keys_y + 39.5;
            cell(draw, &cx.frames, f[4], now, [x, by, 55.25, 11.0], Glyph::Letter(""), 0.9);
            let t = f[4].level(now);
            let bar = lerp_color(OFF_TEXT, ON_TEXT, t);
            draw.fill([x + 55.25 / 2.0 - 15.0, by + 2.0, 30.0, 1.5], cx.frames.alpha(crate::render::with_alpha(bar, 26)));
            if !icon {
                my += 14.0;
            }
        }
        // Mouse cells: both styles draw Button cells (see the module note).
        let (lw, rw, h) = (26.35, 26.35, 16.0);
        let (lx, rx) = if icon { (mx, mx) } else { (mx, mx + 28.35) };
        let (ly, ry) = if icon { (keys_y - 2.0, keys_y + 16.0) } else { (my, my) };
        cell(draw, &cx.frames, f[5], now, [lx, ly, lw, h], Glyph::Letter("LMB"), 0.7);
        cell(draw, &cx.frames, f[6], now, [rx, ry, rw, h], Glyph::Letter("RMB"), 0.7);

        // CPS counter.
        let (cxp, cyp) = if icon { (mx, ry + h + 4.0) } else { (mx, my + 17.0) };
        let width = if icon { 40.0 } else { 55.0 };
        if !bg {
            gui::rounded_rect(draw, [cxp, cyp + 2.0, width, 12.0], 3.0, cx.frames.alpha(OFF_BG));
        }
        draw.fill([cxp + width / 2.0, cyp + 4.0, 1.0, 9.0], cx.frames.alpha(0x33FF_FFFF));
        frame::text(draw, &l.to_string(), [cxp + 5.0, cyp + 3.0], 1.0, fg, false);
        let rs = r.to_string();
        let rw = frame::text_width(draw, &rs, 1.0);
        frame::text(draw, &rs, [cxp + width - 5.0 - rw, cyp + 3.0], 1.0, fg, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_runs_over_50_ms() {
        let mut f = Fade::default();
        assert_eq!(f.level(1000), 0.0);
        f.set(true, 1000);
        assert_eq!(f.level(1000), 0.0);
        assert!((f.level(1025) - 0.5).abs() < 1e-6);
        assert_eq!(f.level(1100), 1.0);
        f.set(false, 2000);
        assert!((f.level(2010) - 0.8).abs() < 1e-6);
        assert_eq!(f.level(2100), 0.0);
    }

    #[test]
    fn cps_window() {
        let mut c = CpsCounter::default();
        c.record(0, 0);
        c.record(0, 500);
        c.record(1, 500);
        assert_eq!(c.cps(0, 900), 2);
        assert_eq!(c.cps(0, 1001), 1);
        assert_eq!(c.cps(1, 1400), 1);
        assert_eq!(c.cps(1, 1501), 0);
    }

    #[test]
    fn sizes() {
        assert_eq!(frame_size(true, false, true), [75.0, 20.0]);
        assert_eq!(frame_size(false, false, true), [54.0, 86.0]);
        assert_eq!(frame_size(false, true, false), [102.0, 40.0]);
    }
}

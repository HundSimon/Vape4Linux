//! Notifications in the bottom-right corner (module toggles, profile loads, errors).

use mod_api::DrawContext;

use crate::render::{gui, with_alpha};

pub struct Notification {
    pub title: String,
    pub message: String,
    pub color: u32,
    pub start: u64,
    pub duration: u64,
}

#[derive(Default)]
pub struct Notifications {
    pub enabled: bool,
    pub toggles: bool,
    list: Vec<Notification>,
}

const SLIDE_MS: u64 = 200;
const WIDTH: f32 = 140.0;
const HEIGHT: f32 = 26.0;

impl Notifications {
    pub fn new() -> Self {
        Self { enabled: true, toggles: true, list: Vec::new() }
    }

    pub fn push(&mut self, title: impl Into<String>, message: impl Into<String>, color: u32, now: u64, duration: u64) {
        if !self.enabled {
            return;
        }
        let title = title.into();
        // A newer toggle of the same module replaces the old card.
        self.list.retain(|n| n.title != title);
        self.list.push(Notification { title, message: message.into(), color, start: now, duration });
        if self.list.len() > 6 {
            self.list.remove(0);
        }
    }

    /// Vape's toggle card: the module name, "Enabled" in green or "Disabled" in red, 1.5 s.
    pub fn toggled(&mut self, name: &str, on: bool, now: u64) {
        if self.toggles {
            let (msg, color) = if on { ("Enabled", 0xFF55_FF55) } else { ("Disabled", 0xFFFF_5555) };
            self.push(name, msg, color, now, 1500);
        }
    }

    pub fn draw(&mut self, draw: &mut dyn DrawContext, now: u64) {
        self.list.retain(|n| now < n.start + n.duration + SLIDE_MS);
        let [sw, sh] = draw.size();
        let mut y = sh - 4.0;
        for n in self.list.iter().rev() {
            let age = now.saturating_sub(n.start);
            let end = n.start + n.duration;
            // Slide in from the right, slide back out at the end.
            let t = if age < SLIDE_MS {
                age as f32 / SLIDE_MS as f32
            } else if now > end {
                1.0 - (now - end) as f32 / SLIDE_MS as f32
            } else {
                1.0
            };
            let x = sw - (WIDTH + 4.0) * ease(t);
            y -= HEIGHT + 3.0;
            gui::rounded_rect(draw, [x, y, WIDTH, HEIGHT], 3.0, 0xD010_1010);
            let progress = 1.0 - (age as f32 / n.duration.max(1) as f32).clamp(0.0, 1.0);
            draw.fill([x, y + HEIGHT - 2.0, WIDTH * progress, 2.0], with_alpha(n.color, 0xFF));
            draw.text(&n.title, [x + 6.0, y + 4.0], 0xFFFF_FFFF, true);
            draw.text(&n.message, [x + 6.0, y + 14.0], n.color, true);
        }
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t) * (1.0 - t)
}

//! Potion Status (`module/render/hud/PotionEffectsHudModule.java`, spec `render/hud/PotionEffects.md`):
//! the active effects with a countdown ring, name and time left.

use mod_api::{ClientHost, DrawContext, EffectCategory, EffectKey, Host};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};
use crate::render::with_alpha;
use crate::ui::frame::{self, Frames, FOREGROUND, GREEN, ORANGE, RED};

const FRAME: &str = "PotionStatusFrame";
const ROW: f32 = 30.0;
const PREVIEW: [(&str, i32); 3] = [("minecraft:speed", 6500), ("minecraft:slowness", 5000), ("minecraft:fire_resistance", 1000)];

static INFO: ModuleInfo = ModuleInfo {
    name: "Potion Status",
    category: Category::Render,
    description: "Shows your currently active potion effects",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct PotionEffectsHud {
    positive: BoolValue,
    negative: BoolValue,
    background: BoolValue,
    /// Longest duration seen per effect, ticks.
    max_duration: Vec<(EffectKey, i32)>,
    max_text_width: f32,
}

impl Default for PotionEffectsHud {
    fn default() -> Self {
        Self {
            positive: BoolValue::new("Show Positive Effects", "Show Positive Effects", true),
            negative: BoolValue::new("Show Negative Effects", "Show Negative Effects", true),
            background: BoolValue::new("Render background", "Render background", true),
            max_duration: Vec::new(),
            max_text_width: 0.0,
        }
    }
}

/// Percent of the maximum left.
pub fn percent(duration: i32, max: i32) -> f32 {
    if max <= 0 { 100.0 } else { (duration as f32 / max as f32 * 100.0).clamp(0.0, 100.0) }
}

/// Green above 50 %, orange above 25 %, red below.
pub fn level_color(pct: f32) -> u32 {
    if pct > 50.0 { GREEN } else if pct > 25.0 { ORANGE } else { RED }
}

/// `mm:ss` from ticks.
pub fn time_text(ticks: i32) -> String {
    let s = ticks.max(0) / 20;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// Points of an arc from `start` degrees (0 = right, clockwise on screen) sweeping `sweep` degrees.
pub fn arc_points(centre: [f32; 2], radius: f32, start: f32, sweep: f32, steps: usize) -> Vec<[f32; 2]> {
    (0..=steps)
        .map(|i| {
            let a = (start + sweep * i as f32 / steps as f32).to_radians();
            [centre[0] + a.cos() * radius, centre[1] + a.sin() * radius]
        })
        .collect()
}

fn ring(draw: &mut dyn DrawContext, centre: [f32; 2], radius: f32, thickness: f32, start: f32, sweep: f32, argb: u32) {
    let steps = (sweep.abs() / 8.0).ceil().max(1.0) as usize;
    let outer = arc_points(centre, radius + thickness / 2.0, start, sweep, steps);
    let inner = arc_points(centre, radius - thickness / 2.0, start, sweep, steps);
    for i in 0..steps {
        draw.quad([outer[i], outer[i + 1], inner[i + 1], inner[i]], argb);
    }
}

fn effect_name(host: &dyn ClientHost, id: &str) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    host.translate(&format!("effect.{ns}.{path}")).unwrap_or_else(|| path.replace('_', " "))
}

struct Row {
    key: EffectKey,
    id: String,
    duration: i32,
}

fn draw_row(draw: &mut dyn DrawContext, frames: &Frames, host: &dyn ClientHost, at: [f32; 2], row: &Row, pct: f32) -> f32 {
    let (x, y) = (at[0], at[1]);
    let col = frames.alpha(level_color(pct));
    let centre = [x + 16.0, y + 17.0];
    ring(draw, centre, 10.6, 2.0, 0.0, 360.0, frames.alpha(0xC800_0000));
    if pct >= 100.0 {
        ring(draw, centre, 11.0, 2.5, 0.0, 360.0, col);
    } else {
        ring(draw, centre, 11.0, 2.0, 270.0, -(360.0 * pct / 100.0), col);
    }
    draw.fill([x + 30.0, y + 10.0, 11.5, 2.0], frames.alpha(with_alpha(0xFFFF_FFFF, 51)));
    let name = effect_name(host, &row.id);
    let time = time_text(row.duration);
    frame::text(draw, &name, [x + 35.0, y + 9.0], 0.85, frames.alpha(FOREGROUND), false);
    frame::text(draw, &time, [x + 35.0, y + 17.0], 0.85, col, true);
    let (_, path) = row.id.split_once(':').unwrap_or(("minecraft", &row.id));
    let sprite = format!("mob_effect/{path}");
    draw.sprite(&sprite, [0.0, 0.0, 18.0, 18.0], [x + 9.0, y + 10.0, 14.0, 14.0], Some(frames.alpha(0xFFFF_FFFF)));
    frame::text_width(draw, &name, 0.85).max(frame::text_width(draw, &time, 0.85))
}

impl Module for PotionEffectsHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.positive), ValueRef::Bool(&mut self.negative), ValueRef::Bool(&mut self.background)]
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.max_duration.clear();
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        let mut rows: Vec<Row> = me
            .living
            .effects(h)
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.show_icon)
            .map(|e| Row { key: e.id, id: e.id.id(h), duration: e.duration })
            .collect();
        let mut preview = false;
        if rows.is_empty() && cx.frames.editing {
            preview = true;
            for (id, ticks) in PREVIEW {
                if let Some(key) = host.effect_key(id) {
                    rows.push(Row { key, id: id.to_owned(), duration: ticks });
                    if !self.max_duration.iter().any(|(k, _)| *k == key) {
                        self.max_duration.push((key, 10_000));
                    }
                }
            }
        }
        if rows.is_empty() {
            self.max_duration.clear();
        }

        // Which rows show, and the maximum duration seen for each.
        let mut visible = Vec::new();
        for r in &rows {
            let harmful = r.key.category(h) == Some(EffectCategory::Harmful);
            if (!harmful && !self.positive.get()) || (harmful && !self.negative.get()) {
                self.max_duration.retain(|(k, _)| *k != r.key);
                continue;
            }
            match self.max_duration.iter_mut().find(|(k, _)| *k == r.key) {
                Some((_, m)) => *m = (*m).max(r.duration),
                None => self.max_duration.push((r.key, r.duration)),
            }
            visible.push(r);
        }
        self.max_duration.retain(|(k, _)| visible.iter().any(|r| r.key == *k));
        let count = self.max_duration.len();

        let height = if count == 0 { if preview || cx.frames.editing { 20.0 } else { 0.0 } } else { count as f32 * ROW + 2.0 };
        let size = [40.0 + self.max_text_width, height];
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [screen[0] - size[0] - 4.0, 60.0], size, screen);
        cx.frames.background(draw, [p[0], p[1], size[0], size[1]], self.background.get());

        let mut y = p[1];
        let mut widest = 0.0f32;
        for r in visible {
            let max = self.max_duration.iter().find(|(k, _)| *k == r.key).map_or(r.duration, |(_, m)| *m);
            widest = widest.max(draw_row(draw, &cx.frames, host, [p[0], y], r, percent(r.duration, max)));
            y += ROW;
        }
        self.max_text_width = widest;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds() {
        assert_eq!(level_color(100.0), GREEN);
        assert_eq!(level_color(50.0), ORANGE);
        assert_eq!(level_color(25.0), RED);
        assert_eq!(percent(500, 1000), 50.0);
        assert_eq!(percent(2000, 1000), 100.0);
        assert_eq!(percent(5, 0), 100.0);
    }

    #[test]
    fn time() {
        assert_eq!(time_text(0), "00:00");
        assert_eq!(time_text(20 * 75), "01:15");
        assert_eq!(time_text(-1), "00:00");
    }

    #[test]
    fn arc() {
        let p = arc_points([10.0, 10.0], 5.0, 270.0, -90.0, 2);
        assert!((p[0][0] - 10.0).abs() < 1e-4 && (p[0][1] - 5.0).abs() < 1e-4);
        assert!((p[2][0] - 5.0).abs() < 1e-4 && (p[2][1] - 10.0).abs() < 1e-4);
    }
}

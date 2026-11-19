//! Armor Status (`module/render/hud/ArmorStatusHudModule.java`, spec `render/hud/ArmorStatus.md`):
//! the four armour pieces with a durability percentage and bar.

use mod_api::{ClientHost, DrawContext, EquipmentSlot, Host, Identifier, ItemStack};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};
use crate::render::{gui, with_alpha};
use crate::ui::frame::{self, Frames, FOREGROUND, RED};

const FRAME: &str = "ArmorStatusFrame";
const SLOTS: [EquipmentSlot; 4] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];
const PREVIEW: [&str; 4] = ["minecraft:diamond_helmet", "minecraft:diamond_chestplate", "minecraft:diamond_leggings", "minecraft:diamond_boots"];
const BROKEN_MS: u64 = 4000;

static INFO: ModuleInfo = ModuleInfo {
    name: "Armor Status",
    category: Category::Render,
    description: "Shows your currently equipped armor, and its durability",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

#[derive(Default, Clone)]
struct Row {
    /// Percentage of the last stack seen (-1: no bar).
    low_tracked: bool,
    broken: bool,
    broken_since: u64,
}

pub struct ArmorStatusHud {
    compact: BoolValue,
    background: BoolValue,
    rows: [Row; 4],
}

impl Default for ArmorStatusHud {
    fn default() -> Self {
        Self {
            compact: BoolValue::new("Compact", "Compact", false),
            background: BoolValue::new("Render background", "Render background", true),
            rows: Default::default(),
        }
    }
}

/// `durability_percent`: -1 without a bar, 1 when nothing is left, 100 above full.
pub fn durability_percent(max: i64, damage: i64) -> i32 {
    if max <= 0 {
        return -1;
    }
    let remaining = max - damage;
    match remaining {
        0 => 1,
        r if r < 0 => 100,
        r => (r as f64 / max as f64 * 100.0).ceil() as i32,
    }
}

/// Frame size for `visible` rows.
pub fn frame_size(compact: bool, visible: usize) -> [f32; 2] {
    let item_height = if compact { 22.0 } else { 20.0 };
    let width = if compact { 26.0 } else { 54.0 };
    let ih = item_height + if compact { 2.0 } else { 0.0 };
    let height = if visible == 0 {
        0.0
    } else {
        (if visible == 1 { ih + 4.0 } else { visible as f32 * ih + 4.0 }) - if compact { 2.0 } else { 0.0 }
    };
    [width, height]
}

/// One row this frame: the stack to show (None while it is empty) and its percent.
struct Shown {
    stack: Option<ItemStack>,
    percent: i32,
    broken: bool,
}

impl ArmorStatusHud {
    fn update(&mut self, i: usize, stack: Option<ItemStack>, percent: i32, now: u64) -> Option<Shown> {
        let row = &mut self.rows[i];
        if stack.is_some() {
            row.broken_since = now;
            row.broken = false;
            row.low_tracked = percent >= 0 && percent <= 2;
        } else if row.low_tracked {
            row.broken = true;
            row.low_tracked = false;
        }
        if row.broken && now.saturating_sub(row.broken_since) >= BROKEN_MS {
            row.broken = false;
            return None;
        }
        if stack.is_none() && !row.broken {
            return None;
        }
        Some(Shown { stack, percent, broken: row.broken })
    }
}

fn bar(draw: &mut dyn DrawContext, frames: &Frames, at: [f32; 2], ratio: f32) {
    gui::rounded_rect(draw, [at[0], at[1], 20.0, 1.5], 0.5, frames.alpha(0x9900_0000));
    if ratio > 0.0 {
        gui::rounded_rect(draw, [at[0], at[1], 20.0 * ratio, 1.5], 0.5, frames.alpha(frame::durability_color(ratio)));
    }
}

impl Module for ArmorStatusHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.compact), ValueRef::Bool(&mut self.background)]
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        let now = host.millis();
        let compact = self.compact.get();
        let item_height = if compact { 22.0 } else { 20.0 };

        let worn: Vec<Option<ItemStack>> = SLOTS.iter().map(|s| me.living.equipment(h, *s)).collect();
        let preview = cx.frames.editing && worn.iter().all(Option::is_none);
        let mut shown: Vec<Shown> = Vec::new();
        for i in 0..4 {
            let stack = if preview {
                Identifier::parse_namespaced(PREVIEW[i]).and_then(|id| host.item_key(&id)).map(ItemStack::of)
            } else {
                worn[i].clone()
            };
            let percent = stack
                .as_ref()
                .map_or(-1, |s| durability_percent(host.max_damage(s.item()).map_or(0, i64::from), i64::from(s.damage())));
            if let Some(row) = self.update(i, stack, percent, now) {
                shown.push(row);
            }
        }

        let size = frame_size(compact, shown.len());
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [4.0, screen[1] * 0.5 - 40.0], size, screen);
        cx.frames.background(draw, [p[0], p[1], size[0], size[1]], self.background.get());
        let fg = cx.frames.alpha(FOREGROUND);
        let faint = cx.frames.alpha(with_alpha(0xFFFF_FFFF, 51));
        let count = shown.len();
        let mut y = p[1] + 2.0;
        for (n, row) in shown.iter().enumerate() {
            let x = p[0] + 2.0;
            let last = n + 1 == count;
            let ratio = (row.percent.max(0) as f32 / 100.0).clamp(0.0, 1.0);
            if row.percent >= 0 && ratio < 0.1 && !row.broken {
                let strength = (0.1 - ratio) / 0.1;
                let alpha = (30.0 + 30.0 * strength) as u8;
                draw.fill([x - 2.0, y, size[0], item_height], cx.frames.alpha(0x00FA_3239 | (u32::from(alpha) << 24)));
            }
            if row.broken {
                draw.fill([x - 2.0, y, size[0], item_height], cx.frames.alpha(0x78FA_3239));
                let (tx, ty) = if compact { (x + 4.0, y + 3.0) } else { (x + 26.0, y + 5.0) };
                frame::text(draw, "0%", [tx, ty], 0.85, cx.frames.alpha(RED), false);
                if !compact {
                    draw.fill([x + 20.0, y + 4.0, 12.0, 2.0], cx.frames.alpha(RED));
                }
            } else if let Some(stack) = &row.stack {
                let icon_at = if compact { [x + 3.0, y] } else { [x + 2.0, y + 2.0] };
                draw.item_stack(stack, icon_at, 16.0);
                if compact {
                    if row.percent >= 0 {
                        bar(draw, &cx.frames, [x + 1.0, y + 17.0], ratio);
                    }
                    if !last {
                        draw.fill([x + 7.0, y + 23.0, 8.0, 2.0], faint);
                    }
                } else {
                    draw.fill([x + 20.0, y + 4.0, 12.0, 2.0], faint);
                    if row.percent >= 0 {
                        frame::text(draw, &format!("{}%", row.percent), [x + 26.0, y + 5.0], 0.85, fg, false);
                        bar(draw, &cx.frames, [x + 26.0, y + 13.0], ratio);
                    }
                }
            }
            y += item_height + if compact { 2.0 } else { 0.0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent() {
        assert_eq!(durability_percent(0, 0), -1);
        assert_eq!(durability_percent(100, 100), 1);
        assert_eq!(durability_percent(100, 120), 100);
        assert_eq!(durability_percent(363, 1), 100);
        assert_eq!(durability_percent(100, 99), 1);
        assert_eq!(durability_percent(100, 50), 50);
    }

    #[test]
    fn sizes() {
        assert_eq!(frame_size(false, 0), [54.0, 0.0]);
        assert_eq!(frame_size(false, 1), [54.0, 24.0]);
        assert_eq!(frame_size(false, 4), [54.0, 84.0]);
        assert_eq!(frame_size(true, 4), [26.0, 98.0]);
        assert_eq!(frame_size(true, 1), [26.0, 26.0]);
    }

    #[test]
    fn broken_state() {
        let mut m = ArmorStatusHud::default();
        let stack = None::<ItemStack>;
        m.rows[0].low_tracked = true;
        assert!(m.update(0, stack.clone(), -1, 100).is_some());
        assert!(m.rows[0].broken);
        assert!(m.update(0, stack.clone(), -1, 100 + BROKEN_MS).is_none());
        assert!(m.update(0, stack, -1, 6000).is_none());
    }
}

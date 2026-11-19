//! Clock (`module/render/hud/ClockHudModule.java`, spec `render/hud/Clock.md`): analog or digital
//! wall-clock time. The std library has no time zone, so the local offset is read from the TZif
//! file `/etc/localtime` (UTC when it is missing).

use mod_api::{ClientHost, DrawContext};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ModeValue, ValueRef};
use crate::render::gui;
use crate::ui::frame::{self, FOREGROUND};

const FRAME: &str = "ClockFrame";
/// Theme `J.O`.
const HAND: u32 = 0xFF06_A17E;

static INFO: ModuleInfo = ModuleInfo {
    name: "Clock",
    category: Category::Render,
    description: "Draws a clock with the current real-world time",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct ClockHud {
    clock_type: ModeValue,
    show_date: BoolValue,
    hour24: BoolValue,
    background: BoolValue,
    offset: Option<(u64, i64)>,
}

impl Default for ClockHud {
    fn default() -> Self {
        Self {
            clock_type: ModeValue::new("Clock Type", "Clock Type", &["Analog", "Digital"], 0),
            show_date: BoolValue::new("Clock Type-Show date", "Show date", true),
            hour24: BoolValue::new("24 Hour Time", "24 Hour Time", false),
            background: BoolValue::new("Render background", "Render background", true),
            offset: None,
        }
    }
}

/// A broken-down local time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    pub hour: u32,
    pub minute: u32,
    /// 0 = Monday.
    pub weekday: u32,
    pub day: u32,
    pub month: u32,
}

/// Civil date from days since 1970-01-01.
fn civil(days: i64) -> (u32, u32) {
    let z = days + 719_468;
    
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (month, day)
}

pub fn local_time(unix_secs: i64, offset_secs: i64) -> Local {
    let t = unix_secs + offset_secs;
    let days = t.div_euclid(86_400);
    let sod = t.rem_euclid(86_400);
    let (month, day) = civil(days);
    Local {
        hour: (sod / 3600) as u32,
        minute: (sod % 3600 / 60) as u32,
        weekday: (days + 3).rem_euclid(7) as u32,
        day,
        month,
    }
}

/// The UTC offset in seconds at `unix_secs` from TZif (version 1 block) bytes.
pub fn tzif_offset(data: &[u8], unix_secs: i64) -> Option<i64> {
    if data.len() < 44 || &data[..4] != b"TZif" {
        return None;
    }
    let be = |at: usize| -> Option<i64> { Some(i64::from(i32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))) };
    let (isutc, isstd, leap, timecnt, typecnt) = (be(20)?, be(24)?, be(28)?, be(32)? as usize, be(36)? as usize);
    let _ = (isutc, isstd, leap);
    let times = 44;
    let idxs = times + timecnt * 4;
    let types = idxs + timecnt;
    if typecnt == 0 {
        return None;
    }
    let ttoff = |i: usize| be(types + i * 6);
    let mut chosen = None;
    for i in 0..timecnt {
        if be(times + i * 4)? <= unix_secs {
            chosen = Some(*data.get(idxs + i)? as usize);
        } else {
            break;
        }
    }
    ttoff(chosen.unwrap_or(0).min(typecnt - 1))
}

fn utc_offset(unix_secs: i64) -> i64 {
    std::fs::read("/etc/localtime").ok().and_then(|d| tzif_offset(&d, unix_secs)).unwrap_or(0)
}

/// Hour text as drawn: 24-hour, or 12-hour with 0 as 12.
pub fn hour_text(hour: u32, h24: bool) -> String {
    let h = if h24 { hour } else if hour > 12 { hour - 12 } else if hour == 0 { 12 } else { hour };
    format!("{h:02}")
}

pub fn meridiem(hour: u32) -> &'static str {
    if hour >= 12 { "pm" } else { "am" }
}

const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

impl ClockHud {
    fn now_local(&mut self) -> Local {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        // The offset changes rarely: re-read it every five minutes.
        let off = match self.offset {
            Some((at, off)) if (secs as u64).saturating_sub(at) < 300 => off,
            _ => {
                let off = utc_offset(secs);
                self.offset = Some((secs as u64, off));
                off
            }
        };
        local_time(secs, off)
    }
}

impl Module for ClockHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.clock_type),
            ValueRef::Bool(&mut self.show_date),
            ValueRef::Bool(&mut self.hour24),
            ValueRef::Bool(&mut self.background),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Clock Type-Show date" || self.clock_type.is("Digital")
    }

    fn hud(&mut self, _host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let t = self.now_local();
        let h24 = self.hour24.get();
        let digital = self.clock_type.is("Digital");
        let date = self.show_date.get();
        let size = if digital {
            [70.0 + if date { 24.0 } else { 0.0 } + if h24 { 0.0 } else { 12.0 }, 32.0]
        } else {
            [70.0, 65.0]
        };
        let screen = draw.size();
        let p = cx.frames.place(FRAME, [screen[0] - size[0] - 4.0, screen[1] - size[1] - 24.0], size, screen);
        cx.frames.background(draw, [p[0], p[1], size[0], size[1]], self.background.get());
        let fg = cx.frames.alpha(FOREGROUND);
        let (x, y) = (p[0], p[1]);
        let hour = hour_text(t.hour, h24);
        let minute = format!("{:02}", t.minute);
        let weekday = DAYS[t.weekday as usize % 7];
        let w = |d: &mut dyn DrawContext, s: &str, k: f32| frame::text_width(&*d, s, k);
        let shadow = !self.background.get();
        if digital {
            let (big, small) = (3.0, 1.0);
            let wh = w(draw, &hour, big);
            frame::text(draw, &hour, [x - wh + 30.0, y + 2.0], big, fg, shadow);
            draw.fill([x + 34.0, y + 15.0, 2.0, 2.0], fg);
            frame::text(draw, &minute, [x + 39.0, y + 2.0], big, fg, shadow);
            if !h24 {
                let wm = w(draw, &minute, big);
                frame::text(draw, meridiem(t.hour), [x + 39.0 + wm, y + 18.0], small, fg, shadow);
            }
            if date {
                let d = format!("{:02} / {:02}", t.day, t.month);
                let (wd, ww) = (w(draw, &d, small), w(draw, weekday, small));
                let xd = x + size[0] - wd - 6.0;
                frame::text(draw, &d, [xd, y + 7.0], small, fg, shadow);
                frame::text(draw, weekday, [xd + wd - ww, y + 15.0], small, fg, shadow);
            }
        } else {
            let (big, small) = (2.8, 0.85);
            let (cxp, cyp) = (x + size[0] / 2.0, y + size[1] / 2.0);
            for t_i in 0..24 {
                if matches!(t_i, 8 | 9 | 10 | 14 | 15 | 16 | 20 | 21 | 22) {
                    continue;
                }
                let a = (t_i as f32 * 15.0 - 90.0).to_radians();
                draw.fill([a.cos() * 25.0 + cxp - 1.0, a.sin() * 25.0 + cyp, 1.0, 1.0], fg);
            }
            let angle = hour.parse::<f32>().unwrap_or(0.0) * 30.0 + minute.parse::<f32>().unwrap_or(0.0) / 2.0;
            let a = (angle - 90.0).to_radians();
            gui::line(draw, [cxp, cyp], [a.cos() * 26.0 + cxp, a.sin() * 26.0 + cyp], 1.8, cx.frames.alpha(HAND));
            let (right, bottom) = (x + size[0], y + size[1]);
            let (hb, hs) = (frame::line_height(big), frame::line_height(small));
            let (wh, wm) = (w(draw, &hour, big), w(draw, &minute, big));
            frame::text(draw, &hour, [x - wh + 28.0, y + 5.0], big, fg, shadow);
            frame::text(draw, &minute, [right - wm - 5.0, bottom - hb - 8.0], big, fg, shadow);
            frame::text(draw, weekday, [x + 10.0, bottom - hs - 16.0], small, fg, shadow);
            frame::text(draw, &format!("{:02}/{:02}", t.day, t.month), [x + 10.0, bottom - hs - 8.0], small, fg, shadow);
            if !h24 {
                let m = meridiem(t.hour);
                let wm = w(draw, m, small);
                frame::text(draw, m, [right - wm - 5.0, y + 5.0], small, fg, shadow);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_time_known_instant() {
        // 2024-03-05 (Tuesday) 14:07:09 UTC.
        let t = local_time(1_709_647_629, 0);
        assert_eq!((t.hour, t.minute, t.day, t.month, t.weekday), (14, 7, 5, 3, 1));
        let t = local_time(1_709_647_629, 3600 * 10);
        assert_eq!((t.hour, t.day, t.weekday), (0, 6, 2));
    }

    #[test]
    fn hour_formats() {
        assert_eq!(hour_text(0, false), "12");
        assert_eq!(hour_text(13, false), "01");
        assert_eq!(hour_text(13, true), "13");
        assert_eq!(meridiem(12), "pm");
        assert_eq!(meridiem(0), "am");
    }

    #[test]
    fn tzif() {
        // One transition at t=100 to type 1 (+3600), type 0 is +0.
        let mut d = b"TZif".to_vec();
        d.resize(20, 0);
        for n in [0i32, 0, 0, 1, 2, 0] {
            d.extend(n.to_be_bytes());
        }
        d.extend(100i32.to_be_bytes());
        d.push(1);
        d.extend([0, 0, 0, 0, 0, 0]);
        d.extend([0, 0, 14, 16, 0, 0]);
        assert_eq!(tzif_offset(&d, 50), Some(0));
        assert_eq!(tzif_offset(&d, 150), Some(3600));
        assert_eq!(tzif_offset(b"nope", 0), None);
    }
}

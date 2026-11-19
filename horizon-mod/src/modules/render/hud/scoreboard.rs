//! Scoreboard (`module/render/hud/ScoreboardHudModule.java`, spec `render/hud/Scoreboard.md`):
//! Vape's own sidebar, with score numbers and text replacements.
//!
//! The drawing and the text logic are done, but the module draws nothing yet: the SDK has no
//! scoreboard read (objective, scores, team formatting) and no hook that cancels vanilla's sidebar
//! (`gui_layer_pre` could, but `Module` has no method for it). `Sidebar` is what a host read would
//! fill in. The `Replace scoreboard text` string map has no value type in `core::value` either.

use mod_api::{ClientHost, DrawContext};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ValueRef};
use crate::ui::frame::FOREGROUND;

const FRAME: &str = "Scoreboard";
const ROW_H: f32 = 9.0;
const MAX_ROWS: usize = 15;

static INFO: ModuleInfo = ModuleInfo {
    name: "Scoreboard",
    category: Category::Render,
    description: "Allows you to edit the Minecraft scoreboard",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

/// The sidebar objective as the module draws it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sidebar {
    pub title: String,
    /// `(team formatted owner, score)` in the order the objective lists them.
    pub scores: Vec<(String, i32)>,
}

pub struct ScoreboardHud {
    show_numbers: BoolValue,
    background: BoolValue,
    /// Find/replace pairs, applied in order.
    pub replacements: Vec<(String, String)>,
    /// Set by whatever reads the objective.
    pub sidebar: Option<Sidebar>,
}

impl Default for ScoreboardHud {
    fn default() -> Self {
        Self {
            show_numbers: BoolValue::new("Show score numbers", "Show score numbers", false),
            background: BoolValue::new("Render background", "Render background", true),
            replacements: Vec::new(),
            sidebar: None,
        }
    }
}

/// `replace_text`: the first case-insensitive match of `search` in the visible text (without `§x`
/// codes and chars above 1000) replaces its span in `formatted`. A one-char match is left alone
/// (a quirk of the original).
pub fn replace_text(search: &str, formatted: &str, replacement: &str) -> String {
    let chars: Vec<char> = formatted.chars().collect();
    let mut visible: Vec<(usize, char)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '§' {
            i += 2;
            continue;
        }
        if (chars[i] as u32) <= 1000 {
            visible.push((i, chars[i]));
        }
        i += 1;
    }
    let needle: Vec<char> = search.to_lowercase().chars().collect();
    if needle.is_empty() || needle.len() > visible.len() {
        return formatted.to_owned();
    }
    let hay: Vec<char> = visible.iter().flat_map(|(_, c)| c.to_lowercase()).collect();
    if hay.len() != visible.len() {
        return formatted.to_owned();
    }
    let Some(at) = hay.windows(needle.len()).position(|w| w == needle.as_slice()) else { return formatted.to_owned() };
    let (start, end) = (visible[at].0, visible[at + needle.len() - 1].0);
    if end <= start {
        return formatted.to_owned();
    }
    let mut out: String = chars[..start].iter().collect();
    out.push_str(replacement);
    out.extend(chars[end + 1..].iter());
    out
}

fn apply(replacements: &[(String, String)], text: &str) -> String {
    replacements.iter().fold(text.to_owned(), |t, (find, with)| replace_text(find, &t, with))
}

/// The rows to draw: owners starting with `#` are dropped, and only the last 15 are kept.
pub fn visible_scores(scores: &[(String, i32)]) -> Vec<&(String, i32)> {
    let all: Vec<_> = scores.iter().filter(|(owner, _)| !owner.starts_with('#')).collect();
    let skip = all.len().saturating_sub(MAX_ROWS);
    all.into_iter().skip(skip).collect()
}

impl ScoreboardHud {
    /// `renderScoreboard`: draws the sidebar with its top-left at `at`, returns `[width, height]`.
    pub fn render(&self, draw: &mut dyn DrawContext, at: [f32; 2], backgrounds: bool) -> [f32; 2] {
        let Some(side) = &self.sidebar else { return [0.0, 0.0] };
        let rows = visible_scores(&side.scores);
        let numbers = self.show_numbers.get();
        let text_w = |d: &dyn DrawContext, s: &str| d.text_width(s);
        let mut width = text_w(draw, &side.title);
        for (owner, score) in &rows {
            let line = if numbers { format!("{owner}: §c{score}") } else { format!("{owner}:") };
            width = width.max(text_w(draw, &line));
        }
        let n = rows.len();
        let bottom = (at[1] + n as f32 * ROW_H).trunc() + 8.0;
        let left = at[0].trunc() + 1.0;
        for (i, (owner, score)) in rows.iter().enumerate() {
            let i = i + 1;
            let y = bottom - i as f32 * ROW_H;
            let name = apply(&self.replacements, owner);
            if backgrounds {
                draw.fill([left - 2.0, y, width + 2.0, ROW_H], 0x5000_0000);
            }
            draw.text(&name, [left, y], FOREGROUND, true);
            if numbers {
                let s = format!("§c{score}");
                let w = text_w(draw, &s);
                draw.text(&s, [left + width - w, y], 0xFFFF_5555, true);
            }
            if i == n {
                let title = apply(&self.replacements, &side.title);
                if backgrounds {
                    draw.fill([left - 2.0, y - ROW_H - 1.0, width + 2.0, ROW_H], 0x6000_0000);
                    draw.fill([left - 2.0, y - 1.0, width + 2.0, 1.0], 0x5000_0000);
                }
                let tw = text_w(draw, &title);
                draw.text(&title, [left + width / 2.0 - tw / 2.0, y - ROW_H], FOREGROUND, true);
            }
        }
        [width, n as f32 * ROW_H + 5.0]
    }
}

impl Module for ScoreboardHud {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Bool(&mut self.show_numbers), ValueRef::Bool(&mut self.background)]
    }

    fn hud(&mut self, _host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        // The frame is `width + 2` by `height`; its size is known only after drawing, so it
        // is placed with the previous size.
        let screen = draw.size();
        let last = cx.frames.get(FRAME);
        let at = last.unwrap_or([screen[0] - 120.0, screen[1] / 2.0 - 40.0]);
        let backgrounds = self.background.get();
        let [w, h] = self.render(draw, at, backgrounds);
        if w > 0.0 {
            cx.frames.place(FRAME, at, [w + 2.0, h], screen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_plain_and_coloured() {
        assert_eq!(replace_text("hypixel", "WWW.HYPIXEL.NET", "Vape"), "WWW.Vape.NET");
        assert_eq!(replace_text("hy", "§6WWW.§eHYPIXEL.NET", "X"), "§6WWW.§eXPIXEL.NET");
        assert_eq!(replace_text("pix", "§eHY§cPIXEL", "-"), "§eHY§c-EL");
    }

    #[test]
    fn replace_edge_cases() {
        assert_eq!(replace_text("", "abc", "x"), "abc");
        assert_eq!(replace_text("b", "abc", "x"), "abc");
        assert_eq!(replace_text("zz", "abc", "x"), "abc");
        assert_eq!(replace_text("bc", "abc", ""), "a");
    }

    #[test]
    fn rows_are_filtered_and_capped() {
        let mut v: Vec<(String, i32)> = (0..20).map(|i| (format!("p{i}"), i)).collect();
        v.push(("#hidden".into(), 1));
        let rows = visible_scores(&v);
        assert_eq!(rows.len(), 15);
        assert_eq!(rows[0].0, "p5");
        assert_eq!(rows[14].0, "p19");
    }
}

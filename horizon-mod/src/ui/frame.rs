//! HUD frames (spec `render/hud/_shared.md`): where each HUD module draws, its background, the
//! alpha rule and scaled text. Positions are saved in `hud.json` by frame id
//! (`"ArmorStatusFrame"`), and frames can be dragged while the click GUI is open.

use std::collections::HashMap;

use mod_api::client::hud_layout::PoseOp;
use mod_api::serde_json::{self, Value as Json, json};
use mod_api::{ConfigFiles, ConfigPath, DrawContext, GuiDraw, Text};

use crate::render::with_alpha;

/// Theme background `J.i`, (26, 25, 26) at alpha 102.
pub const BACKGROUND: u32 = 0x661A_191A;
pub const FOREGROUND: u32 = 0xFFFF_FFFF;
/// Theme colours used by several HUD specs.
pub const GREEN: u32 = 0xFF05_8669;
pub const RED: u32 = 0xFFFA_3238;
pub const ORANGE: u32 = 0xFFEC_812C;
pub const LIGHT: u32 = 0xFFD1_D1D1;
pub const GREY: u32 = 0xFFA3_A3A3;

/// `applyDefaultEditorAlpha`: colours drawn during gameplay keep this share of their alpha.
/// Taken literally from the recovered code (40 %); the branch may be inverted there. One place to
/// change after checking in game.
pub const GAMEPLAY_ALPHA: f32 = 0.40;

const FILE: &str = "hud.json";

#[derive(Default)]
pub struct Frames {
    pos: HashMap<String, [f32; 2]>,
    /// Frames drawn this frame, `(id, [x, y, w, h])`, for dragging in the click GUI.
    pub drawn: Vec<(&'static str, [f32; 4])>,
    /// The click GUI is open: frames draw at full alpha (the "editor" context).
    pub editing: bool,
    pub dirty: bool,
}

impl Frames {
    /// The frame's top-left this frame, kept on screen; records the rect for dragging.
    pub fn place(&mut self, id: &'static str, default: [f32; 2], size: [f32; 2], screen: [f32; 2]) -> [f32; 2] {
        let p = self.pos.get(id).copied().unwrap_or(default);
        let p = [p[0].clamp(0.0, (screen[0] - size[0]).max(0.0)), p[1].clamp(0.0, (screen[1] - size[1]).max(0.0))];
        self.drawn.push((id, [p[0], p[1], size[0], size[1]]));
        p
    }

    pub fn set(&mut self, id: &str, pos: [f32; 2]) {
        self.pos.insert(id.to_owned(), pos);
        self.dirty = true;
    }

    pub fn get(&self, id: &str) -> Option<[f32; 2]> {
        self.pos.get(id).copied()
    }

    /// The colour as the HUD draws it now (the alpha rule).
    pub fn alpha(&self, argb: u32) -> u32 {
        if self.editing {
            return argb;
        }
        let a = ((argb >> 24) & 0xFF) as f32 * GAMEPLAY_ALPHA;
        with_alpha(argb, a.round() as u8)
    }

    /// The frame background, when `show` (the module's `Render background`) and it has height.
    pub fn background(&self, draw: &mut dyn DrawContext, rect: [f32; 4], show: bool) {
        if show && rect[3] > 0.0 {
            draw.fill(rect, self.alpha(BACKGROUND));
        }
    }

    pub fn load(&mut self, files: &dyn ConfigFiles) {
        let Ok(path) = ConfigPath::new(FILE) else { return };
        let Some(j) = files.read(&path).ok().and_then(|b| serde_json::from_slice::<Json>(&b).ok()) else { return };
        if let Some(obj) = j.as_object() {
            for (id, v) in obj {
                if let (Some(x), Some(y)) = (v.get("x").and_then(Json::as_f64), v.get("y").and_then(Json::as_f64)) {
                    self.pos.insert(id.clone(), [x as f32, y as f32]);
                }
            }
        }
    }

    pub fn save(&mut self, files: &dyn ConfigFiles) {
        let obj: serde_json::Map<String, Json> =
            self.pos.iter().map(|(id, p)| (id.clone(), json!({ "x": p[0], "y": p[1] }))).collect();
        if let (Ok(path), Ok(text)) = (ConfigPath::new(FILE), serde_json::to_vec_pretty(&Json::Object(obj))) {
            let _ = files.write(&path, &text);
        }
        self.dirty = false;
    }
}

/// Vape draws HUD text with its own font at `scale`; vanilla text at `scale * 16 / 9` stands in
/// (vanilla line height 9). `[x, y]` is the top-left.
pub fn text(draw: &mut dyn DrawContext, s: &str, at: [f32; 2], scale: f32, color: u32, shadow: bool) {
    let k = scale * 16.0 / 9.0;
    let ops = [
        GuiDraw::Push(vec![PoseOp::Translate(at[0], at[1]), PoseOp::Scale(k, k)]),
        GuiDraw::Text { text: Text::literal(s.to_owned()), x: 0, y: 0, color, shadow },
        GuiDraw::Pop,
    ];
    let _ = draw.gui_paint(&ops);
}

/// Width of `s` drawn by [`text`] at `scale`.
pub fn text_width(draw: &dyn DrawContext, s: &str, scale: f32) -> f32 {
    draw.text_width(s) * scale * 16.0 / 9.0
}

/// Height of a line drawn by [`text`] at `scale`.
pub fn line_height(scale: f32) -> f32 {
    9.0 * scale * 16.0 / 9.0
}

/// `RenderUtils.q(ratio, true)`: red at 0, yellow at 0.5, green (5,134,105) at 1.
pub fn durability_color(ratio: f32) -> u32 {
    let t = ratio.clamp(0.0, 1.0);
    let (a, b, f) = if t < 0.5 { ((255.0, 0.0, 0.0), (255.0, 255.0, 0.0), t * 2.0) } else { ((255.0, 255.0, 0.0), (5.0, 134.0, 105.0), (t - 0.5) * 2.0) };
    let ch = |x: f32, y: f32| (x + (y - x) * f).round() as u32;
    0xFF00_0000 | (ch(a.0, b.0) << 16) | (ch(a.1, b.1) << 8) | ch(a.2, b.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_rule_and_gradient() {
        let f = Frames::default();
        assert_eq!(f.alpha(0xFFFF_FFFF) >> 24, 102);
        assert_eq!(durability_color(0.0), 0xFFFF_0000);
        assert_eq!(durability_color(0.5), 0xFFFF_FF00);
        assert_eq!(durability_color(1.0), GREEN);
    }

    #[test]
    fn place_clamps_on_screen() {
        let mut f = Frames::default();
        f.set("A", [500.0, -3.0]);
        assert_eq!(f.place("A", [0.0, 0.0], [50.0, 20.0], [320.0, 240.0]), [270.0, 0.0]);
        assert_eq!(f.drawn.len(), 1);
    }
}

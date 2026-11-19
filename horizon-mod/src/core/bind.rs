//! Key binds: input names (`key.keyboard.r`, `key.mouse.4`) and a toggle or held mode.

use super::keys;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BindMode {
    #[default]
    Toggle,
    /// Enabled while the key is held (`BindActivationMode.HELD`).
    Held,
}

impl BindMode {
    pub fn json_name(self) -> &'static str {
        match self {
            BindMode::Toggle => "TOGGLE",
            BindMode::Held => "HELD",
        }
    }
    pub fn from_json(name: &str) -> BindMode {
        if name.eq_ignore_ascii_case("HELD") { BindMode::Held } else { BindMode::Toggle }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Bind {
    pub keys: Vec<String>,
    pub mode: BindMode,
    pub default_key: Option<&'static str>,
}

impl Bind {
    pub fn with_default(default_key: Option<&'static str>) -> Self {
        Self { keys: default_key.map(str::to_owned).into_iter().collect(), mode: BindMode::Toggle, default_key }
    }

    pub fn is_default(&self) -> bool {
        self.mode == BindMode::Toggle
            && match self.default_key {
                Some(k) => self.keys.len() == 1 && self.keys[0] == k,
                None => self.keys.is_empty(),
            }
    }

    pub fn label(&self) -> String {
        self.keys.iter().map(|k| keys::short_label(k)).collect::<Vec<_>>().join("+")
    }
}

/// GLFW key → Windows virtual-key code, as Vape's `GlfwToVirtualKeyCodeMap` maps them. Letters and
/// digits are the same in both.
const GLFW_TO_VK: &[(i32, i32)] = &[
    (32, 32), (39, 222), (44, 188), (45, 189), (46, 190), (47, 191), (59, 186), (61, 187), (91, 219),
    (92, 220), (93, 221), (96, 192), (256, 27), (257, 13), (258, 9), (259, 8), (260, 45), (261, 46),
    (262, 39), (263, 37), (264, 40), (265, 38), (266, 33), (267, 34), (268, 36), (269, 35), (280, 20),
    (281, 145), (282, 144), (283, 44), (284, 19), (330, 110), (331, 111), (332, 106), (333, 109),
    (334, 107), (340, 160), (341, 162), (342, 164), (344, 161), (345, 163), (346, 165),
];

fn glfw_to_vk(glfw: i32) -> Option<i32> {
    match glfw {
        48..=57 | 65..=90 => Some(glfw),
        290..=313 => Some(glfw - 290 + 112),
        320..=329 => Some(glfw - 320 + 96),
        _ => GLFW_TO_VK.iter().find(|(g, _)| *g == glfw).map(|(_, v)| *v),
    }
}

fn vk_to_glfw(vk: i32) -> Option<i32> {
    match vk {
        48..=57 | 65..=90 => Some(vk),
        112..=135 => Some(vk - 112 + 290),
        96..=105 => Some(vk - 96 + 320),
        _ => GLFW_TO_VK.iter().find(|(_, v)| *v == vk).map(|(g, _)| *g),
    }
}

/// A Vape bind code (`keybinds_2`, `BindValue`): positive = Windows virtual-key code, negative =
/// mouse button `code + 100`, 0 and 27 (Escape) unbound.
pub fn vape_code_to_name(code: i64) -> Option<String> {
    let code = i32::try_from(code).ok()?;
    match code {
        0 | 27 => None,
        c if c < 0 => keys::mouse_button_name(c + 100).map(str::to_owned),
        c => keys::glfw_key_name(vk_to_glfw(c)?).map(str::to_owned),
    }
}

/// The reverse, for writing profiles Vape can read back.
pub fn name_to_vape_code(name: &str) -> Option<i64> {
    if let Some(rest) = name.strip_prefix("key.mouse.") {
        let button = match rest {
            "left" => 0,
            "right" => 1,
            "middle" => 2,
            n => n.parse::<i64>().ok()? - 1,
        };
        return Some(button - 100);
    }
    let glfw = (0..=348).find(|c| keys::glfw_key_name(*c) == Some(name))?;
    glfw_to_vk(glfw).map(i64::from)
}

/// Legacy `keybinds` entries: LWJGL2 DirectInput scancodes, converted to virtual-key codes by
/// `KeyboardCodeUtil.convertLegacyKeyCode`. Negative (mouse) entries pass through.
pub fn legacy_to_vape_code(code: i64) -> i64 {
    if code < 0 {
        return code;
    }
    const QWERTY: [i64; 10] = [81, 87, 69, 82, 84, 89, 85, 73, 79, 80];
    const ASDF: [i64; 9] = [65, 83, 68, 70, 71, 72, 74, 75, 76];
    const ZXCV: [i64; 7] = [90, 88, 67, 86, 66, 78, 77];
    match code {
        1 => 27,
        2..=10 => code - 2 + 49,
        11 => 48,
        12 => 189,
        13 => 187,
        14 => 8,
        15 => 9,
        16..=25 => QWERTY[(code - 16) as usize],
        26 => 219,
        27 => 221,
        28 | 156 => 13,
        29 => 162,
        30..=38 => ASDF[(code - 30) as usize],
        39 | 146 => 186,
        40 => 222,
        41 => 192,
        42 => 160,
        43 => 220,
        44..=50 => ZXCV[(code - 44) as usize],
        51 | 179 => 188,
        52 => 190,
        53 => 191,
        54 => 161,
        55 => 106,
        56 => 164,
        57 => 32,
        58 => 20,
        59..=68 => code - 59 + 112,
        69 => 144,
        70 => 145,
        71..=73 => code - 71 + 103,
        74 => 109,
        75..=77 => code - 75 + 100,
        78 => 107,
        79..=81 => code - 79 + 97,
        82 => 96,
        83 => 110,
        87 => 122,
        88 => 123,
        100..=105 => code - 100 + 124,
        112 => 21,
        113 => 130,
        121 => 28,
        123 => 29,
        141 => 146,
        157 => 163,
        184 => 165,
        197 => 19,
        199 => 36,
        200 => 38,
        201 => 33,
        203 => 37,
        205 => 39,
        207 => 35,
        208 => 40,
        209 => 34,
        210 => 45,
        211 => 46,
        218 => 12,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vape_codes_round_trip() {
        assert_eq!(vape_code_to_name(82).as_deref(), Some("key.keyboard.r"));
        assert_eq!(vape_code_to_name(161).as_deref(), Some("key.keyboard.right.shift"));
        assert_eq!(vape_code_to_name(115).as_deref(), Some("key.keyboard.f4"));
        assert_eq!(vape_code_to_name(-97).as_deref(), Some("key.mouse.4"));
        assert_eq!(vape_code_to_name(27), None);
        assert_eq!(name_to_vape_code("key.mouse.4"), Some(-97));
        assert_eq!(name_to_vape_code("key.keyboard.right.shift"), Some(161));
        assert_eq!(legacy_to_vape_code(19), 82); // R
        assert_eq!(legacy_to_vape_code(54), 161); // right shift
    }
}

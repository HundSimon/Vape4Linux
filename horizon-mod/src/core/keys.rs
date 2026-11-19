//! Key names as Horizon's input hooks spell them (`key.keyboard.f8`, `key.mouse.left`), and the GLFW
//! codes Vape profiles store.

/// The input name of a GLFW key code, as Minecraft's `InputConstants` names it.
pub fn glfw_key_name(code: i32) -> Option<&'static str> {
    Some(match code {
        32 => "key.keyboard.space",
        39 => "key.keyboard.apostrophe",
        44 => "key.keyboard.comma",
        45 => "key.keyboard.minus",
        46 => "key.keyboard.period",
        47 => "key.keyboard.slash",
        48..=57 => DIGITS[(code - 48) as usize],
        59 => "key.keyboard.semicolon",
        61 => "key.keyboard.equal",
        65..=90 => LETTERS[(code - 65) as usize],
        91 => "key.keyboard.left.bracket",
        92 => "key.keyboard.backslash",
        93 => "key.keyboard.right.bracket",
        96 => "key.keyboard.grave.accent",
        161 => "key.keyboard.world.1",
        162 => "key.keyboard.world.2",
        256 => "key.keyboard.escape",
        257 => "key.keyboard.enter",
        258 => "key.keyboard.tab",
        259 => "key.keyboard.backspace",
        260 => "key.keyboard.insert",
        261 => "key.keyboard.delete",
        262 => "key.keyboard.right",
        263 => "key.keyboard.left",
        264 => "key.keyboard.down",
        265 => "key.keyboard.up",
        266 => "key.keyboard.page.up",
        267 => "key.keyboard.page.down",
        268 => "key.keyboard.home",
        269 => "key.keyboard.end",
        280 => "key.keyboard.caps.lock",
        281 => "key.keyboard.scroll.lock",
        282 => "key.keyboard.num.lock",
        283 => "key.keyboard.print.screen",
        284 => "key.keyboard.pause",
        290..=314 => FUNCTION[(code - 290) as usize],
        320..=329 => KEYPAD[(code - 320) as usize],
        330 => "key.keyboard.keypad.decimal",
        331 => "key.keyboard.keypad.divide",
        332 => "key.keyboard.keypad.multiply",
        333 => "key.keyboard.keypad.subtract",
        334 => "key.keyboard.keypad.add",
        335 => "key.keyboard.keypad.enter",
        336 => "key.keyboard.keypad.equal",
        340 => "key.keyboard.left.shift",
        341 => "key.keyboard.left.control",
        342 => "key.keyboard.left.alt",
        343 => "key.keyboard.left.win",
        344 => "key.keyboard.right.shift",
        345 => "key.keyboard.right.control",
        346 => "key.keyboard.right.alt",
        347 => "key.keyboard.right.win",
        348 => "key.keyboard.menu",
        _ => return None,
    })
}

/// The input name of a GLFW mouse button (0 left, 1 right, 2 middle, 3 to 7 the side buttons).
pub fn mouse_button_name(button: i32) -> Option<&'static str> {
    Some(match button {
        0 => "key.mouse.left",
        1 => "key.mouse.right",
        2 => "key.mouse.middle",
        3 => "key.mouse.4",
        4 => "key.mouse.5",
        5 => "key.mouse.6",
        6 => "key.mouse.7",
        7 => "key.mouse.8",
        _ => return None,
    })
}

/// A short label for a key name, for the GUI and the array list: `key.keyboard.left.shift` → `LSHIFT`.
pub fn short_label(name: &str) -> String {
    let rest = name
        .strip_prefix("key.keyboard.")
        .or_else(|| name.strip_prefix("key."))
        .unwrap_or(name);
    let rest = rest
        .replace("left.", "l")
        .replace("right.", "r")
        .replace("keypad.", "kp")
        .replace("mouse.", "mouse ")
        .replace('.', " ");
    rest.to_uppercase()
}

const DIGITS: [&str; 10] = [
    "key.keyboard.0",
    "key.keyboard.1",
    "key.keyboard.2",
    "key.keyboard.3",
    "key.keyboard.4",
    "key.keyboard.5",
    "key.keyboard.6",
    "key.keyboard.7",
    "key.keyboard.8",
    "key.keyboard.9",
];

const LETTERS: [&str; 26] = [
    "key.keyboard.a",
    "key.keyboard.b",
    "key.keyboard.c",
    "key.keyboard.d",
    "key.keyboard.e",
    "key.keyboard.f",
    "key.keyboard.g",
    "key.keyboard.h",
    "key.keyboard.i",
    "key.keyboard.j",
    "key.keyboard.k",
    "key.keyboard.l",
    "key.keyboard.m",
    "key.keyboard.n",
    "key.keyboard.o",
    "key.keyboard.p",
    "key.keyboard.q",
    "key.keyboard.r",
    "key.keyboard.s",
    "key.keyboard.t",
    "key.keyboard.u",
    "key.keyboard.v",
    "key.keyboard.w",
    "key.keyboard.x",
    "key.keyboard.y",
    "key.keyboard.z",
];

const FUNCTION: [&str; 25] = [
    "key.keyboard.f1",
    "key.keyboard.f2",
    "key.keyboard.f3",
    "key.keyboard.f4",
    "key.keyboard.f5",
    "key.keyboard.f6",
    "key.keyboard.f7",
    "key.keyboard.f8",
    "key.keyboard.f9",
    "key.keyboard.f10",
    "key.keyboard.f11",
    "key.keyboard.f12",
    "key.keyboard.f13",
    "key.keyboard.f14",
    "key.keyboard.f15",
    "key.keyboard.f16",
    "key.keyboard.f17",
    "key.keyboard.f18",
    "key.keyboard.f19",
    "key.keyboard.f20",
    "key.keyboard.f21",
    "key.keyboard.f22",
    "key.keyboard.f23",
    "key.keyboard.f24",
    "key.keyboard.f25",
];

const KEYPAD: [&str; 10] = [
    "key.keyboard.keypad.0",
    "key.keyboard.keypad.1",
    "key.keyboard.keypad.2",
    "key.keyboard.keypad.3",
    "key.keyboard.keypad.4",
    "key.keyboard.keypad.5",
    "key.keyboard.keypad.6",
    "key.keyboard.keypad.7",
    "key.keyboard.keypad.8",
    "key.keyboard.keypad.9",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_input_constants() {
        assert_eq!(glfw_key_name(82), Some("key.keyboard.r"));
        assert_eq!(glfw_key_name(297), Some("key.keyboard.f8"));
        assert_eq!(glfw_key_name(344), Some("key.keyboard.right.shift"));
        assert_eq!(glfw_key_name(0), None);
        assert_eq!(mouse_button_name(3), Some("key.mouse.4"));
    }

    #[test]
    fn labels_are_short() {
        assert_eq!(short_label("key.keyboard.right.shift"), "RSHIFT");
        assert_eq!(short_label("key.keyboard.f8"), "F8");
        assert_eq!(short_label("key.mouse.4"), "MOUSE 4");
    }
}

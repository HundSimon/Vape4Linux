//! Module values. Each keeps the Java value's id and aliases so Vape profiles load.
//!
//! JSON (from `value/Value.java` and its subclasses): an object with `id` and, for most types, a
//! string `value`; ranges add `minimum` and `maximum`, colours `hue2`, `saturation2`,
//! `brightness2`, `alpha2` and `rainbow`. Only values that differ from their default are written.

use mod_api::serde_json::{Map, Value as Json, json};

use crate::render::hsb;

pub struct Meta {
    pub id: &'static str,
    pub name: &'static str,
    pub aliases: &'static [&'static str],
}

impl Meta {
    pub fn matches(&self, id: &str) -> bool {
        self.id.eq_ignore_ascii_case(id) || self.aliases.iter().any(|a| a.eq_ignore_ascii_case(id))
    }
}

pub struct BoolValue {
    pub meta: Meta,
    pub value: bool,
    pub default: bool,
}

pub struct NumberValue {
    pub meta: Meta,
    pub value: f64,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

pub struct ModeValue {
    pub meta: Meta,
    /// Serialized names, in the order the GUI cycles them.
    pub options: &'static [&'static str],
    pub index: usize,
    pub default: usize,
}

/// A low/high pair inside `min..=max` (`RandomValue`, the CPS and delay ranges).
pub struct RangeValue {
    pub meta: Meta,
    pub low: f64,
    pub high: f64,
    pub default: (f64, f64),
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

pub struct ColorValue {
    pub meta: Meta,
    pub hue: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub alpha: f32,
    pub rainbow: bool,
    pub default: (f32, f32, f32, f32, bool),
}

pub struct TextValue {
    pub meta: Meta,
    pub value: String,
    pub default: &'static str,
    /// Written as `"b64:" + base64(utf8)` (`StringValue.set_base64_encoded`).
    pub base64: bool,
}

/// One entry of a string list, with its own on/off flag (`OptionalLimitEntry`).
#[derive(Clone, PartialEq, Debug)]
pub struct ListEntry {
    pub text: String,
    pub enabled: bool,
}

/// A string list (`OptionalLimitValue`). JSON: `[{"item-id": "b64:<base64>", "enabled": bool}]`.
pub struct ListValue {
    pub meta: Meta,
    pub items: Vec<ListEntry>,
    pub default: &'static [&'static str],
}

/// Labels of `EntityTargetFilterValue`'s seven flags, in its serialised order.
pub const FILTER_LABELS: [&str; 7] =
    ["Players", "Mobs", "Peaceful", "Neutral", "Ignore naked", "Ignore invisible", "Ignore behind walls"];

/// `EntityTargetFilterValue`: seven flags saved as one `"1000000"` string under `"Target Settings <module>"`.
pub struct FilterValue {
    pub meta: Meta,
    pub flags: [bool; 7],
    pub default: [bool; 7],
}

/// A mutable view of any value, for the GUI, commands and profiles.
pub enum ValueRef<'a> {
    Bool(&'a mut BoolValue),
    Number(&'a mut NumberValue),
    Mode(&'a mut ModeValue),
    Range(&'a mut RangeValue),
    Color(&'a mut ColorValue),
    Text(&'a mut TextValue),
    List(&'a mut ListValue),
    Filter(&'a mut FilterValue),
}

const fn meta(id: &'static str, name: &'static str) -> Meta {
    Meta { id, name, aliases: &[] }
}

impl BoolValue {
    pub const fn new(id: &'static str, name: &'static str, default: bool) -> Self {
        Self { meta: meta(id, name), value: default, default }
    }
    pub fn get(&self) -> bool {
        self.value
    }
}

impl NumberValue {
    pub const fn new(id: &'static str, name: &'static str, default: f64, min: f64, max: f64, step: f64) -> Self {
        Self { meta: meta(id, name), value: default, default, min, max, step }
    }
    pub fn get(&self) -> f64 {
        self.value
    }
    pub fn set(&mut self, v: f64) {
        self.value = snap(v, self.min, self.max, self.step);
    }
}

impl ModeValue {
    pub const fn new(id: &'static str, name: &'static str, options: &'static [&'static str], default: usize) -> Self {
        Self { meta: meta(id, name), options, index: default, default }
    }
    pub fn get(&self) -> &'static str {
        self.options.get(self.index).copied().unwrap_or("")
    }
    pub fn is(&self, option: &str) -> bool {
        self.get().eq_ignore_ascii_case(option)
    }
    pub fn set(&mut self, option: &str) -> bool {
        match self.options.iter().position(|o| o.eq_ignore_ascii_case(option)) {
            Some(i) => {
                self.index = i;
                true
            }
            None => false,
        }
    }
    pub fn cycle(&mut self, forward: bool) {
        let n = self.options.len().max(1);
        self.index = if forward { (self.index + 1) % n } else { (self.index + n - 1) % n };
    }
}

impl RangeValue {
    pub const fn new(
        id: &'static str,
        name: &'static str,
        default: (f64, f64),
        min: f64,
        max: f64,
        step: f64,
    ) -> Self {
        Self { meta: meta(id, name), low: default.0, high: default.1, default, min, max, step }
    }
    pub fn set(&mut self, low: f64, high: f64) {
        let (a, b) = (snap(low, self.min, self.max, self.step), snap(high, self.min, self.max, self.step));
        (self.low, self.high) = if a <= b { (a, b) } else { (b, a) };
    }
    /// A uniform pick in `low..=high`, `unit` in 0..1 from the caller's random source.
    pub fn pick(&self, unit: f64) -> f64 {
        self.low + (self.high - self.low) * unit
    }
}

impl ColorValue {
    pub const fn new(id: &'static str, name: &'static str, hue: f32, saturation: f32, brightness: f32, alpha: f32) -> Self {
        Self {
            meta: meta(id, name),
            hue,
            saturation,
            brightness,
            alpha,
            rainbow: false,
            default: (hue, saturation, brightness, alpha, false),
        }
    }
    /// The colour now; a rainbow colour turns with time (`millis`).
    pub fn argb(&self, millis: u64) -> u32 {
        let hue = if self.rainbow { (millis % 4000) as f32 / 4000.0 } else { self.hue };
        let rgb = hsb(hue, self.saturation, self.brightness) & 0x00FF_FFFF;
        rgb | ((self.alpha.clamp(0.0, 1.0) * 255.0).round() as u32) << 24
    }
}

impl TextValue {
    pub fn new(id: &'static str, name: &'static str, default: &'static str) -> Self {
        Self { meta: meta(id, name), value: default.to_owned(), default, base64: false }
    }
    pub fn base64(mut self) -> Self {
        self.base64 = true;
        self
    }
}

impl FilterValue {
    /// `id` is `"Target Settings " + module name`; the default is Players only.
    pub const fn new(id: &'static str) -> Self {
        let default = [true, false, false, false, false, false, false];
        Self { meta: meta(id, "Target Settings"), flags: default, default }
    }
    pub const fn with_default(mut self, default: [bool; 7]) -> Self {
        self.flags = default;
        self.default = default;
        self
    }
    pub fn players(&self) -> bool {
        self.flags[0]
    }
    pub fn mobs(&self) -> bool {
        self.flags[1]
    }
    pub fn peaceful(&self) -> bool {
        self.flags[2]
    }
    /// Stored and shown but unused by the Java filter.
    pub fn neutral(&self) -> bool {
        self.flags[3]
    }
    pub fn ignore_naked(&self) -> bool {
        self.flags[4]
    }
    pub fn ignore_invisible(&self) -> bool {
        self.flags[5]
    }
    pub fn ignore_behind_walls(&self) -> bool {
        self.flags[6]
    }
    fn text(&self) -> String {
        self.flags.iter().map(|f| if *f { '1' } else { '0' }).collect()
    }
}

impl ListValue {
    pub fn new(id: &'static str, name: &'static str, default: &'static [&'static str]) -> Self {
        Self { meta: meta(id, name), items: entries(default), default }
    }
    /// Any enabled entry equals `item`, ignoring case; `when_empty` for an empty list.
    pub fn matches(&self, item: &str, when_empty: bool) -> bool {
        if self.items.is_empty() {
            return when_empty;
        }
        self.contains(item)
    }
    pub fn contains(&self, item: &str) -> bool {
        self.items.iter().any(|i| i.enabled && i.text.eq_ignore_ascii_case(item))
    }
}

macro_rules! with_aliases {
    ($($t:ty),*) => {$(
        impl $t {
            pub const fn aliases(mut self, aliases: &'static [&'static str]) -> Self {
                self.meta.aliases = aliases;
                self
            }
        }
    )*};
}
with_aliases!(BoolValue, NumberValue, ModeValue, RangeValue, ColorValue);

fn entries(texts: &[&str]) -> Vec<ListEntry> {
    texts.iter().map(|t| ListEntry { text: (*t).to_owned(), enabled: true }).collect()
}

fn split_list(text: &str) -> Vec<ListEntry> {
    let items: Vec<&str> = text.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    entries(&items)
}

/// Strips a `b64:` prefix and decodes; text without the prefix is returned as is.
pub fn from_b64_text(text: &str) -> String {
    match text.strip_prefix("b64:") {
        Some(rest) => base64_decode(rest).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default(),
        None => text.to_owned(),
    }
}

pub fn to_b64_text(text: &str) -> String {
    format!("b64:{}", base64_encode(text.as_bytes()))
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn snap(v: f64, min: f64, max: f64, step: f64) -> f64 {
    let v = v.clamp(min, max);
    if step > 0.0 {
        let snapped = min + ((v - min) / step).round() * step;
        // Trim float noise so 0.1 steps print as 0.1.
        (snapped * 1e6).round() / 1e6
    } else {
        v
    }
}

pub fn num_text(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{v}") }
}

fn json_f64(obj: &Map<String, Json>, key: &str) -> Option<f64> {
    match obj.get(key)? {
        Json::Number(n) => n.as_f64(),
        Json::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn json_str<'a>(obj: &'a Map<String, Json>, key: &str) -> Option<&'a str> {
    obj.get(key)?.as_str()
}

impl ValueRef<'_> {
    pub fn meta(&self) -> &Meta {
        match self {
            ValueRef::Bool(v) => &v.meta,
            ValueRef::Number(v) => &v.meta,
            ValueRef::Mode(v) => &v.meta,
            ValueRef::Range(v) => &v.meta,
            ValueRef::Color(v) => &v.meta,
            ValueRef::Text(v) => &v.meta,
            ValueRef::List(v) => &v.meta,
            ValueRef::Filter(v) => &v.meta,
        }
    }

    pub fn is_default(&self) -> bool {
        match self {
            ValueRef::Bool(v) => v.value == v.default,
            ValueRef::Number(v) => v.value == v.default,
            ValueRef::Mode(v) => v.index == v.default,
            ValueRef::Range(v) => (v.low, v.high) == v.default,
            ValueRef::Color(v) => (v.hue, v.saturation, v.brightness, v.alpha, v.rainbow) == v.default,
            ValueRef::Text(v) => v.value == v.default,
            ValueRef::List(v) => v.items == entries(v.default),
            ValueRef::Filter(v) => v.flags == v.default,
        }
    }

    pub fn reset(&mut self) {
        match self {
            ValueRef::Bool(v) => v.value = v.default,
            ValueRef::Number(v) => v.value = v.default,
            ValueRef::Mode(v) => v.index = v.default,
            ValueRef::Range(v) => (v.low, v.high) = v.default,
            ValueRef::Color(v) => {
                (v.hue, v.saturation, v.brightness, v.alpha, v.rainbow) = v.default;
            }
            ValueRef::Text(v) => v.value = v.default.to_owned(),
            ValueRef::List(v) => v.items = entries(v.default),
            ValueRef::Filter(v) => v.flags = v.default,
        }
    }

    /// The value as text, for commands and the array list.
    pub fn display(&self) -> String {
        match self {
            ValueRef::Bool(v) => v.value.to_string(),
            ValueRef::Number(v) => num_text(v.value),
            ValueRef::Mode(v) => v.get().to_owned(),
            ValueRef::Range(v) => format!("{}-{}", num_text(v.low), num_text(v.high)),
            ValueRef::Color(v) => format!("#{:08X}", v.argb(0)),
            ValueRef::Text(v) => v.value.clone(),
            ValueRef::List(v) => {
                let on: Vec<&str> = v.items.iter().filter(|i| i.enabled).map(|i| i.text.as_str()).collect();
                on.join(",")
            }
            ValueRef::Filter(v) => v.text(),
        }
    }

    /// Sets the value from command text: `true`, `4.5`, `Smooth`, `8-12`, `a,b,c`.
    pub fn parse_set(&mut self, text: &str) -> Result<(), String> {
        let bad = || format!("can't read `{text}`");
        match self {
            ValueRef::Bool(v) => {
                v.value = match text.to_ascii_lowercase().as_str() {
                    "true" | "on" | "1" | "yes" => true,
                    "false" | "off" | "0" | "no" => false,
                    "toggle" => !v.value,
                    _ => return Err(bad()),
                }
            }
            ValueRef::Number(v) => v.set(text.trim().parse().map_err(|_| bad())?),
            ValueRef::Mode(v) => {
                if !v.set(text.trim()) {
                    return Err(format!("options: {}", v.options.join(", ")));
                }
            }
            ValueRef::Range(v) => {
                let (a, b) = text.split_once('-').ok_or_else(bad)?;
                v.set(a.trim().parse().map_err(|_| bad())?, b.trim().parse().map_err(|_| bad())?);
            }
            ValueRef::Color(v) => {
                let hex = text.trim().trim_start_matches('#');
                let argb = u32::from_str_radix(hex, 16).map_err(|_| bad())?;
                let argb = if hex.len() <= 6 { argb | 0xFF00_0000 } else { argb };
                let (h, s, b) = rgb_to_hsb(argb);
                (v.hue, v.saturation, v.brightness) = (h, s, b);
                v.alpha = ((argb >> 24) & 0xFF) as f32 / 255.0;
            }
            ValueRef::Text(v) => v.value = text.to_owned(),
            ValueRef::List(v) => v.items = split_list(text),
            ValueRef::Filter(v) => {
                let t = text.trim();
                if t.is_empty() || !t.bytes().all(|b| b == b'0' || b == b'1') {
                    return Err(format!("seven 0/1 flags: {}", FILTER_LABELS.join(", ")));
                }
                for (flag, b) in v.flags.iter_mut().zip(t.bytes()) {
                    *flag = b == b'1';
                }
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> Json {
        let id = self.meta().id;
        match self {
            ValueRef::Range(v) => json!({ "id": id, "minimum": v.low, "maximum": v.high }),
            ValueRef::Color(v) => {
                // Channels are 0..255 (`Color.RGBtoHSB * 255`), each written only when changed.
                let ch = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as i64;
                let mut obj = Map::new();
                obj.insert("id".into(), json!(id));
                let (h, s, b, a, rb) = v.default;
                for (key, cur, def) in [
                    ("hue2", v.hue, h),
                    ("saturation2", v.saturation, s),
                    ("brightness2", v.brightness, b),
                    ("alpha2", v.alpha, a),
                ] {
                    if ch(cur) != ch(def) {
                        obj.insert(key.into(), json!(ch(cur)));
                    }
                }
                if v.rainbow != rb {
                    obj.insert("rainbow".into(), json!(v.rainbow));
                }
                Json::Object(obj)
            }
            ValueRef::List(v) => {
                let items: Vec<Json> = v
                    .items
                    .iter()
                    .map(|i| json!({ "item-id": to_b64_text(&i.text), "enabled": i.enabled }))
                    .collect();
                json!({ "id": id, "value": items })
            }
            ValueRef::Text(v) if v.base64 => json!({ "id": id, "value": to_b64_text(&v.value) }),
            other => json!({ "id": id, "value": other.display() }),
        }
    }

    pub fn load_json(&mut self, obj: &Map<String, Json>) {
        match self {
            ValueRef::Range(v) => {
                let low = json_f64(obj, "minimum").unwrap_or(v.low);
                let high = json_f64(obj, "maximum").unwrap_or(v.high);
                v.set(low, high);
            }
            ValueRef::Color(v) => {
                let f = |k: &str, d: f32| json_f64(obj, k).map_or(d, |x| (x / 255.0).clamp(0.0, 1.0) as f32);
                v.hue = f("hue2", v.hue);
                v.saturation = f("saturation2", v.saturation);
                v.brightness = f("brightness2", v.brightness);
                v.alpha = f("alpha2", v.alpha);
                if let Some(r) = obj.get("rainbow").and_then(Json::as_bool) {
                    v.rainbow = r;
                }
            }
            ValueRef::List(v) => match obj.get("value") {
                Some(Json::Array(items)) => {
                    v.items = items
                        .iter()
                        .filter_map(|i| match i {
                            Json::String(s) => Some(ListEntry { text: from_b64_text(s), enabled: true }),
                            Json::Object(o) => Some(ListEntry {
                                text: from_b64_text(json_str(o, "item-id")?),
                                enabled: o.get("enabled").and_then(Json::as_bool).unwrap_or(true),
                            }),
                            _ => None,
                        })
                        .collect();
                }
                Some(Json::String(s)) => v.items = split_list(s),
                _ => {}
            },
            ValueRef::Text(v) => {
                if let Some(text) = json_str(obj, "value") {
                    v.value = from_b64_text(text);
                }
            }
            ValueRef::Filter(v) => {
                // Shorter strings set only the flags they cover.
                if let Some(text) = json_str(obj, "value") {
                    for (flag, b) in v.flags.iter_mut().zip(text.bytes()) {
                        *flag = b == b'1';
                    }
                }
            }
            other => {
                if let Some(text) = json_str(obj, "value") {
                    let _ = other.parse_set(text);
                }
            }
        }
    }
}

fn rgb_to_hsb(argb: u32) -> (f32, f32, f32) {
    let r = ((argb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((argb >> 8) & 0xFF) as f32 / 255.0;
    let b = (argb & 0xFF) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let hue = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    let sat = if max == 0.0 { 0.0 } else { d / max };
    (hue, sat, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let mut n = NumberValue::new("range", "Range", 3.0, 0.0, 6.0, 0.1);
        n.set(4.25);
        let j = ValueRef::Number(&mut n).to_json();
        assert_eq!(j["value"], "4.3");
        let mut m = NumberValue::new("range", "Range", 3.0, 0.0, 6.0, 0.1);
        ValueRef::Number(&mut m).load_json(j.as_object().unwrap());
        assert_eq!(m.get(), 4.3);

        let mut r = RangeValue::new("cps", "CPS", (9.0, 13.0), 1.0, 20.0, 1.0);
        let mut rr = ValueRef::Range(&mut r);
        rr.parse_set("12-8").unwrap();
        assert_eq!(rr.display(), "8-12");
        assert!(!rr.is_default());
    }

    #[test]
    fn modes_match_case_insensitively() {
        let mut m = ModeValue::new("mode", "Mode", &["Normal", "Smooth"], 0);
        assert!(m.set("smooth"));
        assert!(m.is("SMOOTH"));
        m.cycle(true);
        assert_eq!(m.get(), "Normal");
    }

    #[test]
    fn base64_and_lists() {
        assert_eq!(base64_encode(b"ESP"), "RVNQ");
        assert_eq!(from_b64_text("b64:TmFtZVRhZ3M="), "NameTags");
        let mut l = ListValue::new("hidden", "Hidden", &["ESP"]);
        let j = ValueRef::List(&mut l).to_json();
        assert_eq!(j["value"][0]["item-id"], "b64:RVNQ");
        let mut t = TextValue::new("Custom text", "Custom text", "").base64();
        t.value = "hi §c".into();
        let j = ValueRef::Text(&mut t).to_json();
        let mut u = TextValue::new("Custom text", "Custom text", "").base64();
        ValueRef::Text(&mut u).load_json(j.as_object().unwrap());
        assert_eq!(u.value, "hi §c");
    }

    #[test]
    fn filter_string() {
        let mut f = FilterValue::new("Target Settings AimAssist");
        ValueRef::Filter(&mut f).load_json(json!({"value": "0110001"}).as_object().unwrap());
        assert!(!f.players() && f.mobs() && f.peaceful() && f.ignore_behind_walls());
        assert_eq!(ValueRef::Filter(&mut f).to_json()["value"], "0110001");
    }

    #[test]
    fn colour_channels_are_bytes() {
        let mut c = ColorValue::new("c", "C", 0.0, 1.0, 1.0, 1.0);
        c.saturation = 0.5;
        let j = ValueRef::Color(&mut c).to_json();
        assert_eq!(j["saturation2"], 128);
        assert!(j.get("hue2").is_none());
    }

    #[test]
    fn colour_from_hex() {
        let mut c = ColorValue::new("color", "Color", 0.0, 1.0, 1.0, 1.0);
        ValueRef::Color(&mut c).parse_set("#00FF00").unwrap();
        assert_eq!(c.argb(0), 0xFF00_FF00);
    }
}

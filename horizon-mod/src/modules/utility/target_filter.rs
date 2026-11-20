//! TargetFilter (`module/blatant/AntiBot.java`, registered as "TargetFilter"). Keeps teammates out of
//! every target check. On 1.21.11+ the Java reads team colours from the player list's drawn names
//! (`AntiBotEntityCache`), which is what this does with `client_tab_list`; `core::targets` reads the
//! result through `teams::is_teammate`.
//!
//! Not ported: "Teams by server" needs the scoreboard teams, which a Horizon client cannot read (only
//! the server-side `entities_team_damage_allowed`); the value is kept so profiles load, and does
//! nothing. "AntiBot" only works on the 1.7.10 branch of the Java, so it is kept for profiles too.
//! The detected-colour readout is a non-persisted display value and is not shown.

use std::collections::HashMap;

use mod_api::text::TextContent;
use mod_api::{ClientHost, Host, Text};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::teams::{self, Teams};
use crate::core::value::{BoolValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "TargetFilter",
    category: Category::Utility,
    description: "",
    default_key: None,
    visible_by_default: true,
    // -28416
    color: 0xFFFF_9100,
};

/// `AntiBotEntityCache.NO_TEAM_COLOR`: white means no team.
const NO_TEAM_COLOR: u32 = 0xFF_FFFF;

pub struct TargetFilter {
    teams_by_server: BoolValue,
    teams_by_color: BoolValue,
    recolor_visuals: BoolValue,
    anti_bot: BoolValue,
}

impl Default for TargetFilter {
    fn default() -> Self {
        Self {
            teams_by_server: BoolValue::new("Teams by server", "Teams by server", false),
            teams_by_color: BoolValue::new("Teams by color", "Teams by color", false),
            recolor_visuals: BoolValue::new("Teams by color-Recolor visuals", "Recolor visuals", false),
            anti_bot: BoolValue::new("AntiBot", "AntiBot", false),
        }
    }
}

/// `TextFormatting.fromName(..).getColor()` or a `#RRGGBB` colour.
pub fn parse_color(name: &str) -> Option<u32> {
    if let Some(hex) = name.strip_prefix('#') {
        return u32::from_str_radix(hex, 16).ok();
    }
    Some(match name {
        "black" => 0x00_0000,
        "dark_blue" => 0x00_00AA,
        "dark_green" => 0x00_AA00,
        "dark_aqua" => 0x00_AAAA,
        "dark_red" => 0xAA_0000,
        "dark_purple" => 0xAA_00AA,
        "gold" => 0xFF_AA00,
        "gray" => 0xAA_AAAA,
        "dark_gray" => 0x55_5555,
        "blue" => 0x55_55FF,
        "green" => 0x55_FF55,
        "aqua" => 0x55_FFFF,
        "red" => 0xFF_5555,
        "light_purple" => 0xFF_55FF,
        "yellow" => 0xFF_FF55,
        "white" => 0xFF_FFFF,
        _ => return None,
    })
}

/// `sanitizeName`: the text without `§x` formatting codes, trimmed.
pub fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

/// `findColorInComponent`: the colour of the first component (depth first) whose own text is the
/// player's name, from that component's own style.
pub fn color_in(text: &Text, name: &str) -> Option<u32> {
    if let TextContent::Literal(s) = &text.content
        && (s == name || sanitize(s) == name)
        && let Some(c) = text.style.color.as_deref().and_then(parse_color)
    {
        return Some(c);
    }
    text.children.iter().find_map(|child| color_in(child, name))
}

impl TargetFilter {
    /// The team colour of every listed player whose drawn name gives one (white is no team).
    fn read_colors(host: &dyn ClientHost) -> HashMap<String, u32> {
        let Some(list) = host.client_session().client_tab_list() else {
            return HashMap::new();
        };
        list.entries
            .iter()
            .filter_map(|e| color_in(&e.display, &e.name).filter(|&c| c != NO_TEAM_COLOR).map(|c| (e.name.clone(), c)))
            .collect()
    }

    fn publish(&self, host: &dyn ClientHost) {
        if !self.teams_by_color.get() {
            teams::set(Teams::default());
            return;
        }
        let h: &dyn Host = host;
        let me = host.local_player().and_then(|p| p.name(h));
        let colors = Self::read_colors(host);
        let mine = me.as_ref().and_then(|n| colors.get(n).copied());
        teams::set(Teams { by_color: true, recolor: self.recolor_visuals.get(), mine, colors });
    }
}

impl Module for TargetFilter {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.teams_by_server),
            ValueRef::Bool(&mut self.teams_by_color),
            ValueRef::Bool(&mut self.recolor_visuals),
            ValueRef::Bool(&mut self.anti_bot),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Teams by color-Recolor visuals" || self.teams_by_color.get()
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.publish(host);
    }

    fn on_enable(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.publish(host);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        teams::set(Teams::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::text::TextStyle;

    fn lit(s: &str, color: Option<&str>) -> Text {
        let mut t = Text::literal(s);
        let mut style = TextStyle::default();
        style.color = color.map(str::to_owned);
        t.style = style;
        t
    }

    #[test]
    fn colours_and_names() {
        assert_eq!(parse_color("red"), Some(0xFF5555));
        assert_eq!(parse_color("#12abEF"), Some(0x12ABEF));
        assert_eq!(parse_color("pink"), None);
        assert_eq!(sanitize("§c§lSteve "), "Steve");
    }

    #[test]
    fn finds_the_named_component() {
        let mut root = lit("", None);
        root.children = vec![lit("[RED] ", Some("dark_red")), lit("Steve", Some("red")), lit(" x", Some("gray"))];
        assert_eq!(color_in(&root, "Steve"), Some(0xFF5555));
        assert_eq!(color_in(&root, "Alex"), None);
        assert_eq!(color_in(&lit("Steve", None), "Steve"), None);
    }
}

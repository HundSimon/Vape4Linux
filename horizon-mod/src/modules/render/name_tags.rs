//! NameTags (`module/render/NameTags.java`; spec `render/NameTags.md`): name tags through walls,
//! with distance, health, effects, equipment and a strength comparison.
//!
//! Horizon has no billboard primitive, so the tags are projected onto the HUD layer.

use std::collections::HashSet;

use mod_api::{ClientHost, DrawContext, EntityRef, EquipmentSlot, GuiDraw, Host, ItemStack, LivingRef, RenderNameTagEvent};

use super::entity_kit::{self, Label, anchor, fmt1, half_round, label_scale, roman, scaled_text};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Kind, Target};
use crate::core::value::{BoolValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "NameTags",
    category: Category::Render,
    description: "Renders nametags on entities through walls.",
    default_key: None,
    visible_by_default: true,
    color: 0xFF00_FF00,
};

/// One category's switches (`Render Players`, `Render Animals`, `Render Mobs`).
struct Group {
    on: BoolValue,
    health: BoolValue,
    distance: BoolValue,
    effects: BoolValue,
    max_distance: NumberValue,
}

impl Group {
    fn new(on: (&'static str, &'static str), ids: [&'static str; 4]) -> Self {
        Self {
            on: BoolValue::new(on.0, on.1, on.0 == "Render Players"),
            health: BoolValue::new(ids[0], "Health", false),
            distance: BoolValue::new(ids[1], "Distance", false),
            effects: BoolValue::new(ids[2], "Effects", false),
            max_distance: NumberValue::new(ids[3], "Max Distance", 0.0, 0.0, 250.0, 1.0),
        }
    }
}

pub struct NameTags {
    ignore_invisibles: BoolValue,
    auto_scale: BoolValue,
    scale: NumberValue,
    hide_bots: BoolValue,
    players: Group,
    equipment: BoolValue,
    strength: BoolValue,
    calculate_effects: BoolValue,
    animals: Group,
    mobs: Group,
    /// Entities drawn this frame: their vanilla name tag is hidden.
    shown: HashSet<EntityRef>,
}

impl Default for NameTags {
    fn default() -> Self {
        Self {
            ignore_invisibles: BoolValue::new("Ignore Invisibles", "Ignore Invisibles", false),
            auto_scale: BoolValue::new("Auto Scale", "Auto Scale", true),
            scale: NumberValue::new("Scale", "Scale", 1.0, 0.1, 1.5, 0.1),
            hide_bots: BoolValue::new("Hide bots", "Hide bots", true),
            players: Group::new(
                ("Render Players", "Render Players"),
                [
                    "Render Players-Health",
                    "Render Players-Distance",
                    "Render Players-Effects",
                    "Render Players-Max Distance",
                ],
            ),
            equipment: BoolValue::new("Render Players-Equipment", "Equipment", false),
            strength: BoolValue::new("Render Players-Strength Indicator", "Strength Indicator", false),
            calculate_effects: BoolValue::new(
                "Render Players-Strength Indicator-Calculate Effects",
                "Calculate Effects",
                false,
            ),
            animals: Group::new(
                ("Render Animals", "Render Animals"),
                [
                    "Render Animals-Health",
                    "Render Animals-Distance",
                    "Render Animals-Effects",
                    "Render Animals-Max Distance",
                ],
            ),
            mobs: Group::new(
                ("Render Mobs", "Render Mobs"),
                ["Render Mobs-Health", "Render Mobs-Distance", "Render Mobs-Effects", "Render Mobs-Max Distance"],
            ),
            shown: HashSet::new(),
        }
    }
}

/// Weapon damage of an item id (sword or axe; `ItemStackScore.damage` without enchantments).
pub fn weapon_damage(id: &str) -> f32 {
    let p = id.rsplit_once(':').map_or(id, |(_, p)| p);
    let tier = |wood: f32, stone: f32, iron: f32, diamond: f32, netherite: f32| match p.split('_').next().unwrap_or("") {
        "wooden" | "golden" => wood,
        "stone" => stone,
        "iron" => iron,
        "diamond" => diamond,
        "netherite" => netherite,
        _ => 0.0,
    };
    if p.ends_with("_sword") {
        tier(4.0, 5.0, 6.0, 7.0, 8.0)
    } else if p.ends_with("_axe") {
        tier(7.0, 9.0, 9.0, 9.0, 10.0)
    } else {
        0.0
    }
}

/// Armour points of an item id (`ItemStackScore.armor`).
pub fn armor_points(id: &str) -> f32 {
    let p = id.rsplit_once(':').map_or(id, |(_, p)| p);
    let piece = if p.ends_with("_helmet") {
        0
    } else if p.ends_with("_chestplate") {
        1
    } else if p.ends_with("_leggings") {
        2
    } else if p.ends_with("_boots") {
        3
    } else {
        return 0.0;
    };
    let table: [f32; 4] = match p.split('_').next().unwrap_or("") {
        "leather" => [1.0, 3.0, 2.0, 1.0],
        "golden" => [2.0, 5.0, 3.0, 1.0],
        "chainmail" => [2.0, 5.0, 4.0, 1.0],
        "iron" => [2.0, 6.0, 5.0, 2.0],
        "diamond" | "netherite" => [3.0, 8.0, 6.0, 3.0],
        "turtle" => [2.0, 0.0, 0.0, 0.0],
        _ => [0.0; 4],
    };
    table[piece]
}

/// `+`, `=` or `-`: whether `mine` beats `theirs`, with the legend colours.
pub fn strength_label(mine: f32, theirs: f32) -> &'static str {
    if mine > theirs {
        "§a+"
    } else if mine < theirs {
        "§c-"
    } else {
        "§e="
    }
}

/// `§` code for the health colour by percentage.
pub fn health_code(pct: f32) -> char {
    if pct > 75.0 {
        '2'
    } else if pct > 50.0 {
        'e'
    } else if pct > 25.0 {
        '6'
    } else {
        '4'
    }
}

const ARMOR: [EquipmentSlot; 4] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet];

fn score(host: &dyn ClientHost, living: LivingRef, effects: bool) -> f32 {
    let h: &dyn Host = host;
    let mut dmg = living.equipment(h, EquipmentSlot::MainHand).map_or(0.0, |s| weapon_damage(&s.item().id(h)));
    if effects && dmg > 0.0 {
        if let Some(e) = living.effects(h).and_then(|l| l.into_iter().find(|e| e.id.id(h).ends_with("strength"))) {
            if e.duration > 0 {
                // The Java multiplies by the raw level field, which is 0-based; use the displayed level.
                dmg *= 1.375 * (e.amplifier + 1) as f32;
            }
        }
    }
    let armor: f32 = ARMOR.iter().filter_map(|s| living.equipment(h, *s)).map(|s| armor_points(&s.item().id(h))).sum();
    dmg + armor
}

impl NameTags {
    fn group(&self, kind: Kind) -> &Group {
        match kind {
            Kind::Player => &self.players,
            Kind::Mob => &self.mobs,
            _ => &self.animals,
        }
    }

    /// `shouldRender`.
    fn should_render(&self, t: &Target) -> bool {
        if self.hide_bots.get() && targets::is_bot(t) {
            return false;
        }
        if self.ignore_invisibles.get() && t.invisible {
            return false;
        }
        let g = self.group(t.kind);
        g.on.get() && (g.max_distance.get() == 0.0 || t.distance <= g.max_distance.get())
    }

    /// `buildNameString`.
    fn name_string(&self, host: &dyn ClientHost, t: &Target, me: Option<LivingRef>) -> String {
        let h: &dyn Host = host;
        let g = self.group(t.kind);
        let mut text = format!("§a§r{}", t.name);
        if g.distance.get() {
            text = format!("§a[§f{}§a]§r {text}", t.distance as i32);
        }
        if g.health.get() {
            let (hp, max) = (t.health / 2.0, t.max_health / 2.0);
            let pct = if max > 0.0 { 100.0 * hp / max } else { 0.0 };
            text.push_str(&format!(" §{}{}", health_code(pct), fmt1(half_round(hp))));
        }
        if g.effects.get() {
            let a = t.living.and_then(|l| l.absorption(h)).unwrap_or(0.0);
            if a > 0.0 {
                text.push_str(&format!(" §6{}", fmt1(half_round(a))));
            }
        }
        if t.kind == Kind::Player && self.strength.get() {
            if let (Some(me), Some(living)) = (me, t.living) {
                let theirs = score(host, living, true);
                let mine = score(host, me, self.calculate_effects.get());
                text.push(' ');
                text.push_str(strength_label(mine, theirs));
            }
        }
        text
    }

    fn draw_effects(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, t: &Target, p: [f32; 2], k: f32) -> bool {
        let h: &dyn Host = host;
        let list: Vec<_> = t.living.and_then(|l| l.effects(h)).unwrap_or_default().into_iter().filter(|e| e.duration > 0).collect();
        if list.is_empty() {
            return false;
        }
        let top = -8.0;
        for (i, e) in list.iter().enumerate() {
            let id = e.id.id(h);
            let path = id.rsplit_once(':').map_or(id.as_str(), |(_, p)| p).to_owned();
            let x = (-(list.len() as f32) * 10.0 - 5.0 + 20.0 * i as f32 + 6.0) * 0.5;
            let y = (top - 30.0) * 0.5;
            let at = [p[0] + x * k, p[1] + y * k];
            let ops = [GuiDraw::AtlasSprite {
                sprite: format!("mob_effect/{path}").into(),
                x: at[0] as i32,
                y: at[1] as i32,
                w: (9.0 * k).max(1.0) as i32,
                h: (9.0 * k).max(1.0) as i32,
                color: 0xFFFF_FFFF,
            }];
            let _ = draw.gui_paint(&ops);
            scaled_text(draw, &roman(e.amplifier + 1), at, k * 0.5, 0xFFFF_FFFF, true);
        }
        true
    }

    fn draw_equipment(&self, host: &dyn ClientHost, draw: &mut dyn DrawContext, t: &Target, p: [f32; 2], k: f32, shift: f32) {
        let h: &dyn Host = host;
        let mut stacks: Vec<(ItemStack, bool)> = Vec::new();
        let Some(living) = t.living else { return };
        if let Some(s) = living.equipment(h, EquipmentSlot::MainHand) {
            stacks.push((s, true));
        }
        for slot in ARMOR {
            if let Some(s) = living.equipment(h, slot) {
                stacks.push((s, false));
            }
        }
        if let Some(s) = living.equipment(h, EquipmentSlot::OffHand) {
            stacks.push((s, true));
        }
        if stacks.is_empty() {
            return;
        }
        let u = k * 1.1;
        let x0 = -8.0 * stacks.len() as f32;
        for (i, (stack, hand)) in stacks.iter().enumerate() {
            let (x, y) = (x0 + 16.0 * i as f32, -26.0 + shift);
            let at = [p[0] + x * u, p[1] + y * u];
            draw.item_stack(stack, at, 16.0 * u);
            if let Some(max) = host.max_damage(stack.item()).filter(|m| *m > 0) {
                let used = stack.damage() as f32 / max as f32;
                if stack.damage() > 0 {
                    let w = 13.0 * (1.0 - used) * u;
                    draw.fill([at[0] + 2.0 * u, at[1] + 13.0 * u, 13.0 * u, 2.0 * u], 0xFF00_0000);
                    draw.fill([at[0] + 2.0 * u, at[1] + 13.0 * u, w, u], entity_kit::hsb_argb((1.0 - used) / 3.0, 1.0, 1.0));
                }
            }
            if *hand && stack.count() > 1 {
                scaled_text(draw, &format!("x{}", stack.count()), [at[0] + 8.0 * u, at[1] + 8.0 * u], u, 0xFFFF_FFFF, true);
            }
        }
    }
}

impl Module for NameTags {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.ignore_invisibles),
            ValueRef::Bool(&mut self.auto_scale),
            ValueRef::Number(&mut self.scale),
            ValueRef::Bool(&mut self.hide_bots),
            ValueRef::Bool(&mut self.players.on),
            ValueRef::Bool(&mut self.players.health),
            ValueRef::Bool(&mut self.players.distance),
            ValueRef::Bool(&mut self.players.effects),
            ValueRef::Number(&mut self.players.max_distance),
            ValueRef::Bool(&mut self.equipment),
            ValueRef::Bool(&mut self.strength),
            ValueRef::Bool(&mut self.calculate_effects),
            ValueRef::Bool(&mut self.animals.on),
            ValueRef::Bool(&mut self.animals.health),
            ValueRef::Bool(&mut self.animals.distance),
            ValueRef::Bool(&mut self.animals.effects),
            ValueRef::Number(&mut self.animals.max_distance),
            ValueRef::Bool(&mut self.mobs.on),
            ValueRef::Bool(&mut self.mobs.health),
            ValueRef::Bool(&mut self.mobs.distance),
            ValueRef::Bool(&mut self.mobs.effects),
            ValueRef::Number(&mut self.mobs.max_distance),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        if id == "Render Players-Strength Indicator-Calculate Effects" {
            return self.players.on.get() && self.strength.get();
        }
        match id.split_once('-').map(|(g, _)| g) {
            Some("Render Players") => self.players.on.get(),
            Some("Render Animals") => self.animals.on.get(),
            Some("Render Mobs") => self.mobs.on.get(),
            _ => true,
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.shown.clear();
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        self.shown.clear();
        let Some(cam) = host.camera() else { return };
        let size = draw.size();
        let me = host.local_player().and_then(|p| host.living(p.entity()));
        let mut list: Vec<&Target> = cx.positions.living.iter().filter(|t| self.should_render(t)).collect();
        list.sort_by(|a, b| b.distance.total_cmp(&a.distance));
        let h: &dyn Host = host;
        for t in list {
            self.shown.insert(t.entity);
            let at = cx.positions.lerp(t.entity, t.pos, cam.partial_tick);
            let height = t.bbox[1][1] - t.bbox[0][1];
            let Some((p, dist)) = anchor(host, &cam, [at[0], at[1] + height + 0.2, at[2]], size) else { continue };
            let k = label_scale(&cam, size[1], dist, self.auto_scale.get(), self.scale.get());

            let sneaking = t.entity.is_crouching(h).unwrap_or(false);
            let fill = if sneaking { 0x8073_0004 } else { 0x8014_1414 };
            let mut border = None;
            let mut color = 0xFFFF_FFFF;
            if t.kind == Kind::Player {
                if cx.social.is_enemy(&t.name) {
                    color = 0xFF42_86F4;
                    border = Some(0x80FF_1D1D);
                }
                if cx.social.is_friend(&t.name) {
                    let c = cx.social.color_for(&t.name).unwrap_or(0xFF42_86F4);
                    color = c;
                    border = Some(c);
                }
            }
            if t.invisible {
                color = 0xFF00_FFFA;
            }
            let lines = [self.name_string(host, t, me)];
            Label { lines: &lines, fill, border, color }.draw(draw, p, k);

            let g = self.group(t.kind);
            let drew_effects = g.effects.get() && self.draw_effects(host, draw, t, p, k);
            if t.kind == Kind::Player && self.equipment.get() {
                self.draw_equipment(host, draw, t, p, k, if drew_effects { -8.0 } else { 0.0 });
            }
        }
    }

    fn name_tag(&mut self, host: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {
        if self.shown.is_empty() {
            return;
        }
        if host.entity(event.entity_id).is_some_and(|e| self.shown.contains(&e)) {
            event.visible = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores() {
        assert_eq!(weapon_damage("minecraft:diamond_sword"), 7.0);
        assert_eq!(weapon_damage("minecraft:iron_axe"), 9.0);
        assert_eq!(weapon_damage("minecraft:stick"), 0.0);
        assert_eq!(armor_points("minecraft:iron_chestplate"), 6.0);
        assert_eq!(armor_points("minecraft:turtle_helmet"), 2.0);
        assert_eq!(strength_label(5.0, 4.0), "§a+");
        assert_eq!(strength_label(4.0, 4.0), "§e=");
    }

    #[test]
    fn health_colours() {
        assert_eq!(health_code(100.0), '2');
        assert_eq!(health_code(60.0), 'e');
        assert_eq!(health_code(30.0), '6');
        assert_eq!(health_code(10.0), '4');
    }
}

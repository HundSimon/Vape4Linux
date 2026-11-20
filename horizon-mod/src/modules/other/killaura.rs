//! Killaura (`module/blatant/KillAura.java`). Attacks targets around the player without aiming at
//! them. Each tick it collects valid targets within the swing range and the max angle, sorts them by
//! the target mode and keeps the first "Max targets". When the random attack delay has passed it
//! attacks through the client's targeting override (`set_targeting`) and an attack click, so the
//! game's own attack runs: swing, cooldown reset, sprint knockback. The entity range is raised to
//! "Attack range" through `native::AURA_RANGE` while a target is in reach.
//!
//! Horizon gaps: one target is hit per attack (the override names one entity; the Java hit every
//! kept target in the same tick); targets between attack and swing range get no swing, since
//! Horizon has no swing-only call and an attack click there would hit whatever the crosshair finds. "Armor" and "Threat" sort by distance: a client reads no armour of other
//! entities. The block-while-attacking key juggling is not ported.

use mod_api::{ClientHost, EntityRef, Host, RenderLevelStage, WorldDepth, WorldDrawContext, WorldRenderView};

use crate::core::actions::Action;
use crate::core::clicks::RandomClickDelay;
use crate::core::inventory;
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Me, Target};
use crate::core::value::{BoolValue, ColorValue, FilterValue, ListValue, ModeValue, NumberValue, RangeValue, ValueRef};
use crate::native;
use crate::render::world;

static INFO: ModuleInfo = ModuleInfo {
    name: "Killaura",
    category: Category::Other,
    description: "Attack players around you\nwithout aiming at them.",
    default_key: None,
    visible_by_default: true,
    // (int) 3138688411160482102L
    color: 0xFFDB_1136,
};

const MODES: &[&str] = &["Distance", "Yaw", "Armor", "Threat", "Health"];
const TARGET_COLOR: &str = "Show target-Target Color";
const ATTACK_COLOR: &str = "Show target-Attack Color";
const ALLOWED_ITEMS: &str = "Limit to items-killaura-alloweditems";

pub struct Killaura {
    filter: FilterValue,
    rate: RangeValue,
    swing_range: NumberValue,
    attack_range: NumberValue,
    max_angle: NumberValue,
    max_targets: NumberValue,
    target_mode: ModeValue,
    perfect_swing: BoolValue,
    disable_on_death: BoolValue,
    require_mouse_down: BoolValue,
    gui_check: BoolValue,
    show_target: BoolValue,
    target_color: ColorValue,
    attack_color: ColorValue,
    limit_to_items: BoolValue,
    allowed_items: ListValue,

    delay: RandomClickDelay,
    last_attack: u64,
    pause: u32,
    /// The kept targets, sorted, with whether each is within attack range.
    targets: Vec<(Target, bool)>,
    overriding: Option<EntityRef>,
    wants_off: bool,
}

impl Default for Killaura {
    fn default() -> Self {
        Self {
            filter: FilterValue::new("Target Settings Killaura"),
            rate: RangeValue::new("Attacks per Second", "Attacks per Second", (6.0, 13.0), 1.0, 20.0, 0.1),
            swing_range: NumberValue::new("Swing range", "Swing range", 4.0, 0.0, 6.0, 0.1),
            attack_range: NumberValue::new("Attack range", "Attack range", 3.5, 0.0, 6.0, 0.1),
            max_angle: NumberValue::new("Max angle", "Max angle", 90.0, 1.0, 360.0, 5.0),
            max_targets: NumberValue::new("Max targets", "Max targets", 1.0, 1.0, 6.0, 1.0),
            target_mode: ModeValue::new("Target Mode", "Target Mode", MODES, 0),
            perfect_swing: BoolValue::new("Perfect swing", "Perfect swing", false),
            disable_on_death: BoolValue::new("Disable on death", "Disable on death", false),
            require_mouse_down: BoolValue::new("Require mouse down", "Require mouse down", false),
            gui_check: BoolValue::new("GUI check", "GUI check", true),
            show_target: BoolValue::new("Show target", "Show target", false),
            // Color(255, 200, 112) with alpha 50; Color(255, 0, 0, 100).
            target_color: ColorValue::new(TARGET_COLOR, "Target Color", 0.102_564_1, 0.560_784_3, 1.0, 50.0 / 255.0),
            attack_color: ColorValue::new(ATTACK_COLOR, "Attack Color", 0.0, 1.0, 1.0, 100.0 / 255.0),
            limit_to_items: BoolValue::new("Limit to items", "Limit to items", false),
            allowed_items: ListValue::new(ALLOWED_ITEMS, "Allowed Items", &[]),
            delay: RandomClickDelay::default(),
            last_attack: 0,
            pause: 0,
            targets: Vec::new(),
            overriding: None,
            wants_off: false,
        }
    }
}

/// The swing range never drops below the attack range (the Java's change listeners).
pub fn ranges(swing: f64, attack: f64) -> (f64, f64) {
    (swing.max(attack), attack)
}

/// `updateTargets`'s sort, by `Target Mode`; Armor and Threat fall back to distance.
pub fn sort_key(mode: &str, distance: f64, yaw_off: f64, health: f32) -> f64 {
    match mode {
        "Yaw" => yaw_off,
        "Health" => f64::from(health),
        _ => distance,
    }
}

impl Killaura {
    fn set_override(&mut self, cx: &mut Cx, entity: Option<EntityRef>) {
        if self.overriding != entity {
            self.overriding = entity;
            cx.actions.push(Action::Target(entity));
        }
    }

    fn stand_down(&mut self, cx: &mut Cx) {
        self.targets.clear();
        native::AURA_RANGE.set(0.0);
        native::AURA_BUSY.set(false);
        self.set_override(cx, None);
    }

    fn collect(&mut self, host: &dyn ClientHost, me: &Me, cx: &Cx, swing: f64, attack: f64) {
        let half = self.max_angle.get().floor() / 2.0;
        let held_ok = !self.limit_to_items.get() || items::held_matches(&self.allowed_items, host, me, false);
        let mut found: Vec<(f64, Target)> = if held_ok {
            targets::scan(host, me, swing + 2.0)
                .into_iter()
                .filter(|t| t.distance < swing && t.health > 0.0)
                .filter(|t| targets::is_valid(&self.filter, t, me, host, cx.social))
                .filter_map(|t| {
                    let off = inventory::yaw_angle(me.pos, me.rotation.0, t.pos);
                    (off <= half).then(|| (sort_key(self.target_mode.get(), t.distance, off, t.health), t))
                })
                .collect()
        } else {
            Vec::new()
        };
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let keep = self.max_targets.get().max(1.0) as usize;
        self.targets = found.into_iter().take(keep).map(|(_, t)| {
            let in_reach = t.distance <= attack;
            (t, in_reach)
        }).collect();
    }
}

impl Module for Killaura {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Filter(&mut self.filter),
            ValueRef::Range(&mut self.rate),
            ValueRef::Number(&mut self.swing_range),
            ValueRef::Number(&mut self.attack_range),
            ValueRef::Number(&mut self.max_angle),
            ValueRef::Number(&mut self.max_targets),
            ValueRef::Mode(&mut self.target_mode),
            ValueRef::Bool(&mut self.perfect_swing),
            ValueRef::Bool(&mut self.disable_on_death),
            ValueRef::Bool(&mut self.require_mouse_down),
            ValueRef::Bool(&mut self.gui_check),
            ValueRef::Bool(&mut self.show_target),
            ValueRef::Color(&mut self.target_color),
            ValueRef::Color(&mut self.attack_color),
            ValueRef::Bool(&mut self.limit_to_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            TARGET_COLOR | ATTACK_COLOR => self.show_target.get(),
            ALLOWED_ITEMS => self.limit_to_items.get(),
            _ => true,
        }
    }

    fn wants_disable(&self) -> bool {
        self.wants_off
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (swing, attack) = ranges(self.swing_range.get(), self.attack_range.get());
        if self.pause > 0 {
            self.pause -= 1;
            return;
        }
        if self.gui_check.get() && host.observed_screen_id().is_some() {
            self.pause = 1;
            self.stand_down(cx);
            return;
        }
        let Some(me) = Me::read(host) else {
            self.stand_down(cx);
            return;
        };
        let h: &dyn Host = host;
        if self.disable_on_death.get() && me.living.health(h).is_some_and(|hp| hp <= 0.0) {
            self.wants_off = true;
            self.stand_down(cx);
            return;
        }
        if self.require_mouse_down.get() && !cx.mouse[0] {
            self.stand_down(cx);
            return;
        }
        self.collect(host, &me, cx, swing, attack);
        if self.targets.is_empty() {
            self.stand_down(cx);
            return;
        }
        // The first kept target within attack range (centre to centre, as the Java measures).
        let Some(first) = self.targets.iter().find(|(_, a)| *a).map(|(t, _)| t.entity) else {
            native::AURA_RANGE.set(0.0);
            native::AURA_BUSY.set(false);
            self.set_override(cx, None);
            return;
        };
        native::AURA_BUSY.set(true);
        native::AURA_RANGE.set(attack);
        self.set_override(cx, Some(first));
        if !host.playing() {
            return;
        }
        // `isAttackReady`: a full attack cooldown with Perfect swing, else the random delay.
        let ready = if self.perfect_swing.get() {
            host.local_player().and_then(|p| p.attack_strength_scale(h, 0.5)).unwrap_or_else(|| crate::core::local::attack_scale(0.5)) >= 1.0
        } else {
            let since = cx.now.saturating_sub(self.last_attack);
            self.delay.elapsed(since, (self.rate.low, self.rate.high), cx.rng)
        };
        if !ready {
            return;
        }
        cx.actions.push(Action::Click("key.attack"));
        self.last_attack = cx.now;
    }

    fn world(
        &mut self,
        _host: &dyn ClientHost,
        stage: RenderLevelStage,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel || !self.show_target.get() || self.targets.is_empty() {
            return;
        }
        let mut quads = Vec::new();
        for (t, in_reach) in &self.targets {
            let color = if *in_reach { self.attack_color.argb(cx.now) } else { self.target_color.argb(cx.now) };
            let bbox = cx.positions.lerp_box(t.entity, t.bbox, view.partial_tick);
            world::box_quads(bbox, color, WorldDepth::ThroughWalls, &mut quads);
        }
        world::flush(draw, &[], &quads);
    }

    fn on_enable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.targets.clear();
        self.wants_off = false;
        self.pause = 0;
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.wants_off = false;
        self.stand_down(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swing_covers_attack() {
        assert_eq!(ranges(3.0, 3.5), (3.5, 3.5));
        assert_eq!(ranges(4.0, 3.5), (4.0, 3.5));
    }

    #[test]
    fn sort_keys() {
        assert_eq!(sort_key("Distance", 2.0, 40.0, 5.0), 2.0);
        assert_eq!(sort_key("Yaw", 2.0, 40.0, 5.0), 40.0);
        assert_eq!(sort_key("Health", 2.0, 40.0, 5.0), 5.0);
        assert_eq!(sort_key("Armor", 2.0, 40.0, 5.0), 2.0);
    }
}

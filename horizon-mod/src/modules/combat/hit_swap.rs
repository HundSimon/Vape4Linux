//! HitSwap (`module/combat/HitSwap.java`). On an attack at an entity, holds another weapon from
//! the hotbar for the hit (a mace that will smash, an axe against a raised shield, or a sword),
//! then goes back to the slot it started on. "Stun slam" hits a shielded player with the axe
//! first and the mace a tick later.
//!
//! Horizon gaps: a client host answers `isBlocking` for the local player only, so the shield
//! cases see another player's shield only where the read reaches the server (single player). The
//! player's fall distance is counted by `core::local`.

use mod_api::{ClientHost, CrosshairTarget, EntityRef, Flow, Host, InteractionKey, InteractionKeyMappingTriggeredEvent};

use crate::core::actions::Action;
use crate::core::inventory::{yaw_angle, Inv, Stack, HOTBAR};
use crate::core::items;
use crate::core::local;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::{self, Kind, Me};
use crate::core::value::{BoolValue, ListValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "HitSwap",
    category: Category::Utility,
    description: "Swaps into another weapon on attack, copying its attributes\nAKA BreachSwap, ZeroTick",
    default_key: None,
    visible_by_default: true,
    // (int) -7666507152973844357L
    color: 0xFF00_B07B,
};

const ID_SMASH: &str = "Maces-Smash only";
const ID_BREACH: &str = "Maces-Breach maces";
const ID_DENSITY: &str = "Maces-Density maces";
const ID_STUN: &str = "Maces-Stun slam";
const ID_ITEMS: &str = "Limit to items-bs-alloweditems";

pub struct HitSwap {
    maces: BoolValue,
    smash_only: BoolValue,
    breach: BoolValue,
    density: BoolValue,
    stun_slam: BoolValue,
    axes: BoolValue,
    swords: BoolValue,
    limit_to_items: BoolValue,
    allowed_items: ListValue,
    active: bool,
    attack_pending: bool,
    breach_pending: bool,
    stun: bool,
    stun_second: bool,
    original: Option<u8>,
    ticks: u32,
    own_clicks: u32,
    /// The last attack's decision, for `.debug`.
    seen: String,
}

impl Default for HitSwap {
    fn default() -> Self {
        Self {
            maces: BoolValue::new("Maces", "Maces", true),
            smash_only: BoolValue::new(ID_SMASH, "Smash only", true),
            breach: BoolValue::new(ID_BREACH, "Breach maces", false),
            density: BoolValue::new(ID_DENSITY, "Density maces", true),
            stun_slam: BoolValue::new(ID_STUN, "Stun slam", false),
            axes: BoolValue::new("Axes", "Axes", true),
            swords: BoolValue::new("Swords", "Swords", false),
            limit_to_items: BoolValue::new("Limit to items", "Limit to items", false),
            allowed_items: ListValue::new(ID_ITEMS, "Allowed Items", &["swords"]),
            active: false,
            attack_pending: false,
            breach_pending: false,
            stun: false,
            stun_second: false,
            original: None,
            ticks: 0,
            own_clicks: 0,
            seen: String::new(),
        }
    }
}

fn is_axe(s: &Stack) -> bool {
    s.path().ends_with("_axe")
}

/// The mace choice: any mace, or with Density or Breach wanted (and such a mace on the bar) one
/// with that enchantment.
pub fn mace_ok(s: &Stack, filter: bool, density: bool, breach: bool) -> bool {
    if s.path() != "mace" {
        return false;
    }
    if !filter {
        return true;
    }
    (density && s.enchant("density") > 0) || (breach && s.enchant("breach") > 0) || (!density && !breach)
}

/// What the attack should be made with.
#[derive(Debug, PartialEq, Eq)]
pub enum Pick {
    Slot(u8),
    None,
}

/// The settings that pick a weapon.
#[derive(Clone, Copy)]
pub struct Want {
    pub maces: bool,
    pub axes: bool,
    pub swords: bool,
    pub smash_only: bool,
    pub density: bool,
    pub breach: bool,
}

impl Want {
    fn mace(&self, s: &Stack, filter: bool, smashing: bool) -> bool {
        (!self.smash_only || smashing) && mace_ok(s, filter, self.density, self.breach)
    }

    fn filter(&self, bar: &[Option<Stack>], smashing: bool) -> bool {
        (self.density || self.breach) && bar.iter().flatten().any(|s| self.mace(s, true, smashing))
    }

    /// `findMaceSlot`.
    pub fn mace_slot(&self, bar: &[Option<Stack>], smashing: bool) -> Option<u8> {
        let filter = self.filter(bar, smashing);
        bar.iter().position(|s| s.as_ref().is_some_and(|s| self.mace(s, filter, smashing))).map(|i| i as u8)
    }

    /// `findWeaponSlot`: the first other slot that is an axe against a raised shield, a mace that
    /// smashes, or a sword.
    pub fn weapon_slot(&self, bar: &[Option<Stack>], selected: usize, smashing: bool, shield: bool) -> Pick {
        let filter = self.filter(bar, smashing);
        for (i, s) in bar.iter().enumerate() {
            let Some(s) = s.as_ref().filter(|_| i != selected) else { continue };
            if self.axes && is_axe(s) && shield {
                return Pick::Slot(i as u8);
            }
            if self.maces && self.mace(s, filter, smashing) {
                return Pick::Slot(i as u8);
            }
            if self.swords && s.path().ends_with("_sword") {
                return Pick::Slot(i as u8);
            }
        }
        Pick::None
    }
}

impl HitSwap {
    fn want(&self) -> Want {
        Want {
            maces: self.maces.get(),
            axes: self.axes.get(),
            swords: self.swords.get(),
            smash_only: self.smash_only.get(),
            density: self.density.get(),
            breach: self.breach.get(),
        }
    }

    fn click(&mut self, cx: &mut Cx) {
        cx.actions.push(Action::Click("key.attack"));
        self.own_clicks += 1;
    }

    /// `getTargetPlayer`: a player within 5 blocks and 90 degrees of the view; with whether it
    /// holds up a shield.
    fn target_shield(host: &dyn ClientHost, me: &Me, cx: &Cx) -> bool {
        let h: &dyn Host = host;
        targets::scan(host, me, 6.0)
            .iter()
            .find(|t| t.kind == Kind::Player && t.distance < 5.0 && !cx.social.is_friend(&t.name) && yaw_angle(me.pos, me.rotation.0, t.pos) < 90.0)
            .is_some_and(|t| blocking(host, t.entity, h))
    }

    fn reset(&mut self) {
        (self.active, self.attack_pending, self.breach_pending, self.stun, self.stun_second, self.original, self.ticks) =
            (false, false, false, false, false, None, 0);
    }
}

fn blocking(host: &dyn ClientHost, e: EntityRef, h: &dyn Host) -> bool {
    host.living(e).and_then(|l| l.is_blocking(h)).unwrap_or(false)
}

impl Module for HitSwap {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.maces),
            ValueRef::Bool(&mut self.smash_only),
            ValueRef::Bool(&mut self.breach),
            ValueRef::Bool(&mut self.density),
            ValueRef::Bool(&mut self.stun_slam),
            ValueRef::Bool(&mut self.axes),
            ValueRef::Bool(&mut self.swords),
            ValueRef::Bool(&mut self.limit_to_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            ID_SMASH | ID_BREACH | ID_DENSITY | ID_STUN => self.maces.get(),
            ID_ITEMS => self.limit_to_items.get(),
            _ => true,
        }
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.reset();
        self.own_clicks = 0;
    }

    fn interaction(&mut self, host: &dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent, cx: &mut Cx) -> Flow {
        if event.key != InteractionKey::Attack {
            return Flow::Continue;
        }
        if self.own_clicks > 0 {
            self.own_clicks -= 1;
            return Flow::Continue;
        }
        if self.active || host.observed_screen_id().is_some() {
            return Flow::Continue;
        }
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return Flow::Continue };
        let h: &dyn Host = host;
        if self.limit_to_items.get() && !items::held_matches(&self.allowed_items, host, &me, false) {
            return Flow::Continue;
        }
        if me.living.used_item_hand(h).is_some() || !matches!(host.crosshair_target(), Some(CrosshairTarget::Entity { .. })) {
            return Flow::Continue;
        }
        let bar: Vec<Option<Stack>> = (0..9).map(|i| inv.get(HOTBAR + i).cloned()).collect();
        let selected = inv.selected;
        let held = bar.get(selected).cloned().flatten();
        let smashing = local::will_smash();
        let want = self.want();
        let shield = Self::target_shield(host, &me, cx);
        self.seen = format!("fall {:?} smash {smashing} shield {shield} pick {:?}", local::my_fall(), want.weapon_slot(&bar, selected, smashing, shield));
        if self.stun_slam.get() && want.maces && held.is_some() && shield && want.mace_slot(&bar, smashing).is_some() {
            if held.as_ref().is_some_and(is_axe) {
                // This hit is the axe's; the mace follows next tick.
                (self.original, self.breach_pending, self.active, self.ticks) = (Some(selected as u8), true, true, 0);
                return Flow::Continue;
            }
            let axe = bar.iter().enumerate().position(|(i, s)| i != selected && s.as_ref().is_some_and(is_axe));
            if let Some(axe) = axe {
                cx.actions.push(Action::SelectSlot(axe as u8));
                (self.original, self.stun, self.active, self.ticks, self.attack_pending) = (Some(selected as u8), true, true, 0, true);
                return Flow::Cancel;
            }
        }
        if let Pick::Slot(slot) = want.weapon_slot(&bar, selected, smashing, shield) {
            cx.actions.push(Action::SelectSlot(slot));
            (self.original, self.active, self.ticks, self.attack_pending) = (Some(selected as u8), true, 0, true);
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn debug(&self) -> String {
        self.seen.clone()
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !self.active {
            self.own_clicks = 0;
            return;
        }
        let Some(inv) = Inv::read(host) else { return };
        let bar: Vec<Option<Stack>> = (0..9).map(|i| inv.get(HOTBAR + i).cloned()).collect();
        let mace = self.want().mace_slot(&bar, local::will_smash());
        if self.breach_pending && self.ticks >= 1 {
            if let Some(m) = mace {
                cx.actions.push(Action::SelectSlot(m));
                self.click(cx);
            }
            self.breach_pending = false;
            return;
        }
        if self.attack_pending {
            self.click(cx);
            self.attack_pending = false;
            if self.stun {
                self.stun_second = true;
            }
        }
        if self.stun && self.stun_second && self.ticks >= 1 {
            if let Some(m) = mace {
                cx.actions.push(Action::SelectSlot(m));
                self.click(cx);
            }
            (self.stun, self.stun_second) = (false, false);
            return;
        }
        let restore_after = if self.stun || self.stun_second { 2 } else { 1 };
        let t = self.ticks;
        self.ticks += 1;
        if t > restore_after {
            if let Some(o) = self.original {
                cx.actions.push(Action::SelectSlot(o));
            }
            self.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str, enchants: &[(&str, i32)]) -> Option<Stack> {
        Some(Stack { id: id.into(), count: 1, enchants: enchants.iter().map(|(k, v)| (k.to_string(), *v)).collect(), ..Default::default() })
    }

    #[test]
    fn picks() {
        let want = Want { maces: true, axes: true, swords: false, smash_only: true, density: true, breach: false };
        let bar = vec![s("minecraft:diamond_sword", &[]), s("minecraft:mace", &[]), s("minecraft:mace", &[("density", 2)]), s("minecraft:iron_axe", &[])];
        // Not falling: no mace.
        assert_eq!(want.weapon_slot(&bar, 0, false, false), Pick::None);
        // Falling: the Density mace, since one is on the bar.
        assert_eq!(want.weapon_slot(&bar, 0, true, false), Pick::Slot(2));
        assert_eq!(want.mace_slot(&bar, true), Some(2));
        // A raised shield and no smash: the axe.
        assert_eq!(want.weapon_slot(&bar, 0, false, true), Pick::Slot(3));
        let plain = vec![s("minecraft:diamond_sword", &[]), s("minecraft:mace", &[])];
        assert_eq!(want.weapon_slot(&plain, 0, true, false), Pick::Slot(1));
        let swords = Want { swords: true, maces: false, ..want };
        assert_eq!(swords.weapon_slot(&bar, 1, false, false), Pick::Slot(0));
    }

    #[test]
    fn fall() {
        assert_eq!(local::fall_step(1.0, -0.5, false), 1.5);
        assert_eq!(local::fall_step(1.0, 0.4, false), 1.0);
        assert_eq!(local::fall_step(3.0, -0.5, true), 0.0);
    }
}

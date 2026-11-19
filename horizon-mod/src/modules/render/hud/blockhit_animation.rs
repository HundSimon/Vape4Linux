//! Blockhit Animation (`BlockhitAnimationHudModule`, spec `render/hud/BlockhitAnimation.md`): the 1.7
//! sword-blocking pose in first person while use-item is held or for 200 ms after a swing.
//!
//! Horizon's `render_hand` hook can draw it, but the `Module` trait has no such hook: the state is kept
//! here and `render_blockhit` / `pose` are plain methods for that hook to call.

// Called by a hook the `Module` trait lacks (see the module doc); unused until it is added.
#![allow(dead_code)]

use mod_api::{ClientHost, CrosshairTarget, Host};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};

static INFO: ModuleInfo = ModuleInfo {
    name: "Blockhit Animation",
    category: Category::Hidden,
    description: "Shows 1.7 style blockhit animation constantly when blockhitting",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

const HOLD_MS: u64 = 200;

#[derive(Default)]
pub struct BlockhitAnimationHudModule {
    render_blockhit: bool,
    last_swing: Option<u64>,
}

/// The pure part of `EventPreTick`: the new `render_blockhit` and the swing timer.
pub fn step(holding_sword: bool, use_down: bool, swinging: bool, looking_at_block: bool, now: u64, last_swing: &mut Option<u64>) -> bool {
    let recent = |last: &Option<u64>| last.is_some_and(|t| now.saturating_sub(t) < HOLD_MS);
    if holding_sword && swinging {
        *last_swing = Some(now);
    }
    if holding_sword && use_down && recent(last_swing) {
        return true;
    }
    !looking_at_block && holding_sword && recent(last_swing)
}

/// One step of the first-person transform, in order (the spec's transform for `equip`, `swing`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Translate([f32; 3]),
    /// Degrees about an axis (0 x, 1 y, 2 z).
    Rotate(u8, f32),
    Scale(f32),
}

/// The pose for a held sword (after the view/camera-lag steps, which the hook already has).
pub fn pose(equip: f32, swing: f32) -> Vec<Op> {
    let pi = std::f32::consts::PI;
    let s1 = (swing * swing * pi).sin();
    let s2 = (swing.max(0.0).sqrt() * pi).sin();
    vec![
        Op::Translate([0.56, -0.52, -0.719_999_97]),
        Op::Translate([0.0, equip * -0.6, 0.0]),
        Op::Rotate(1, 45.0),
        Op::Rotate(1, s1 * -20.0),
        Op::Rotate(2, s2 * -20.0),
        Op::Rotate(0, s2 * -80.0),
        Op::Scale(0.4),
        Op::Translate([-0.5, 0.2, 0.0]),
        Op::Rotate(1, 30.0),
        Op::Rotate(0, -80.0),
        Op::Rotate(1, 60.0),
    ]
}

impl BlockhitAnimationHudModule {
    /// Whether `render_hand` should draw the blocking pose instead of vanilla's.
    pub fn render_blockhit(&self) -> bool {
        self.render_blockhit
    }
}

impl Module for BlockhitAnimationHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.render_blockhit = false;
        self.last_swing = None;
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = crate::core::targets::Me::read(host) else {
            self.render_blockhit = false;
            return;
        };
        let h: &dyn Host = host;
        let holding_sword = host.playing()
            && me
                .living
                .hand_item(h, mod_api::Hand::Main)
                .is_some_and(|s| crate::core::items::in_group("swords", &s.item().id(h), false));
        let use_down = host.mapping("key.use").ok().flatten().is_some_and(|m| m.down);
        // The host has no swing-progress read: a held attack button stands in for swinging.
        let swinging = cx.mouse[0];
        let at_block = matches!(host.crosshair_target(), Some(CrosshairTarget::Block { .. }));
        self.render_blockhit = step(holding_sword, use_down, swinging, at_block, cx.now, &mut self.last_swing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_while_use_held_after_swing_and_for_200ms() {
        let mut last = None;
        assert!(!step(true, false, false, false, 0, &mut last));
        assert!(step(true, true, true, true, 0, &mut last));
        assert!(step(true, true, false, true, 150, &mut last));
        assert!(!step(true, true, false, true, 250, &mut last));
        assert!(step(true, false, false, false, 100, &mut Some(0)));
        assert!(!step(true, false, false, true, 100, &mut Some(0)));
        assert!(!step(false, true, true, false, 100, &mut Some(0)));
    }

    #[test]
    fn pose_at_rest() {
        let ops = pose(0.0, 0.0);
        assert_eq!(ops.len(), 11);
        assert_eq!(ops[4], Op::Rotate(2, 0.0));
    }
}

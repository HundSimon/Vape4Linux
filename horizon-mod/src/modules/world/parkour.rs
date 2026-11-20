//! Parkour (`module/utility/Parkour.java`). Jumps for a tick when walking forward off the edge of
//! a block: nothing under the player's box, nor under it moved a block ahead.

use mod_api::{ClientHost, Host, MovementInputEvent};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;

static INFO: ModuleInfo = ModuleInfo {
    name: "Parkour",
    category: Category::World,
    description: "Jumps for you at the edge of blocks.",
    default_key: None,
    visible_by_default: true,
    // (int) -6495356621742786881L
    color: 0xFF8A_36BF,
};

#[derive(Default)]
pub struct Parkour {
    pending: bool,
    was_down: bool,
    /// `movementInput.moveForward > 0` at the last input update.
    forward: bool,
    /// On the ground at the last check. The ground read here comes from the blocks under the
    /// box, so it is false on the tick the box clears the edge, while vanilla's `onGround` (the
    /// vertical move collides before the horizontal one) is still true and the jump works.
    last_ground: bool,
    /// The last check, for `.debug`.
    seen: String,
}

/// The player's box moved `distance` blocks along the view and 0.1 down.
pub fn probe(bbox: [[f64; 3]; 2], yaw: f32, distance: f64) -> [f64; 6] {
    let r = (f64::from(yaw) + 90.0).to_radians();
    let (dx, dz) = (r.cos() * distance, r.sin() * distance);
    let [lo, hi] = bbox;
    [lo[0] + dx, lo[1] - 0.1, lo[2] + dz, hi[0] + dx, hi[1] - 0.1, hi[2] + dz]
}

impl Module for Parkour {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        if self.pending && !self.was_down {
            cx.actions.push(Action::Hold { key: "key.jump", down: false });
        }
        self.pending = false;
    }

    fn movement_input(&mut self, _: &dyn ClientHost, e: &mut MovementInputEvent) {
        self.forward = e.forward > 0.0 || e.forward_key;
    }

    fn debug(&self) -> String {
        self.seen.clone()
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if cx.claims.rotation.owner() == Some("Freecam") {
            return;
        }
        let down = |k| host.mapping(k).ok().flatten().is_some_and(|m| m.down);
        if self.pending {
            if !self.was_down {
                cx.actions.push(Action::Hold { key: "key.jump", down: false });
            }
            self.pending = false;
            self.was_down = false;
            return;
        }
        let Some(me) = Me::read(host) else { return };
        let forward = self.forward || down("key.forward");
        let ground = me.on_ground || self.last_ground;
        self.last_ground = me.on_ground;
        self.seen = format!("jump {} forward {forward} ground {ground}", down("key.jump"));
        if down("key.jump") || !forward || !ground {
            return;
        }
        let h: &dyn Host = host;
        let Some(bbox) = me.entity.bounding_box(h) else { return };
        let solid = |d| me.level.has_collisions(h, probe(bbox, me.rotation.0, d)).unwrap_or(true);
        let (near, far) = (solid(0.0), solid(1.0));
        self.seen += &format!(" near {near} far {far}");
        if !near && !far {
            self.was_down = false;
            cx.actions.push(Action::Hold { key: "key.jump", down: true });
            self.pending = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_moves_forward() {
        let b = [[0.0, 64.0, 0.0], [0.6, 65.8, 0.6]];
        // Yaw 0 faces +z.
        let p = probe(b, 0.0, 1.0);
        assert!((p[2] - 1.0).abs() < 1e-9 && p[0].abs() < 1e-9);
        assert!((p[1] - 63.9).abs() < 1e-9);
    }
}

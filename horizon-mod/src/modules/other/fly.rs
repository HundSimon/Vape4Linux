//! Fly (`module/blatant/Fly.java`). Each tick sets the player's own move: the speed along the input
//! direction, and up or down with jump or sneak.
//!
//! Horizon has no hook on the player's move (`EventMove`), so the velocity is set instead, through
//! `push_player` before the tick's movement; travel's own input acceleration (about 0.02 a tick in
//! the air) still adds to it.
//! Gap: the Java also sends `onGround = false` in its move packets (`EventMotion.setOnGround`), which
//! needs the player sync's packet; not done.

use mod_api::{ClientHost, Host};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{NumberValue, ValueRef};
use crate::core::actions::Action;

static INFO: ModuleInfo = ModuleInfo {
    name: "Fly",
    category: Category::Other,
    description: "Makes you go zoom.",
    default_key: None,
    visible_by_default: false,
    color: 0x0000_C1DE,
};

pub struct Fly {
    speed: NumberValue,
    vertical: NumberValue,
}

impl Default for Fly {
    fn default() -> Self {
        Self {
            speed: NumberValue::new("Speed", "Speed", 0.5, 0.1, 5.0, 0.1),
            vertical: NumberValue::new("Vertical Speed", "Vertical Speed", 0.2, 0.1, 5.0, 0.1),
        }
    }
}

/// `applyHorizontalMove`: the `(x, z)` move for the input `forward`/`strafe` (strafe left is
/// positive) at `yaw`.
pub fn horizontal(forward: f64, strafe: f64, yaw: f32, speed: f64) -> (f64, f64) {
    if forward == 0.0 && strafe == 0.0 {
        return (0.0, 0.0);
    }
    let (mut f, mut s, mut yaw) = (forward, strafe, yaw);
    if f != 0.0 {
        if s > 0.0 {
            yaw += if f > 0.0 { -45.0 } else { 45.0 };
        } else if s < 0.0 {
            yaw += if f > 0.0 { 45.0 } else { -45.0 };
        }
        s = 0.0;
        f = f.signum();
    }
    let a = f64::from(yaw + 90.0).to_radians();
    (f * speed * a.cos() + s * speed * a.sin(), f * speed * a.sin() - s * speed * a.cos())
}

fn down(host: &dyn ClientHost, key: &str) -> bool {
    host.mapping(key).ok().flatten().is_some_and(|m| m.down)
}

impl Module for Fly {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Number(&mut self.speed), ValueRef::Number(&mut self.vertical)]
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        let play = host.playing();
        let key = |k: &str| play && down(host, k);
        let y = if key("key.jump") { self.vertical.get() } else if key("key.sneak") { -self.vertical.get() } else { 0.0 };
        let axis = |a: &str, b: &str| f64::from(i8::from(key(a)) - i8::from(key(b)));
        // `getBaseMoveSpeed`: 0.2873, 20% more per Speed level.
        let amp = me.living.effects(h).unwrap_or_default().iter().find(|e| e.id.id(h) == "minecraft:speed").map(|e| e.amplifier);
        let base = 0.2873 * amp.map_or(1.0, |a| 1.0 + 0.2 * f64::from(a + 1));
        let (x, z) = horizontal(axis("key.forward", "key.back"), axis("key.left", "key.right"), me.rotation.0, self.speed.get().max(base));
        let v = me.velocity;
        cx.actions.push(Action::Push([x - v[0], y - v[1], z - v[2]]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_along_the_view() {
        // Yaw 0 looks to +z.
        let (x, z) = horizontal(1.0, 0.0, 0.0, 1.0);
        assert!(x.abs() < 1e-9 && (z - 1.0).abs() < 1e-9);
        // Strafing left alone at yaw 0 moves to +x.
        let (x, z) = horizontal(0.0, 1.0, 0.0, 1.0);
        assert!((x - 1.0).abs() < 1e-9 && z.abs() < 1e-9);
        // Diagonal keeps the full speed.
        let (x, z) = horizontal(1.0, 1.0, 0.0, 1.0);
        assert!(((x * x + z * z).sqrt() - 1.0).abs() < 1e-9);
        assert_eq!(horizontal(0.0, 0.0, 30.0, 1.0), (0.0, 0.0));
    }
}

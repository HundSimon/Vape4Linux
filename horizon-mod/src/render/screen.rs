//! World-to-GUI projection for 2D overlays (`ClientHost::project`).

use mod_api::ClientHost;

use super::world::Aabb;

/// GUI pixels `[x, y]` (y down) of a world point, or None behind the camera.
pub fn to_gui(host: &dyn ClientHost, at: [f64; 3], size: [f32; 2]) -> Option<[f32; 2]> {
    let [x, y, _] = host.project(at)?;
    Some([(x + 1.0) / 2.0 * size[0], (1.0 - y) / 2.0 * size[1]])
}

/// The screen rectangle `[left, top, right, bottom]` around a box, or None when any corner is
/// behind the camera (the Java skips such entities rather than clipping).
pub fn box_rect(host: &dyn ClientHost, aabb: Aabb, size: [f32; 2]) -> Option<[f32; 4]> {
    let [lo, hi] = aabb;
    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for i in 0..8 {
        let p = [
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ];
        let [x, y] = to_gui(host, p, size)?;
        r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
    }
    Some(r)
}

/// The frame's partial tick, for HUD-layer drawing of world things.
pub fn partial_tick(host: &dyn ClientHost) -> f32 {
    host.camera().map_or(1.0, |c| c.partial_tick)
}

//! World-space shapes for `render_level_stage`: entity boxes, tracers, block highlights.

use mod_api::{WorldDepth, WorldDrawContext, WorldLine, WorldQuad};

pub type Aabb = [[f64; 3]; 2];

/// The 12 edges of a box.
pub fn box_lines(aabb: Aabb, color: u32, width: f32, depth: WorldDepth, out: &mut Vec<WorldLine>) {
    let [lo, hi] = aabb;
    let c = |x: bool, y: bool, z: bool| {
        [
            if x { hi[0] } else { lo[0] },
            if y { hi[1] } else { lo[1] },
            if z { hi[2] } else { lo[2] },
        ]
    };
    const EDGES: [((bool, bool, bool), (bool, bool, bool)); 12] = [
        ((false, false, false), (true, false, false)),
        ((false, false, true), (true, false, true)),
        ((false, true, false), (true, true, false)),
        ((false, true, true), (true, true, true)),
        ((false, false, false), (false, true, false)),
        ((true, false, false), (true, true, false)),
        ((false, false, true), (false, true, true)),
        ((true, false, true), (true, true, true)),
        ((false, false, false), (false, false, true)),
        ((true, false, false), (true, false, true)),
        ((false, true, false), (false, true, true)),
        ((true, true, false), (true, true, true)),
    ];
    for ((ax, ay, az), (bx, by, bz)) in EDGES {
        out.push(WorldLine::new(c(ax, ay, az), c(bx, by, bz), color, width, depth));
    }
}

/// The 6 faces of a box, filled.
pub fn box_quads(aabb: Aabb, color: u32, depth: WorldDepth, out: &mut Vec<WorldQuad>) {
    let [lo, hi] = aabb;
    let p = |x: f64, y: f64, z: f64| [x, y, z];
    let faces = [
        [p(lo[0], lo[1], lo[2]), p(hi[0], lo[1], lo[2]), p(hi[0], lo[1], hi[2]), p(lo[0], lo[1], hi[2])],
        [p(lo[0], hi[1], lo[2]), p(lo[0], hi[1], hi[2]), p(hi[0], hi[1], hi[2]), p(hi[0], hi[1], lo[2])],
        [p(lo[0], lo[1], lo[2]), p(lo[0], hi[1], lo[2]), p(hi[0], hi[1], lo[2]), p(hi[0], lo[1], lo[2])],
        [p(lo[0], lo[1], hi[2]), p(hi[0], lo[1], hi[2]), p(hi[0], hi[1], hi[2]), p(lo[0], hi[1], hi[2])],
        [p(lo[0], lo[1], lo[2]), p(lo[0], lo[1], hi[2]), p(lo[0], hi[1], hi[2]), p(lo[0], hi[1], lo[2])],
        [p(hi[0], lo[1], lo[2]), p(hi[0], hi[1], lo[2]), p(hi[0], hi[1], hi[2]), p(hi[0], lo[1], hi[2])],
    ];
    for corners in faces {
        out.push(WorldQuad::new(corners, color, depth));
    }
}

/// A box grown by `by` on every side.
pub fn expand(aabb: Aabb, by: f64) -> Aabb {
    let [lo, hi] = aabb;
    [[lo[0] - by, lo[1] - by, lo[2] - by], [hi[0] + by, hi[1] + by, hi[2] + by]]
}

/// A box moved by `delta`.
pub fn offset(aabb: Aabb, delta: [f64; 3]) -> Aabb {
    let [lo, hi] = aabb;
    [
        [lo[0] + delta[0], lo[1] + delta[1], lo[2] + delta[2]],
        [hi[0] + delta[0], hi[1] + delta[1], hi[2] + delta[2]],
    ]
}

/// A full block at `pos`.
pub fn block_box(pos: [i32; 3]) -> Aabb {
    let lo = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
    [lo, [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0]]
}

/// Linear interpolation between last tick's and this tick's position.
pub fn lerp3(old: [f64; 3], new: [f64; 3], t: f32) -> [f64; 3] {
    let t = f64::from(t);
    [
        old[0] + (new[0] - old[0]) * t,
        old[1] + (new[1] - old[1]) * t,
        old[2] + (new[2] - old[2]) * t,
    ]
}

/// Draws what the caller collected; draw errors (the view's limits) are dropped.
pub fn flush(draw: &mut dyn WorldDrawContext, lines: &[WorldLine], quads: &[WorldQuad]) {
    if !quads.is_empty() {
        let _ = draw.quads(quads);
    }
    if !lines.is_empty() {
        let _ = draw.lines(lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_has_twelve_edges_and_six_faces() {
        let aabb = block_box([0, 64, 0]);
        let (mut lines, mut quads) = (Vec::new(), Vec::new());
        box_lines(aabb, 0xFFFF_FFFF, 1.0, WorldDepth::ThroughWalls, &mut lines);
        box_quads(aabb, 0x80FF_FFFF, WorldDepth::ThroughWalls, &mut quads);
        assert_eq!((lines.len(), quads.len()), (12, 6));
        assert_eq!(expand(aabb, 0.5)[0], [-0.5, 63.5, -0.5]);
    }
}

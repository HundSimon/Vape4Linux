//! Reads of the client's copy of the world that the host has no direct call for: whether a box
//! stands on blocks, and whether a straight line is clear of block collision shapes (vanilla's
//! `hasLineOfSight` clip uses the collider shape too).

use mod_api::ClientHost;

/// Block collision boxes of `pos`, in world coordinates.
fn boxes(host: &dyn ClientHost, pos: [i32; 3]) -> impl Iterator<Item = [f64; 6]> {
    let [x, y, z] = pos.map(f64::from);
    host.block_collision(pos).into_iter().map(move |b| [b[0] + x, b[1] + y, b[2] + z, b[3] + x, b[4] + y, b[5] + z])
}

/// Whether a box `[min, max]` touches a collision shape within `depth` below its bottom face
/// (`Entity.onGround` as the player's own physics would set it).
pub fn on_ground(host: &dyn ClientHost, bbox: [[f64; 3]; 2], depth: f64) -> bool {
    let [lo, hi] = bbox;
    let probe = [lo[0] + 1e-3, lo[1] - depth, lo[2] + 1e-3, hi[0] - 1e-3, lo[1] + 1e-3, hi[2] - 1e-3];
    for bx in probe[0].floor() as i32..=probe[3].floor() as i32 {
        for by in probe[1].floor() as i32..=probe[4].floor() as i32 {
            for bz in probe[2].floor() as i32..=probe[5].floor() as i32 {
                if boxes(host, [bx, by, bz]).any(|b| overlaps(&b, &probe)) {
                    return true;
                }
            }
        }
    }
    false
}

fn overlaps(a: &[f64; 6], b: &[f64; 6]) -> bool {
    a[0] < b[3] && a[3] > b[0] && a[1] < b[4] && a[4] > b[1] && a[2] < b[5] && a[5] > b[2]
}

/// Where the segment `from -> to` enters `b`, as a fraction of its length.
pub fn segment_hits(from: [f64; 3], to: [f64; 3], b: &[f64; 6]) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for i in 0..3 {
        let d = to[i] - from[i];
        let (lo, hi) = (b[i], b[i + 3]);
        if d.abs() < 1e-12 {
            if from[i] < lo || from[i] > hi {
                return None;
            }
            continue;
        }
        let (mut a, mut c) = ((lo - from[i]) / d, (hi - from[i]) / d);
        if a > c {
            std::mem::swap(&mut a, &mut c);
        }
        t0 = t0.max(a);
        t1 = t1.min(c);
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

/// The block cells a segment passes through, in order (Amanatides and Woo).
pub fn cells(from: [f64; 3], to: [f64; 3], max: usize) -> Vec<[i32; 3]> {
    let mut cell = from.map(|v| v.floor() as i32);
    let end = to.map(|v| v.floor() as i32);
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let step = d.map(|v| if v > 0.0 { 1 } else if v < 0.0 { -1 } else { 0 });
    let mut t_max = [0.0f64; 3];
    let mut t_delta = [f64::INFINITY; 3];
    for i in 0..3 {
        if step[i] != 0 {
            let next = if step[i] > 0 { f64::from(cell[i] + 1) } else { f64::from(cell[i]) };
            t_max[i] = (next - from[i]) / d[i];
            t_delta[i] = f64::from(step[i]) / d[i];
        } else {
            t_max[i] = f64::INFINITY;
        }
    }
    let mut out = vec![cell];
    while cell != end && out.len() < max {
        let i = if t_max[0] < t_max[1] { if t_max[0] < t_max[2] { 0 } else { 2 } } else if t_max[1] < t_max[2] { 1 } else { 2 };
        if t_max[i] > 1.0 {
            break;
        }
        cell[i] += step[i];
        t_max[i] += t_delta[i];
        out.push(cell);
    }
    out
}

/// Whether nothing solid lies between `from` and `to`.
pub fn line_clear(host: &dyn ClientHost, from: [f64; 3], to: [f64; 3]) -> bool {
    cells(from, to, 256).into_iter().all(|c| boxes(host, c).all(|b| segment_hits(from, to, &b).is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_and_cells() {
        let unit = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        assert_eq!(segment_hits([-1.0, 0.5, 0.5], [2.0, 0.5, 0.5], &unit), Some(1.0 / 3.0));
        assert_eq!(segment_hits([-1.0, 2.5, 0.5], [2.0, 2.5, 0.5], &unit), None);
        let c = cells([0.5, 0.5, 0.5], [3.5, 0.5, 0.5], 100);
        assert_eq!(c, vec![[0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0]]);
        let c = cells([0.5, 0.5, 0.5], [-1.5, 1.5, 0.5], 100);
        assert_eq!(c.first(), Some(&[0, 0, 0]));
        assert_eq!(c.last(), Some(&[-2, 1, 0]));
    }
}

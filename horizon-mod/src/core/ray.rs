//! Look rays against entity boxes, for modules that pick their own target (Reach, HitBoxes).

use super::targets::Target;

/// The unit look vector of a view (`Entity.calculateViewVector`).
pub fn look(yaw: f32, pitch: f32) -> [f64; 3] {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()]
}

/// The distance along the ray `from + dir * t` at which it enters the box, inflated by `grow`; 0
/// when `from` is inside. None on a miss.
pub fn hit(from: [f64; 3], dir: [f64; 3], bbox: [[f64; 3]; 2], grow: f64) -> Option<f64> {
    let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
    for i in 0..3 {
        let (lo, hi) = (bbox[0][i] - grow, bbox[1][i] + grow);
        if dir[i].abs() < 1e-12 {
            if from[i] < lo || from[i] > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - from[i]) / dir[i], (hi - from[i]) / dir[i]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far && far >= 0.0).then_some(near.max(0.0))
}

/// The nearest target whose box (inflated by `grow`) the ray meets within `range`.
pub fn pick<'a>(targets: &'a [Target], eye: [f64; 3], dir: [f64; 3], range: f64, grow: f64) -> Option<(&'a Target, f64)> {
    targets
        .iter()
        .filter_map(|t| hit(eye, dir, t.bbox, grow).filter(|d| *d <= range).map(|d| (t, d)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_axes() {
        let v = look(0.0, 0.0);
        assert!((v[2] - 1.0).abs() < 1e-9 && v[0].abs() < 1e-9);
        let v = look(90.0, 0.0);
        assert!((v[0] + 1.0).abs() < 1e-9);
        let v = look(0.0, 90.0);
        assert!((v[1] + 1.0).abs() < 1e-9);
    }

    #[test]
    fn box_hits() {
        let b = [[-0.3, 0.0, 2.7], [0.3, 1.8, 3.3]];
        assert!((hit([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], b, 0.0).unwrap() - 2.7).abs() < 1e-9);
        assert!(hit([0.5, 1.0, 0.0], [0.0, 0.0, 1.0], b, 0.0).is_none());
        assert!((hit([0.5, 1.0, 0.0], [0.0, 0.0, 1.0], b, 0.3).unwrap() - 2.4).abs() < 1e-9);
        assert!(hit([0.0, 1.0, 0.0], [0.0, 0.0, -1.0], b, 0.0).is_none());
        assert_eq!(hit([0.0, 1.0, 3.0], [0.0, 0.0, 1.0], b, 0.0), Some(0.0));
    }
}

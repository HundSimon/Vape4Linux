//! A time-sliced walk over a box of blocks around the player. Search, SpawnerFinder and
//! BedPlates scan far more blocks than one tick may read; each tick they take a budget of
//! positions from where the last tick stopped, and the walk wraps when the box is done.

#[derive(Default)]
pub struct Sweep {
    cursor: u64,
}

impl Sweep {
    pub fn reset(&mut self) {
        self.cursor = 0;
    }

    /// Visits up to `budget` positions of the box `center +- radius` (per axis), continuing from
    /// the last call. Returns true when the walk reached the end of the box (and starts over).
    pub fn run(&mut self, center: [i32; 3], radius: [i32; 3], budget: usize, mut visit: impl FnMut([i32; 3])) -> bool {
        let [rx, ry, rz] = radius.map(|r| r.max(0));
        let (w, h, d) = (i64::from(2 * rx + 1), i64::from(2 * ry + 1), i64::from(2 * rz + 1));
        let total = (w * h * d) as u64;
        if self.cursor >= total {
            self.cursor = 0;
        }
        for _ in 0..budget {
            if self.cursor >= total {
                self.cursor = 0;
                return true;
            }
            let c = self.cursor as i64;
            self.cursor += 1;
            let y = c % h;
            let rest = c / h;
            let z = rest % d;
            let x = rest / d;
            visit([center[0] + x as i32 - rx, center[1] + y as i32 - ry, center[2] + z as i32 - rz]);
        }
        false
    }
}

/// `minecraft:diamond_ore` for `Diamond Ore`, `diamond_ore` or `minecraft:diamond_ore`.
pub fn block_id(name: &str) -> String {
    let n = name.trim().to_ascii_lowercase().replace(' ', "_");
    if n.contains(':') { n } else { format!("minecraft:{n}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_the_whole_box_then_wraps() {
        let mut s = Sweep::default();
        let mut seen = Vec::new();
        assert!(!s.run([10, 64, 10], [1, 1, 1], 10, |p| seen.push(p)));
        assert!(s.run([10, 64, 10], [1, 1, 1], 100, |p| seen.push(p)));
        assert_eq!(seen.len(), 27);
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 27);
        assert_eq!(seen[0], [9, 63, 9]);
    }

    #[test]
    fn block_ids() {
        assert_eq!(block_id("Diamond Ore"), "minecraft:diamond_ore");
        assert_eq!(block_id("mod:thing"), "mod:thing");
    }
}

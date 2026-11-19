//! Last tick's and this tick's position of entities near the player, for render interpolation.
//! The host reports only the current position; vanilla renders `lerp(old, pos, partial)`, where
//! `old` is the position at the start of the tick. Sampling at the end of every client tick gives
//! the same pair.

use std::collections::HashMap;

use mod_api::{ClientHost, EntityRef, Host};

use super::targets::{self, Me, Target};

/// Entities this far from the player are tracked (render distance for entity visuals).
pub const RADIUS: f64 = 160.0;

#[derive(Default)]
pub struct Positions {
    map: HashMap<EntityRef, ([f64; 3], [f64; 3])>,
    /// Living entities within `RADIUS` at the last tick (the local player left out). Render
    /// modules read this instead of scanning every frame; combat modules scan fresh.
    pub living: Vec<Target>,
}

impl Positions {
    /// Once a client tick, after entities moved (`client_tick_post`).
    pub fn update(&mut self, host: &dyn ClientHost) {
        let Some(me) = Me::read(host) else {
            self.clear();
            return;
        };
        let h: &dyn Host = host;
        let [x, y, z] = me.pos;
        let min = [x - RADIUS, y - RADIUS, z - RADIUS];
        let max = [x + RADIUS, y + RADIUS, z + RADIUS];
        let entities = me.level.entities_in(h, min, max).unwrap_or_default();
        let mut next = HashMap::with_capacity(entities.len());
        for e in entities {
            if let Some(pos) = e.position(h) {
                let old = self.map.get(&e).map_or(pos, |(_, cur)| *cur);
                next.insert(e, (old, pos));
            }
        }
        self.map = next;
        self.living = targets::scan(host, &me, RADIUS);
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.living.clear();
    }

    /// `(old, current)`, or None for an entity not seen at the last tick.
    pub fn pair(&self, entity: EntityRef) -> Option<([f64; 3], [f64; 3])> {
        self.map.get(&entity).copied()
    }

    /// `bbox` moved to where the entity is drawn at `partial` (the box is from the last tick).
    pub fn lerp_box(&self, entity: EntityRef, bbox: crate::render::world::Aabb, partial: f32) -> crate::render::world::Aabb {
        match self.pair(entity) {
            Some((old, cur)) => {
                let at = crate::render::world::lerp3(old, cur, partial);
                crate::render::world::offset(bbox, [at[0] - cur[0], at[1] - cur[1], at[2] - cur[2]])
            }
            None => bbox,
        }
    }

    /// The position to draw at `partial`; falls back to `current` for an untracked entity.
    pub fn lerp(&self, entity: EntityRef, current: [f64; 3], partial: f32) -> [f64; 3] {
        match self.pair(entity) {
            Some((old, cur)) => crate::render::world::lerp3(old, cur, partial),
            None => current,
        }
    }
}

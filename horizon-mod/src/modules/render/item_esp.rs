//! ItemESP (`module/render/ItemESP.java`, `module/render/item/ItemESPGroup.java`; spec
//! `render/ItemESP.md`): name tags over dropped items, optionally merged into groups.

use std::collections::HashMap;

use mod_api::{ClientHost, DrawContext, EntityRef, Host, ItemStack};

use super::entity_kit::{self, Label};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "ItemESP",
    category: Category::Render,
    description: "Renders tags on dropped items.",
    default_key: None,
    visible_by_default: true,
    // 48779
    color: 0xFF00_BE8B,
};

/// How far from the player dropped items are collected.
const RADIUS: f64 = 100.0;

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `ItemESPGroup`: items drawn as one tag. `K` identifies an item entity.
#[derive(Clone, Debug)]
pub struct Group<K> {
    pub members: Vec<(K, [f64; 3])>,
    pub center: [f64; 3],
    pub prev: [f64; 3],
}

impl<K: Copy + Eq> Group<K> {
    pub fn new(key: K, pos: [f64; 3]) -> Self {
        Self { members: vec![(key, pos)], center: pos, prev: pos }
    }

    fn recenter(&mut self) {
        let n = self.members.len().max(1) as f64;
        let mut c = [0.0; 3];
        for (_, p) in &self.members {
            for i in 0..3 {
                c[i] += p[i];
            }
        }
        self.center = [c[0] / n, c[1] / n, c[2] / n];
    }

    /// `update`: forget members that left, or lie farther than the group radius from its centre.
    /// `viewer_dist` is the viewer's distance to the first member.
    pub fn update(&mut self, viewer_dist: f64, current: &HashMap<K, [f64; 3]>)
    where
        K: std::hash::Hash,
    {
        self.prev = self.center;
        let max_radius = (viewer_dist / 5.0).max(1.5);
        let center = self.center;
        self.members.retain_mut(|(k, p)| match current.get(k) {
            Some(now) if dist3(center, *now) <= max_radius => {
                *p = *now;
                true
            }
            _ => false,
        });
        if !self.members.is_empty() {
            self.recenter();
        }
    }

    /// `addItem`: a running mean of the centre.
    pub fn add(&mut self, key: K, pos: [f64; 3]) {
        let n = self.members.len() as f64;
        if self.members.is_empty() {
            self.center = pos;
            self.prev = pos;
        } else {
            for i in 0..3 {
                self.center[i] = (self.center[i] * n + pos[i]) / (n + 1.0);
            }
        }
        self.members.push((key, pos));
    }

    pub fn merge(&mut self, other: Group<K>) {
        self.members.extend(other.members);
        self.recenter();
    }

    pub fn contains(&self, key: K) -> bool {
        self.members.iter().any(|(k, _)| *k == key)
    }
}

/// `mergeNearbyGroups`: groups whose centres are closer than the radius of their average viewer
/// distance fold into the earlier one. `rep_dist` gives the viewer's distance to a group's first member.
pub fn merge_nearby<K: Copy + Eq>(groups: &mut Vec<Group<K>>, rep_dist: impl Fn(&Group<K>) -> f64) {
    let mut i = 0;
    while i < groups.len() {
        let mut j = i + 1;
        while j < groups.len() {
            let avg = (rep_dist(&groups[i]) + rep_dist(&groups[j])) / 2.0;
            if dist3(groups[i].center, groups[j].center) <= (avg / 5.0).max(1.5) {
                let other = groups.remove(j);
                groups[i].merge(other);
            } else {
                j += 1;
            }
        }
        i += 1;
    }
}

struct Dropped {
    stack: ItemStack,
    name: String,
    pos: [f64; 3],
}

pub struct ItemEsp {
    distance: BoolValue,
    group_items: BoolValue,
    auto_scale: BoolValue,
    scale: NumberValue,
    whitelist_only: BoolValue,
    allowed: ListValue,
    items: HashMap<EntityRef, Dropped>,
    groups: Vec<Group<EntityRef>>,
    viewer: [f64; 3],
    was_grouped: bool,
}

impl Default for ItemEsp {
    fn default() -> Self {
        Self {
            distance: BoolValue::new("Distance", "Distance", false),
            group_items: BoolValue::new("Group Items", "Group Items", false),
            auto_scale: BoolValue::new("Auto Scale", "Auto Scale", true),
            scale: NumberValue::new("Scale", "Scale", 1.0, 0.1, 1.5, 0.1),
            whitelist_only: BoolValue::new("Whitelist Only", "Whitelist Only", false),
            allowed: ListValue::new("Whitelist Only-itemesp-alloweditems", "Allowed Items", &[]),
            items: HashMap::new(),
            groups: Vec::new(),
            viewer: [0.0; 3],
            was_grouped: false,
        }
    }
}

impl ItemEsp {
    fn allowed(&self, host: &dyn ClientHost, stack: &ItemStack) -> bool {
        let entries: Vec<_> = self.allowed.items.iter().filter(|e| e.enabled).collect();
        entries.is_empty() || entries.iter().any(|e| items::entry_matches(&e.text, host, Some(stack), None))
    }

    fn rep_dist(&self, g: &Group<EntityRef>) -> f64 {
        g.members.first().map_or(0.0, |(_, p)| dist3(self.viewer, *p))
    }

    /// `EventPostTick`.
    fn collect(&mut self, host: &dyn ClientHost) {
        let Some(me) = Me::read(host) else {
            self.items.clear();
            self.groups.clear();
            return;
        };
        let h: &dyn Host = host;
        self.viewer = me.pos;
        let [x, y, z] = me.pos;
        let found = me
            .level
            .entities_in(h, [x - RADIUS, y - RADIUS, z - RADIUS], [x + RADIUS, y + RADIUS, z + RADIUS])
            .unwrap_or_default();
        let mut next = HashMap::new();
        for e in found {
            let Some(item) = host.item_entity(e) else { continue };
            let (Some(stack), Some(pos)) = (item.stack(h), e.position(h)) else { continue };
            if self.whitelist_only.get() && !self.allowed(host, &stack) {
                continue;
            }
            let name = host.hover_name(&stack);
            next.insert(e, Dropped { stack, name, pos });
        }
        self.items = next;

        let grouped = self.group_items.get();
        if grouped != self.was_grouped {
            self.groups.clear();
            self.was_grouped = grouped;
        }
        if !grouped {
            self.groups = self.items.iter().map(|(e, i)| Group::new(*e, i.pos)).collect();
            return;
        }
        let current: HashMap<EntityRef, [f64; 3]> = self.items.iter().map(|(e, i)| (*e, i.pos)).collect();
        let viewer = self.viewer;
        for g in &mut self.groups {
            let d = g.members.first().map_or(0.0, |(_, p)| dist3(viewer, *p));
            g.update(d, &current);
        }
        self.groups.retain(|g| !g.members.is_empty());
        let mut groups = std::mem::take(&mut self.groups);
        merge_nearby(&mut groups, |g| self.rep_dist(g));
        self.groups = groups;
        for (e, item) in &self.items {
            if self.groups.iter().any(|g| g.contains(*e)) {
                continue;
            }
            let radius = (dist3(viewer, item.pos) / 5.0).max(1.5);
            match self.groups.iter_mut().find(|g| dist3(g.center, item.pos) <= radius) {
                Some(g) => g.add(*e, item.pos),
                None => self.groups.push(Group::new(*e, item.pos)),
            }
        }
    }

    /// `(name, count)` of a group's stacks; in grouped mode equal stacks add up.
    fn stacks(&self, g: &Group<EntityRef>) -> Vec<(String, u32)> {
        let mut out: Vec<(&ItemStack, String, u32)> = Vec::new();
        for (e, _) in &g.members {
            let Some(item) = self.items.get(e) else { continue };
            let count = item.stack.count();
            if self.group_items.get() {
                if let Some(slot) = out.iter_mut().find(|s| s.0.is_stackable_with(&item.stack)) {
                    slot.2 += count;
                    continue;
                }
            }
            out.push((&item.stack, item.name.clone(), count));
        }
        out.into_iter().map(|(_, n, c)| (n, c)).collect()
    }
}

impl Module for ItemEsp {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.distance),
            ValueRef::Bool(&mut self.group_items),
            ValueRef::Bool(&mut self.auto_scale),
            ValueRef::Number(&mut self.scale),
            ValueRef::Bool(&mut self.whitelist_only),
            ValueRef::List(&mut self.allowed),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Whitelist Only-itemesp-alloweditems" || self.whitelist_only.get()
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.items.clear();
        self.groups.clear();
    }

    fn level_unload(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.items.clear();
        self.groups.clear();
    }

    fn tick_post(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        self.collect(host);
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {
        let Some(cam) = host.camera() else { return };
        let size = draw.size();
        for g in &self.groups {
            let Some((first, _)) = g.members.first() else { continue };
            let stacks = self.stacks(g);
            if stacks.is_empty() {
                continue;
            }
            let at = if g.members.len() == 1 {
                cx.positions.lerp(*first, g.center, cam.partial_tick)
            } else {
                crate::render::world::lerp3(g.prev, g.center, cam.partial_tick)
            };
            let Some((p, dist)) = entity_kit::anchor(host, &cam, [at[0], at[1] + 0.75, at[2]], size) else { continue };
            let viewer_dist = dist3(self.viewer, g.members[0].1);
            let k = entity_kit::label_scale(&cam, size[1], dist, self.auto_scale.get(), self.scale.get());
            let lines: Vec<String> = stacks
                .iter()
                .enumerate()
                .map(|(i, (name, count))| {
                    let prefix = if self.distance.get() && i == 0 {
                        format!("§a[§f{}§a]§r ", viewer_dist as i32)
                    } else {
                        String::new()
                    };
                    let suffix = if *count > 1 { format!("§r x{count}") } else { String::new() };
                    format!("{prefix}{name}{suffix}")
                })
                .collect();
            Label { lines: &lines, fill: 0x4014_1414, border: None, color: 0xFFFF_FFFF }.draw(draw, p, k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_mean_and_update() {
        let mut g = Group::new(1u32, [0.0, 0.0, 0.0]);
        g.add(2, [2.0, 0.0, 0.0]);
        assert_eq!(g.center, [1.0, 0.0, 0.0]);
        // Item 2 moved far away: it leaves the group (radius 1.5 close by).
        let mut now = HashMap::new();
        now.insert(1u32, [0.0, 0.0, 0.0]);
        now.insert(2u32, [9.0, 0.0, 0.0]);
        g.update(2.0, &now);
        assert_eq!(g.members.len(), 1);
        assert_eq!(g.prev, [1.0, 0.0, 0.0]);
        assert_eq!(g.center, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn nearby_groups_merge() {
        let mut groups = vec![Group::new(1u32, [0.0; 3]), Group::new(2, [1.0, 0.0, 0.0]), Group::new(3, [40.0, 0.0, 0.0])];
        merge_nearby(&mut groups, |_| 5.0);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].members.len(), 2);
    }
}

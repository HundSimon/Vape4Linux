//! ChestSteal (`module/world/ChestSteal.java`). Shift-clicks a chest's items into the inventory
//! when it opens, with a random delay that grows with the distance between slots, then closes
//! it. "Best only" takes just the armour, weapons and tools better than anything already owned.
//!
//! Horizon gap: Vape also held back for 100 ms after the player's own clicks in the chest
//! (`EventWindowClick`); there is no hook for clicks on a menu screen, so that guard is left out.

use mod_api::{ClientHost, MenuClick};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, Stack};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{BoolValue, ListValue, RangeValue, ValueRef};
use crate::modules::inventory::refill::list_matches;

static INFO: ModuleInfo = ModuleInfo {
    name: "ChestSteal",
    category: Category::World,
    description: "Take items upon opening a chest",
    default_key: None,
    visible_by_default: true,
    // -208
    color: 0xFFFF_FF30,
};

pub struct ChestSteal {
    check_menu: BoolValue,
    best_only: BoolValue,
    keep_open: BoolValue,
    shuffle: BoolValue,
    click_delay: RangeValue,
    blacklist: ListValue,
    pending: Vec<usize>,
    started: bool,
    closing: bool,
    stealing: bool,
    previous: Option<usize>,
    click_at: u64,
    action_at: u64,
    opened_at: u64,
    last_window: Option<i32>,
}

impl Default for ChestSteal {
    fn default() -> Self {
        Self {
            check_menu: BoolValue::new("Check in menu", "Check in menu", false),
            best_only: BoolValue::new("Best only", "Best only", false),
            keep_open: BoolValue::new("Keep open", "Keep open", false),
            shuffle: BoolValue::new("Shuffle", "Shuffle", false),
            click_delay: RangeValue::new("Click delay", "Click delay", (150.0, 200.0), 50.0, 300.0, 5.0),
            blacklist: ListValue::new("cheatsteal-blacklisted", "Blacklisted", &[]),
            pending: Vec::new(),
            started: false,
            closing: false,
            stealing: false,
            previous: None,
            click_at: 0,
            action_at: 0,
            opened_at: 0,
            last_window: None,
        }
    }
}

/// Rows of a chest-like menu (`minecraft:generic_9x3` → 3).
pub fn chest_rows(kind: &str) -> Option<usize> {
    kind.strip_prefix("minecraft:generic_9x")?.parse().ok()
}

/// The chest rows of the open menu. A client gets no menu type, so a container whose own slots
/// come in whole rows of nine (1 to 6) counts; a dispenser's 3x3 also passes as one row.
fn open_chest_rows(inv: &Inv) -> Option<usize> {
    if inv.is_player_menu() || inv.screen.is_none() {
        return None;
    }
    if let Some(kind) = inv.kind.as_deref() {
        return chest_rows(kind);
    }
    let own = inv.slots.len().checked_sub(36)?;
    (own % 9 == 0 && (1..=6).contains(&(own / 9))).then_some(own / 9)
}

fn grid(slot: usize) -> (f64, f64) {
    ((slot % 9) as f64, (slot / 9) as f64)
}

fn slot_distance(a: usize, b: usize) -> f64 {
    let ((ax, ay), (bx, by)) = (grid(a), grid(b));
    ((ax - bx).powi(2) + (ay - by).powi(2)).sqrt()
}

/// `calculateSlotTravelDelay`: 30 ms a slot of distance, none under three slots away. With no
/// previous slot (Vape's -1) the distance is from column -1 of the first row.
pub fn travel_delay(previous: Option<usize>, slot: usize) -> u64 {
    let (px, py) = previous.map_or((-1.0, 0.0), grid);
    let (sx, sy) = grid(slot);
    let d = ((sx - px).powi(2) + (sy - py).powi(2)).sqrt();
    if d < 3.0 { 0 } else { (d * 30.0) as u64 }
}

/// Poison, Harming, Slowness, Weakness, Blindness.
fn harmful(s: &Stack) -> bool {
    s.is_splash() && ["poison", "instant_damage", "slowness", "weakness", "blindness"].iter().any(|e| s.has_effect(e))
}

/// The kind `ChestStealBestSlotTracker` files an item under, and its score.
fn gear(s: &Stack) -> Option<(usize, f64)> {
    let p = s.path();
    if let Some(a) = inventory::armor_slot(&s.id) {
        return Some((a - inventory::HELMET, inventory::armor_score(s)));
    }
    let tool = |k| Some((k, inventory::tool_score(s)));
    match () {
        _ if p.ends_with("_sword") => Some((4, inventory::weapon_score(s))),
        _ if p == "bow" => Some((5, inventory::bow_score(s))),
        _ if p.ends_with("_pickaxe") => tool(6),
        _ if p.ends_with("_axe") => tool(7),
        _ if p.ends_with("_shovel") => tool(8),
        _ if p.ends_with("_hoe") => tool(9),
        _ => None,
    }
}

/// The chest slots to take: everything not blacklisted and not a harmful potion; with
/// `best_only`, other items plus the single best piece of gear of each kind, when it beats
/// what the player has (`player` slots).
pub fn plan(chest: &[Option<Stack>], player: &[Option<Stack>], best_only: bool, blacklisted: impl Fn(&Stack) -> bool) -> Vec<usize> {
    let mut out = Vec::new();
    // Sword, bow, armour, tools: (slot, score); a player's item has no slot.
    let mut best: [(Option<usize>, f64); 10] = [(None, f64::MIN); 10];
    for (i, s) in chest.iter().enumerate() {
        let Some(s) = s else { continue };
        if blacklisted(s) || harmful(s) {
            continue;
        }
        if best_only {
            if let Some((k, score)) = gear(s) {
                if score > best[k].1 {
                    best[k] = (Some(i), score);
                }
                continue;
            }
        }
        out.push(i);
    }
    if best_only {
        for s in player.iter().flatten() {
            if let Some((k, score)) = gear(s) {
                if score > best[k].1 {
                    best[k] = (None, score);
                }
            }
        }
        // Vape's order: sword, boots, leggings, chestplate, helmet, pickaxe, axe, shovel, hoe, bow.
        for k in [4, 3, 2, 1, 0, 6, 7, 8, 9, 5] {
            if let Some(i) = best[k].0 {
                out.push(i);
            }
        }
    }
    out
}

impl ChestSteal {
    fn reset(&mut self, now: u64) {
        self.click_at = now;
        self.action_at = now;
        self.pending.clear();
        self.closing = false;
        self.previous = None;
        self.stealing = false;
        self.started = false;
    }

    fn delay(&self, cx: &mut Cx) -> u64 {
        inventory::delay_ms(&self.click_delay, cx.rng)
    }
}

impl Module for ChestSteal {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.check_menu),
            ValueRef::Bool(&mut self.best_only),
            ValueRef::Bool(&mut self.keep_open),
            ValueRef::Bool(&mut self.shuffle),
            ValueRef::Range(&mut self.click_delay),
            ValueRef::List(&mut self.blacklist),
        ]
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.inventory.unlock(INFO.name);
        self.reset(cx.now);
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let now = cx.now;
        if !inventory::exclusive(&mut cx.claims.inventory, INFO.name, self.stealing) {
            self.stealing = false;
            return;
        }
        let Some(inv) = Inv::read(host) else { return };
        let Some(rows) = open_chest_rows(&inv) else {
            self.reset(now);
            self.last_window = None;
            return;
        };
        if self.last_window != Some(inv.window) {
            self.last_window = Some(inv.window);
            self.opened_at = now;
        }
        if inv.carried || now.saturating_sub(self.opened_at) < 150 {
            return;
        }
        let size = rows * 9;
        if self.closing {
            let (a, b) = (self.delay(cx) + 200, self.delay(cx) + 200);
            if now.saturating_sub(self.click_at) >= a && now.saturating_sub(self.action_at) >= b {
                cx.actions.push(Action::CloseScreen);
                self.reset(now);
            }
            return;
        }
        if self.check_menu.get() {
            let title = host.screen_title().unwrap_or_default().to_ascii_lowercase();
            if title != "chest" && title != "large chest" {
                self.reset(now);
                return;
            }
        }
        let player = inv.slots.get(size..).unwrap_or(&[]);
        let full = player.iter().take(36).all(Option::is_some);
        if !self.keep_open.get() && full {
            self.closing = true;
            self.click_at = now;
            self.action_at = now;
            self.stealing = false;
            return;
        }
        if !self.started {
            self.click_at = now;
            self.action_at = now;
            let chest = &inv.slots[..size.min(inv.slots.len())];
            let list = &self.blacklist;
            self.pending = plan(chest, player, self.best_only.get(), |s| !list.items.is_empty() && list_matches(list, s));
            if self.shuffle.get() {
                for i in (1..self.pending.len()).rev() {
                    self.pending.swap(i, cx.rng.below(i as i64 + 1) as usize);
                }
                let from = self.previous.unwrap_or(0);
                self.pending.sort_by(|a, b| slot_distance(*a, from).total_cmp(&(slot_distance(*b, from) + 1.0)));
            }
            self.started = true;
            return;
        }
        if let Some(&slot) = self.pending.first() {
            let travel = travel_delay(self.previous, slot);
            let (a, b) = (self.delay(cx) + travel, self.delay(cx) + 100);
            if now.saturating_sub(self.click_at) >= a && now.saturating_sub(self.action_at) >= b {
                self.stealing = true;
                self.previous = Some(slot);
                if inv.get(slot).is_some() {
                    cx.actions.push(Action::MenuClick(vec![MenuClick::QuickMove { slot }]));
                    self.action_at = now;
                }
                self.click_at = now;
                self.pending.remove(0);
            }
        } else {
            self.stealing = false;
            if !self.keep_open.get() {
                self.closing = true;
                self.click_at = now;
            }
            self.previous = None;
        }
        inventory::exclusive(&mut cx.claims.inventory, INFO.name, self.stealing);
    }

    fn debug(&self) -> String {
        format!(
            "pending {:?} closing {} stealing {} started {} window {:?}",
            self.pending, self.closing, self.stealing, self.started, self.last_window
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str) -> Option<Stack> {
        Some(Stack { id: id.into(), count: 1, ..Default::default() })
    }

    #[test]
    fn plans() {
        assert_eq!(chest_rows("minecraft:generic_9x6"), Some(6));
        assert_eq!(chest_rows("minecraft:hopper"), None);
        let chest = vec![s("minecraft:dirt"), s("minecraft:iron_sword"), s("minecraft:diamond_sword"), None, s("minecraft:iron_helmet")];
        assert_eq!(plan(&chest, &[], false, |_| false), vec![0, 1, 2, 4]);
        assert_eq!(plan(&chest, &[], true, |_| false), vec![0, 2, 4]);
        // A better helmet already owned keeps the chest's.
        let mine = vec![s("minecraft:diamond_helmet")];
        assert_eq!(plan(&chest, &mine, true, |_| false), vec![0, 2]);
        assert_eq!(plan(&chest, &[], false, |s| s.id.ends_with("dirt")), vec![1, 2, 4]);
        assert_eq!(travel_delay(Some(0), 1), 0);
        assert_eq!(travel_delay(Some(0), 8), 240);
    }
}

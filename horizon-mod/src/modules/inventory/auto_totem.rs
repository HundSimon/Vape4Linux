//! AutoTotem (`module/utility/AutoTotem.java`). Moves a totem into the off hand with a
//! number-key swap, opening the inventory for it, or "silently": the click goes out with no
//! screen while movement, clicks and the view are held for a moment.

use mod_api::{ClientHost, DrawContext, Flow, MenuClick, MouseButtonPreEvent, MovementInputEvent, SwapWith};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, Queue, OFFHAND, STORAGE};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rng::Rng;
use crate::core::value::{BoolValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoTotem",
    category: Category::Inventory,
    description: "Automatically equips totems to your offhand",
    default_key: None,
    visible_by_default: true,
    // -43691
    color: 0xFFFF_5555,
};

const ID_SILENT: &str = "Open inventory-Silent open";
const ID_MOVE_DELAY: &str = "Open inventory-Silent open-Silent move delay";
const ID_CLOSE: &str = "Open inventory-Silent open-Close inventory";

pub struct AutoTotem {
    open_inventory: BoolValue,
    silent_open: BoolValue,
    silent_move_delay: RangeValue,
    close_inventory: BoolValue,
    inventory_only: BoolValue,
    random_slot: BoolValue,
    delay: RangeValue,
    extra_randomization: BoolValue,
    show_totem_count: BoolValue,
    queue: Queue,
    /// `delayTimer` / `delayDuration`: the wait after a screen change or an opened inventory.
    wait_from: u64,
    wait: u64,
    click_from: u64,
    click_wait: u64,
    /// `actionTimer`: the last silent click, for releasing the held input.
    action_from: u64,
    inventory_open: bool,
    silent_active: bool,
    suppress_input: bool,
    close_pending: bool,
    totems: u32,
}

impl Default for AutoTotem {
    fn default() -> Self {
        Self {
            open_inventory: BoolValue::new("Open inventory", "Open inventory", true),
            silent_open: BoolValue::new(ID_SILENT, "Silent open", false),
            silent_move_delay: RangeValue::new(ID_MOVE_DELAY, "Silent move delay", (100.0, 120.0), 50.0, 200.0, 1.0),
            close_inventory: BoolValue::new(ID_CLOSE, "Close inventory", true),
            inventory_only: BoolValue::new("Inventory only", "Inventory only", false),
            random_slot: BoolValue::new("Random slot", "Random slot", true),
            delay: RangeValue::new("Delay", "Delay", (100.0, 120.0), 50.0, 200.0, 1.0),
            extra_randomization: BoolValue::new("Extra randomization", "Extra randomization", true),
            show_totem_count: BoolValue::new("Show totem count", "Show totem count", false),
            queue: Queue::default(),
            wait_from: 0,
            wait: 1,
            click_from: 0,
            click_wait: 1,
            action_from: 0,
            inventory_open: false,
            silent_active: false,
            suppress_input: false,
            close_pending: false,
            totems: 0,
        }
    }
}

/// `computeDelay`: the plain range pick, or a normal spread around its middle with an
/// occasional long pause.
pub fn compute_delay(range: &RangeValue, extra: bool, rng: &mut Rng) -> f64 {
    if !extra {
        return range.pick(rng.unit());
    }
    let (min, max) = (range.low, range.high);
    let spread = (max - min).max(1.0);
    let mut d = (min + spread * 0.5 + rng.normal() * (spread / 4.0).max(1.0)).clamp(min, max);
    if rng.unit() < 0.18 {
        let lo = (spread * 1.25).max(120.0);
        let hi = (spread * 3.25).max(350.0);
        d += lo + (hi - lo) * rng.unit();
    }
    d
}

fn is_totem(s: &inventory::Stack) -> bool {
    s.id.contains("totem_of_undying")
}

/// The count's colour: red below 2, yellow below 4, green from 4.
pub fn count_color(n: u32) -> u32 {
    match n {
        0..=1 => 0xFFFF_1414,
        2..=3 => 0xFFFF_F912,
        _ => 0xFF02_BE3A,
    }
}

impl AutoTotem {
    fn next_delay(&self, cx: &mut Cx) -> u64 {
        (compute_delay(&self.delay, self.extra_randomization.get(), cx.rng) as u64).max(1)
    }

    fn reset_wait(&mut self, cx: &mut Cx) {
        self.wait_from = cx.now;
        self.wait = self.next_delay(cx);
    }

    fn reset_click(&mut self, cx: &mut Cx) {
        self.click_from = cx.now;
        self.click_wait = self.next_delay(cx);
    }

    fn release_view(&mut self, cx: &mut Cx) {
        if self.silent_active {
            cx.claims.rotation.release(INFO.name);
        }
        self.silent_active = false;
    }

    fn close(&mut self, inv: &Inv, cx: &mut Cx) {
        if self.inventory_open {
            if self.silent_active {
                self.release_view(cx);
            } else if self.close_inventory.get() && inv.screen.is_some() {
                cx.actions.push(Action::CloseScreen);
            }
        }
        self.inventory_open = false;
        self.close_pending = false;
    }

    fn open(&mut self, cx: &mut Cx) {
        if self.silent_open.get() {
            let rot = &mut cx.claims.rotation;
            if rot.is_blocked_for(INFO.name) && !rot.acquire(INFO.name) {
                return;
            }
            rot.acquire(INFO.name);
            self.silent_active = true;
            self.suppress_input = true;
            self.action_from = cx.now;
        } else {
            cx.actions.push(Action::OpenInventory);
        }
        self.inventory_open = true;
        self.reset_wait(cx);
    }

    fn pick_slot(&self, inv: &Inv, rng: &mut Rng) -> Option<usize> {
        let slots: Vec<usize> = STORAGE.filter(|&i| inv.get(i).is_some_and(is_totem)).collect();
        if slots.is_empty() {
            None
        } else if self.random_slot.get() {
            Some(slots[rng.below(slots.len() as i64) as usize])
        } else {
            Some(slots[0])
        }
    }
}

impl Module for AutoTotem {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.open_inventory),
            ValueRef::Bool(&mut self.silent_open),
            ValueRef::Range(&mut self.silent_move_delay),
            ValueRef::Bool(&mut self.close_inventory),
            ValueRef::Bool(&mut self.inventory_only),
            ValueRef::Bool(&mut self.random_slot),
            ValueRef::Range(&mut self.delay),
            ValueRef::Bool(&mut self.extra_randomization),
            ValueRef::Bool(&mut self.show_totem_count),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        let open = self.open_inventory.get();
        match id {
            ID_SILENT => open,
            ID_MOVE_DELAY => open && self.silent_open.get(),
            ID_CLOSE => open && !self.silent_open.get(),
            _ => true,
        }
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 99);
        self.reset_wait(cx);
        self.reset_click(cx);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.release_view(cx);
        cx.claims.inventory.unlock(INFO.name);
        self.queue.reset();
        self.inventory_open = false;
        self.close_pending = false;
        self.suppress_input = false;
    }

    fn movement_input(&mut self, _: &dyn ClientHost, e: &mut MovementInputEvent) {
        if self.suppress_input {
            e.forward = 0.0;
            e.strafe = 0.0;
            e.jump = false;
            e.sneak = false;
            e.sprint = false;
            (e.forward_key, e.backward_key, e.left_key, e.right_key) = (false, false, false, false);
        }
    }

    fn mouse_button(&mut self, _: &dyn ClientHost, _: &mut MouseButtonPreEvent, _: &mut Cx) -> Flow {
        if self.suppress_input { Flow::Cancel } else { Flow::Continue }
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let now = cx.now;
        if self.suppress_input {
            let hold = inventory::delay_ms(&self.silent_move_delay, cx.rng);
            if now.saturating_sub(self.action_from) >= hold {
                self.suppress_input = false;
            }
        }
        let Some(inv) = Inv::read(host) else { return };
        self.totems = inv.count_of(is_totem);
        if !inventory::exclusive(&mut cx.claims.inventory, INFO.name, !self.queue.is_empty()) {
            self.queue.clear();
            return;
        }
        if self.queue.track_screen(inv.screen.as_deref(), now) {
            self.reset_wait(cx);
        }
        let h: &dyn mod_api::Host = host;
        let dead = host.local_player().and_then(|p| host.living(p.entity())).and_then(|l| l.health(h)).is_some_and(|hp| hp <= 0.0);
        if dead {
            if self.inventory_open && self.silent_active {
                self.close(&inv, cx);
            }
            return;
        }
        if !inv.is_player_menu() {
            return;
        }
        let silent = self.inventory_open && self.silent_active;
        if silent {
            self.action_from = now;
        }
        let in_inv = silent || inv.in_inventory_screen();
        if self.open_inventory.get() && !in_inv {
            self.queue.clear();
        }
        if self.inventory_only.get() && !in_inv {
            self.queue.clear();
            return;
        }
        if now.saturating_sub(self.wait_from) < self.wait {
            return;
        }
        if !self.queue.is_empty() {
            if now.saturating_sub(self.click_from) >= self.click_wait {
                self.queue.step_now(cx.actions);
                self.action_from = now;
                self.reset_click(cx);
            }
            return;
        }
        if self.close_pending {
            self.close(&inv, cx);
            return;
        }
        if inv.get(OFFHAND).is_some_and(is_totem) {
            if self.inventory_open {
                self.close_pending = true;
                self.reset_wait(cx);
            }
            return;
        }
        if let Some(slot) = self.pick_slot(&inv, cx.rng) {
            if self.open_inventory.get() && !inv.in_inventory_screen() && !silent {
                self.open(cx);
                return;
            }
            if in_inv {
                self.inventory_open = true;
            }
            self.queue.push(MenuClick::Swap { slot, with: SwapWith::Offhand });
            self.reset_click(cx);
        }
        if self.inventory_open && self.queue.is_empty() {
            self.close_pending = true;
            self.reset_wait(cx);
        }
        inventory::exclusive(&mut cx.claims.inventory, INFO.name, !self.queue.is_empty());
    }

    fn hud(&mut self, _: &dyn ClientHost, draw: &mut dyn DrawContext, _: &mut Cx) {
        if !self.show_totem_count.get() {
            return;
        }
        let [w, h] = draw.size();
        let text = self.totems.to_string();
        let tw = draw.text_width(&text);
        draw.text(&text, [(w - tw) / 2.0, h / 2.0 + 8.0], count_color(self.totems), true);
    }

    fn debug(&self) -> String {
        format!(
            "totems {} queued {} open {} silent {} hold {} closing {}",
            self.totems,
            self.queue.len(),
            self.inventory_open,
            self.silent_active,
            self.suppress_input,
            self.close_pending
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_stay_in_range() {
        let r = RangeValue::new("Delay", "Delay", (100.0, 120.0), 50.0, 200.0, 1.0);
        let mut rng = Rng::seeded(7);
        for _ in 0..500 {
            let d = compute_delay(&r, false, &mut rng);
            assert!((100.0..=120.0).contains(&d));
            let d = compute_delay(&r, true, &mut rng);
            // The long pause adds at most 350 on top.
            assert!((100.0..=120.0 + 350.0).contains(&d), "{d}");
        }
        assert_eq!(count_color(1), 0xFFFF_1414);
        assert_eq!(count_color(4), 0xFF02_BE3A);
    }
}

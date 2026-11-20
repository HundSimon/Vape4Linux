//! AutoFish (`module/utility/AutoFish.java`). Casts the rod, reels in when a fish bites, and
//! casts again. "Refill rods" moves a rod from the inventory to the hotbar when the held one
//! breaks.
//!
//! Horizon gaps: a client's entity walk leaves the bobber out and the host does not say what a
//! bobber hooked, so the bobber is followed by its sounds: the throw sound after a cast says it
//! is out, and the splash the server plays when a fish bites is the bite (the Java watched the
//! bobber's motion). "Recast caught" is never seen, and "Recast ground" recasts after 45 seconds
//! without a bite, as a bobber on the ground never gets one.

use mod_api::{ClientHost, MenuClick, SwapWith};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, HOTBAR, MAIN};
use crate::core::local;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::sounds;
use crate::core::targets::Me;
use crate::core::value::{BoolValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoFish",
    category: Category::World,
    description: "Automatically fishes for you.",
    default_key: None,
    visible_by_default: true,
    // 12452021 is 0x00BE00B5; text is drawn opaque.
    color: 0xFFBE_00B5,
};

const ID_CLICK_DELAY: &str = "Refill rods-Click delay";
const THROW: &str = "minecraft:entity.fishing_bobber.throw";
const SPLASH: &str = "minecraft:entity.fishing_bobber.splash";
/// How far from the player a bite splash counts as ours.
const BITE_RANGE: f64 = 40.0;
/// Without a bite for this long, "Recast ground" casts again.
const GROUND_MS: u64 = 45_000;

pub struct AutoFish {
    recast_ground: BoolValue,
    recast_caught: BoolValue,
    refill_rods: BoolValue,
    click_delay: RangeValue,
    /// The bobber is out, as far as the sounds tell.
    out: bool,
    /// A use was clicked at `use_at` (client tick `use_tick`) and its result is not heard yet.
    pending: bool,
    use_at: u64,
    use_tick: u64,
    /// When the bobber went out (client tick and ms).
    out_tick: u64,
    out_at: u64,
    refilling: bool,
    clicked: bool,
    click_at: u64,
    done: bool,
    bites: u32,
}

impl Default for AutoFish {
    fn default() -> Self {
        Self {
            recast_ground: BoolValue::new("Recast ground", "Recast ground", false),
            recast_caught: BoolValue::new("Recast caught", "Recast caught", false),
            refill_rods: BoolValue::new("Refill rods", "Refill rods", true),
            click_delay: RangeValue::new(ID_CLICK_DELAY, "Click delay", (75.0, 125.0), 50.0, 200.0, 5.0),
            out: false,
            pending: false,
            use_at: 0,
            use_tick: 0,
            out_tick: 0,
            out_at: 0,
            refilling: false,
            clicked: false,
            click_at: 0,
            done: false,
            bites: 0,
        }
    }
}

fn is_rod(id: &str) -> bool {
    id == "minecraft:fishing_rod"
}

fn near(a: [f64; 3], b: [f64; 3], r: f64) -> bool {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= r * r
}

impl AutoFish {
    fn reset(&mut self) {
        (self.out, self.pending, self.refilling, self.clicked) = (false, false, false, false);
    }

    /// Clicks use: casts when the bobber is in, reels in when it is out.
    fn use_rod(&mut self, cx: &mut Cx) {
        cx.actions.push(Action::Click("key.use"));
        (self.pending, self.use_at, self.use_tick) = (true, cx.now, local::now_tick());
    }

    fn close_refill(&mut self, cx: &mut Cx) {
        if self.refilling {
            self.refilling = false;
            cx.actions.push(Action::CloseScreen);
        }
    }

    /// No rod in hand: hold one from the hotbar, or move one there.
    fn refill(&mut self, inv: &Inv, cx: &mut Cx) {
        if let Some(i) = (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| is_rod(&s.id))) {
            if inv.screen.is_some() {
                self.close_refill(cx);
            } else if inv.selected != i {
                cx.actions.push(Action::SelectSlot(i as u8));
            }
            return;
        }
        let main_rod = (MAIN..HOTBAR).find(|&i| inv.get(i).is_some_and(|s| is_rod(&s.id)));
        let Some(slot) = main_rod.filter(|_| self.refill_rods.get()) else {
            self.done = true;
            return;
        };
        if !inv.in_inventory_screen() {
            if inv.screen.is_some() {
                self.close_refill(cx);
            } else {
                self.refilling = true;
                cx.actions.push(Action::OpenInventory);
            }
            return;
        }
        if !self.clicked {
            (self.clicked, self.click_at) = (true, cx.now);
        } else if cx.now.saturating_sub(self.click_at) >= inventory::delay_ms(&self.click_delay, cx.rng) {
            cx.actions.push(Action::MenuClick(vec![MenuClick::Swap { slot, with: SwapWith::Hotbar(0) }]));
            self.clicked = false;
        }
    }
}

impl Module for AutoFish {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.recast_ground),
            ValueRef::Bool(&mut self.recast_caught),
            ValueRef::Bool(&mut self.refill_rods),
            ValueRef::Range(&mut self.click_delay),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != ID_CLICK_DELAY || self.refill_rods.get()
    }

    fn on_enable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.reset();
        self.done = false;
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.reset();
    }

    fn wants_disable(&self) -> bool {
        self.done
    }

    fn debug(&self) -> String {
        format!("out {} pending {} bites {}", self.out, self.pending, self.bites)
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
        if !inv.get(HOTBAR + inv.selected).is_some_and(|s| is_rod(&s.id)) {
            self.out = false;
            self.refill(&inv, cx);
            return;
        }
        if inv.screen.is_some() {
            self.close_refill(cx);
            return;
        }
        let now = cx.now;
        if self.pending {
            // A cast is heard as the throw; a reel-in makes no throw.
            let thrown = sounds::heard_since(THROW, self.use_tick).iter().any(|s| near(s.pos, me.pos, 4.0));
            if thrown {
                (self.pending, self.out, self.out_tick, self.out_at) = (false, true, local::now_tick(), now);
            } else if now.saturating_sub(self.use_at) >= 1000 {
                // Nothing went out: it was in, or this reeled it in. Cast again.
                (self.pending, self.out) = (false, false);
            }
            return;
        }
        if !self.out {
            self.use_rod(cx);
            return;
        }
        // The bobber needs a second in the water before a splash is a bite.
        let bite = sounds::heard_since(SPLASH, self.out_tick + 20).iter().any(|s| near(s.pos, me.pos, BITE_RANGE));
        if bite {
            self.bites += 1;
            self.out = false;
            // Reel in; no throw follows, so a second later it casts again.
            self.use_rod(cx);
            return;
        }
        if self.recast_ground.get() && now.saturating_sub(self.out_at) >= GROUND_MS {
            self.out = false;
            self.use_rod(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance() {
        assert!(near([0.0, 0.0, 0.0], [3.0, 0.0, 0.0], 4.0));
        assert!(!near([0.0, 0.0, 0.0], [3.0, 3.0, 0.0], 4.0));
    }
}

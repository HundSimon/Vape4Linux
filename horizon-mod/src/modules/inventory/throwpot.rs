//! Throwpot (`module/utility/Throwpot.java`). A one-shot, usually on a bind: selects each
//! healing item on the hotbar in turn, uses it (soup can then be dropped), returns to the slot
//! it started on and turns itself off. Vape runs this on a thread with sleeps; here the same
//! steps are planned up front and run on rendered frames.

use mod_api::{ClientHost, Host};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, Stack, HOTBAR};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rng::Rng;
use crate::core::value::{BoolValue, ModeValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Throwpot",
    category: Category::Inventory,
    description: "Throws or consumes healing items automatically or upon pressing keybind",
    default_key: None,
    visible_by_default: true,
    color: 0,
};

const ID_SCROLL_DELAY: &str = "Scroll-Scroll delay";
/// Vape's `Thread.sleep(51)` between a key press and its release.
const KEY_MS: u64 = 51;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Select(u8),
    UseUp,
    UseClick,
    Drop,
    UseDown,
}

/// One step: wait `wait` ms after the previous one, then do `op`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub wait: u64,
    pub op: Op,
}

pub struct Throwpot {
    kind: ModeValue,
    mode: ModeValue,
    delay: RangeValue,
    scroll: BoolValue,
    scroll_delay: NumberValue,
    random: BoolValue,
    throw_bowls: BoolValue,
    steps: Vec<Step>,
    next: usize,
    last: u64,
    active: bool,
}

impl Default for Throwpot {
    fn default() -> Self {
        Self {
            kind: ModeValue::new("Type", "Type", &["Both", "Pots", "Soup"], 0),
            mode: ModeValue::new("Mode", "Mode", &["Dynamic", "Single"], 0),
            delay: RangeValue::new("Delay", "Delay", (80.0, 115.0), 0.0, 200.0, 1.0),
            scroll: BoolValue::new("Scroll", "Scroll", false),
            scroll_delay: NumberValue::new(ID_SCROLL_DELAY, "Scroll delay", 100.0, 0.0, 200.0, 1.0),
            random: BoolValue::new("Random", "Random", false),
            throw_bowls: BoolValue::new("Throw bowls", "Throw bowls", true),
            steps: Vec::new(),
            next: 0,
            last: 0,
            active: false,
        }
    }
}

fn is_soup(s: &Stack) -> bool {
    s.path() == "mushroom_stew"
}

/// The first effect heals (`ItemStackScoreUtil.i`): Instant Health or Regeneration.
fn healing_potion(s: &Stack) -> Option<f64> {
    let e = s.effects.first()?;
    (e.id.ends_with("instant_health") || e.id.ends_with("regeneration")).then(|| 4.0 * f64::from(e.amplifier + 1))
}

/// `collectHealingItems`: the hotbar slots to use, in hotbar or random order. "Dynamic" takes as
/// many as heal without going over max health.
pub fn collect(
    hotbar: &[Option<Stack>],
    soup: bool,
    pots: bool,
    single: bool,
    health: f64,
    max_health: f64,
    order: &[usize],
) -> Vec<(usize, bool)> {
    let mut out = Vec::new();
    let mut queued = 0.0;
    for &i in order {
        let Some(s) = hotbar.get(i).and_then(Option::as_ref) else { continue };
        if is_soup(s) && soup {
            if single {
                out.push((i, true));
                break;
            }
            if queued + 8.0 + health.floor() <= max_health {
                queued += 8.0;
                out.push((i, true));
            }
        }
        if !(pots && s.is_splash()) {
            continue;
        }
        let Some(heal) = healing_potion(s) else { continue };
        if single {
            out.push((i, false));
            break;
        }
        if queued + heal + health.floor() <= max_health {
            queued += heal;
            out.push((i, false));
        }
    }
    out
}

impl Throwpot {
    fn plan(&self, items: &mut [(usize, bool)], saved: u8, use_held: bool, rng: &mut Rng) -> Vec<Step> {
        // `ItemDataComparator`: nearest to the held slot first.
        items.sort_by_key(|(s, _)| (*s as i32 - i32::from(saved)).abs());
        let scroll = self.scroll.get();
        let sd = self.scroll_delay.get() as u64;
        let mut steps = Vec::new();
        let mut cur = saved;
        let mut wait = 0;
        let mut restore = false;
        let push = |steps: &mut Vec<Step>, wait: &mut u64, op| {
            steps.push(Step { wait: *wait, op });
            *wait = 0;
        };
        for &(slot, soup) in items.iter() {
            let slot = slot as u8;
            for s in scroll_slots(cur, slot, scroll) {
                push(&mut steps, &mut wait, Op::Select(s));
                if scroll {
                    wait += sd;
                }
            }
            cur = slot;
            if use_held && soup {
                push(&mut steps, &mut wait, Op::UseUp);
                wait += KEY_MS;
                restore = true;
            }
            push(&mut steps, &mut wait, Op::UseClick);
            wait += KEY_MS;
            if self.throw_bowls.get() && soup {
                push(&mut steps, &mut wait, Op::Drop);
                wait += KEY_MS;
            }
            wait += inventory::delay_ms(&self.delay, rng);
        }
        for s in scroll_slots(cur, saved, scroll) {
            push(&mut steps, &mut wait, Op::Select(s));
            if scroll {
                wait += sd;
            }
        }
        if restore {
            push(&mut steps, &mut wait, Op::UseDown);
        }
        steps
    }
}

/// The slots `selectHotbarSlot` passes through: every one from `from` to `to` when scrolling.
pub fn scroll_slots(from: u8, to: u8, scroll: bool) -> Vec<u8> {
    if !scroll {
        return vec![to];
    }
    if to >= from { (from..=to).collect() } else { (to..=from).rev().collect() }
}

impl Module for Throwpot {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.kind),
            ValueRef::Mode(&mut self.mode),
            ValueRef::Range(&mut self.delay),
            ValueRef::Bool(&mut self.scroll),
            ValueRef::Number(&mut self.scroll_delay),
            ValueRef::Bool(&mut self.random),
            ValueRef::Bool(&mut self.throw_bowls),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != ID_SCROLL_DELAY || self.scroll.get()
    }

    fn on_enable(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        self.active = false;
        self.steps.clear();
        self.next = 0;
        let h: &dyn Host = host;
        let (Some(inv), Some(player)) = (Inv::read(host), host.local_player()) else { return };
        if inv.screen.is_some() {
            return;
        }
        let Some(living) = host.living(player.entity()) else { return };
        let health = f64::from(living.health(h).unwrap_or(20.0));
        let max = f64::from(living.max_health(h).unwrap_or(20.0));
        let hotbar: Vec<Option<Stack>> = (0..9).map(|i| inv.get(HOTBAR + i).cloned()).collect();
        let mut order: Vec<usize> = (0..9).collect();
        if self.random.get() {
            for i in (1..9).rev() {
                order.swap(i, cx.rng.below(i as i64 + 1) as usize);
            }
        }
        let (soup, pots) = (!self.kind.is("Pots"), !self.kind.is("Soup"));
        let mut items = collect(&hotbar, soup, pots, self.mode.is("Single"), health, max, &order);
        if items.is_empty() {
            return;
        }
        let saved = inv.selected as u8;
        self.steps = self.plan(&mut items, saved, cx.mouse[1], cx.rng);
        self.last = cx.now;
        self.active = true;
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.steps.clear();
        self.active = false;
    }

    fn wants_disable(&self) -> bool {
        !self.active
    }

    fn frame(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        while let Some(step) = self.steps.get(self.next) {
            if cx.now.saturating_sub(self.last) < step.wait {
                return;
            }
            cx.actions.push(match step.op {
                Op::Select(s) => Action::SelectSlot(s),
                Op::UseUp => Action::Hold { key: "key.use", down: false },
                Op::UseDown => Action::Hold { key: "key.use", down: true },
                Op::UseClick => Action::Click("key.use"),
                Op::Drop => Action::Click("key.drop"),
            });
            self.last = cx.now;
            self.next += 1;
        }
        self.active = false;
    }

    fn debug(&self) -> String {
        format!("step {}/{} {:?}", self.next, self.steps.len(), self.steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inventory::potion_effects;

    fn pot(id: &str) -> Option<Stack> {
        Some(Stack { id: "minecraft:splash_potion".into(), count: 1, effects: potion_effects(id), ..Default::default() })
    }

    #[test]
    fn dynamic_does_not_overheal() {
        let mut bar = vec![None; 9];
        bar[2] = pot("minecraft:strong_healing");
        bar[4] = pot("minecraft:strong_healing");
        bar[6] = pot("minecraft:poison");
        let order: Vec<usize> = (0..9).collect();
        // 10 health, 20 max: one strong pot (8) fits, two (16) do not.
        assert_eq!(collect(&bar, true, true, false, 10.0, 20.0, &order), vec![(2, false)]);
        assert_eq!(collect(&bar, true, true, false, 2.0, 20.0, &order), vec![(2, false), (4, false)]);
        assert_eq!(collect(&bar, true, true, true, 19.0, 20.0, &order), vec![(2, false)]);
        assert!(collect(&bar, true, false, false, 2.0, 20.0, &order).is_empty());
    }

    #[test]
    fn scrolling() {
        assert_eq!(scroll_slots(2, 5, true), vec![2, 3, 4, 5]);
        assert_eq!(scroll_slots(5, 3, true), vec![5, 4, 3]);
        assert_eq!(scroll_slots(5, 3, false), vec![3]);
    }
}

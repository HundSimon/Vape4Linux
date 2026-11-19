//! RightClicker (`module/combat/RightClicker.java`; specs `combat/RightClicker.md` and
//! `combat/ClickerMod.md`). Clicks `key.use` while the physical right button is held.

use mod_api::ClientHost;

use crate::core::actions::Action;
use crate::core::clicks::{ClickCycle, Engine, Jitter, split};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::unit_deg;
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, ModeValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "RightClicker",
    category: Category::Combat,
    description: "",
    default_key: None,
    visible_by_default: true,
    // `(int) MODULE_ID` in `ClickerMod`.
    color: 0xFFFF_0B11,
};

pub struct RightClicker {
    cps: RangeValue,
    start_delay: NumberValue,
    randomization: ModeValue,
    jitter_on: BoolValue,
    use_whitelist: BoolValue,
    allowed_items: ListValue,

    engine: Engine,
    cycle: ClickCycle,
    jitter: Jitter,
}

impl Default for RightClicker {
    fn default() -> Self {
        Self {
            cps: RangeValue::new("CPS", "CPS", (7.0, 13.0), 1.0, 20.0, 0.1),
            start_delay: NumberValue::new("Start Delay", "Start Delay", 0.0, 0.0, 1000.0, 1.0),
            randomization: ModeValue::new("Randomization", "Randomization", &["Normal", "Extra", "Extra+"], 2),
            jitter_on: BoolValue::new("Jitter", "Jitter", false),
            use_whitelist: BoolValue::new("Use item whitelist", "Use item whitelist", false),
            allowed_items: ListValue::new(
                "Use item whitelist-autoclicker-allowed-items",
                "Item whitelist",
                &["blocks"],
            ),
            engine: Engine::default(),
            cycle: ClickCycle::default(),
            jitter: Jitter::default(),
        }
    }
}

impl Module for RightClicker {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Range(&mut self.cps),
            ValueRef::Number(&mut self.start_delay),
            ValueRef::Mode(&mut self.randomization),
            ValueRef::Bool(&mut self.jitter_on),
            ValueRef::Bool(&mut self.use_whitelist),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            "Use item whitelist-autoclicker-allowed-items" => self.use_whitelist.get(),
            _ => true,
        }
    }

    fn detailed_suffix(&self) -> Option<String> {
        Some(format!("{}-{}cps", self.cps.low as i64, self.cps.high as i64))
    }

    fn on_disable(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.cycle.reset();
    }

    fn tick_pre(&mut self, _: &dyn ClientHost, _: &mut Cx) {
        self.jitter.tick();
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };

        let (yu, pu) = self.jitter.take_units();
        if (yu != 0.0 || pu != 0.0) && host.playing() {
            let unit = unit_deg(host.input_options().sensitivity);
            let (yaw, pitch) = me.rotation;
            cx.actions.push(Action::Rotate { yaw: yaw + yu * unit, pitch: (pitch + pu * unit).clamp(-90.0, 90.0) });
        }

        // `Hold to Click` is always true: the physical right button activates the cycle.
        let held = host.window_focused() && cx.mouse[1];
        let can_click = host.playing()
            && !cx.claims.right_click_use.is_locked()
            && !cx.claims.mouse_buttons.is_locked_for(INFO.name)
            && (!self.use_whitelist.get() || items::held_matches(&self.allowed_items, host, &me, true));

        let (mode, cps, now) = (self.randomization.index, (self.cps.low, self.cps.high), cx.now);
        let start_delay = self.start_delay.get().max(0.0) as u64;
        let engine = &mut self.engine;
        let rng = &mut *cx.rng;
        let poll = self.cycle.poll(now, held, can_click, start_delay, || {
            let delay = engine.next_delay(mode, cps, now, rng);
            split(delay, cps.0, rng)
        });
        for _ in 0..poll.presses {
            cx.actions.push(Action::Click("key.use"));
            if self.jitter_on.get() {
                self.jitter.generate(cx.rng);
            }
        }
    }
}

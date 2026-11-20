//! LeftClicker, saved as "AutoClicker" (`module/combat/LeftClicker.java`; specs `combat/LeftClicker.md`
//! and `combat/ClickerMod.md`). Clicks attack while the left button is held, can hold attack down
//! to mine, and can wait for an entity under the crosshair.
//!
//! Reference module: values with dependent (prefixed) ids, a tick-pre state update, a per-frame
//! click cycle, jitter through the sensitivity grid, and claims/signals from other modules.

use mod_api::{ClientHost, CrosshairTarget};

use crate::core::actions::Action;
use crate::core::clicks::{ClickCycle, Engine, Jitter, split};
use crate::core::items;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::unit_deg;
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, ModeValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AutoClicker",
    category: Category::Combat,
    description: "",
    default_key: None,
    visible_by_default: true,
    // `(int) MODULE_ID` in `ClickerMod`.
    color: 0xFFFF_0B11,
};

pub struct LeftClicker {
    hold_to_click: BoolValue,
    trigger_mode: BoolValue,
    break_blocks: BoolValue,
    break_delay: RangeValue,
    break_whitelist: BoolValue,
    break_items: ListValue,
    cps: RangeValue,
    randomization: ModeValue,
    jitter_on: BoolValue,
    limit_items: BoolValue,
    allowed_items: ListValue,

    engine: Engine,
    cycle: ClickCycle,
    jitter: Jitter,
    /// The cycle may not click (`computeBlocked`).
    blocked: bool,
    /// The crosshair is on a block long enough: attack is held down to mine.
    breaking: bool,
    /// When the left button went down or the crosshair last left a block (`breakBlockTimer`).
    break_timer: u64,
    holding_attack: bool,
}

impl Default for LeftClicker {
    fn default() -> Self {
        Self {
            hold_to_click: BoolValue::new("Hold to click", "Hold to click", true),
            trigger_mode: BoolValue::new("Trigger mode", "Trigger mode", false),
            break_blocks: BoolValue::new("Break blocks", "Break blocks", false),
            break_delay: RangeValue::new("Break blocks-Break blocks delay", "Break blocks delay", (0.0, 10.0), 0.0, 2000.0, 1.0),
            break_whitelist: BoolValue::new("Break blocks-Break blocks whitelist", "Break blocks whitelist", false),
            break_items: ListValue::new(
                "Break blocks-Break blocks whitelist-autoclicker-blockbreak-items",
                "Items",
                &["pickaxes", "shovels"],
            ),
            cps: RangeValue::new("CPS", "CPS", (6.0, 13.0), 1.0, 20.0, 0.1),
            randomization: ModeValue::new("Randomization", "Randomization", &["Normal", "Extra", "Extra+"], 1),
            jitter_on: BoolValue::new("Jitter", "Jitter", false),
            limit_items: BoolValue::new("Limit items", "Limit items", false),
            allowed_items: ListValue::new("Limit items-autoclicker-allowed-items", "Item whitelist", &["swords"]),
            engine: Engine::default(),
            cycle: ClickCycle::default(),
            jitter: Jitter::default(),
            blocked: false,
            breaking: false,
            break_timer: 0,
            holding_attack: false,
        }
    }
}

impl LeftClicker {
    /// `shouldAllowClick`: false while mining a block under the crosshair.
    fn should_allow_click(&mut self, host: &dyn ClientHost, me: &Me, cx: &mut Cx) -> bool {
        if !cx.mouse[0] {
            self.break_timer = cx.now;
            return true;
        }
        if !self.break_blocks.get() {
            return true;
        }
        let delay = self.break_delay.pick(cx.rng.unit()) as u64;
        if cx.now.saturating_sub(self.break_timer) < delay {
            return true;
        }
        if !host.playing() {
            return true;
        }
        if self.break_whitelist.get() && !items::held_matches(&self.break_items, host, me, false) {
            return true;
        }
        if matches!(host.crosshair_target(), Some(CrosshairTarget::Block { .. })) {
            return false;
        }
        self.break_timer = cx.now;
        true
    }

    /// `ClickerMod.shouldDeferAttack`.
    fn should_defer(&self, host: &dyn ClientHost, me: &Me, cx: &Cx) -> bool {
        match host.crosshair_target() {
            Some(CrosshairTarget::Entity { entity, .. }) => {
                
                cx.claims.hit_select_pause && me.on_ground && crate::core::local::invulnerable_of(entity) > 12
            }
            _ => self.trigger_mode.get() && host.playing(),
        }
    }

    fn release_mining(&mut self, cx: &mut Cx) {
        if self.holding_attack {
            cx.actions.push(Action::Hold { key: "key.attack", down: false });
            self.holding_attack = false;
        }
    }
}

impl Module for LeftClicker {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.hold_to_click),
            ValueRef::Bool(&mut self.trigger_mode),
            ValueRef::Bool(&mut self.break_blocks),
            ValueRef::Range(&mut self.break_delay),
            ValueRef::Bool(&mut self.break_whitelist),
            ValueRef::List(&mut self.break_items),
            ValueRef::Range(&mut self.cps),
            ValueRef::Mode(&mut self.randomization),
            ValueRef::Bool(&mut self.jitter_on),
            ValueRef::Bool(&mut self.limit_items),
            ValueRef::List(&mut self.allowed_items),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            "Break blocks-Break blocks delay" | "Break blocks-Break blocks whitelist" => self.break_blocks.get(),
            "Break blocks-Break blocks whitelist-autoclicker-blockbreak-items" => {
                self.break_blocks.get() && self.break_whitelist.get()
            }
            "Limit items-autoclicker-allowed-items" => self.limit_items.get(),
            _ => true,
        }
    }

    fn detailed_suffix(&self) -> Option<String> {
        Some(format!("{}-{}cps", self.cps.low as i64, self.cps.high as i64))
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.cycle.reset();
        self.breaking = false;
        self.release_mining(cx);
        cx.claims.left_clicker_on = false;
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.left_clicker_on = true;
        self.jitter.tick();
        let me = Me::read(host);
        let was_breaking = self.breaking;
        self.blocked = match &me {
            _ if !host.window_focused() || cx.claims.mouse_buttons.is_locked_for(INFO.name) => {
                self.breaking = false;
                true
            }
            None => {
                self.breaking = false;
                true
            }
            Some(me) => {
                self.breaking = !self.should_allow_click(host, me, cx);
                self.breaking
            }
        };
        if self.breaking && host.playing() && self.activation_held(host, cx) && !self.holding_attack {
            cx.actions.push(Action::Hold { key: "key.attack", down: true });
            self.holding_attack = true;
            if self.jitter_on.get() {
                self.jitter.generate(cx.rng);
            }
        } else if was_breaking && !self.breaking {
            self.release_mining(cx);
        }
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let sensitivity = host.input_options().sensitivity;

        // Jitter: whole mouse units only, like a real mouse.
        let (yu, pu) = self.jitter.take_units();
        if (yu != 0.0 || pu != 0.0) && host.playing() {
            let unit = unit_deg(sensitivity);
            let (yaw, pitch) = me.rotation;
            cx.actions.push(Action::Rotate { yaw: yaw + yu * unit, pitch: (pitch + pu * unit).clamp(-90.0, 90.0) });
        }

        let held = self.activation_held(host, cx);
        let can_click = !self.blocked
            && host.playing()
            && (!self.limit_items.get() || items::held_matches(&self.allowed_items, host, &me, false))
            && !self.should_defer(host, &me, cx);
        let (mode, cps, now) = (self.randomization.index, (self.cps.low, self.cps.high), cx.now);
        let engine = &mut self.engine;
        let rng = &mut *cx.rng;
        let poll = self.cycle.poll(now, held, can_click, 0, || {
            let delay = engine.next_delay(mode, cps, now, rng);
            split(delay, cps.0, rng)
        });
        for _ in 0..poll.presses {
            cx.actions.push(Action::Click("key.attack"));
            if cx.claims.block_hit {
                cx.actions.push(Action::Click("key.use"));
            }
            if self.jitter_on.get() {
                self.jitter.generate(cx.rng);
            }
        }
    }
}

impl LeftClicker {
    /// `isActivationHeld`: the physical left button with Hold to click, else always (in game).
    fn activation_held(&self, host: &dyn ClientHost, cx: &Cx) -> bool {
        host.window_focused() && (!self.hold_to_click.get() || cx.mouse[0])
    }
}

//! MLG (`module/utility/MLG.java`). On a fall that would kill (or do at least "Health"
//! damage), holds a water bucket or a cobweb, looks at the block the player will land on and
//! places it there just before landing. "Pick up water" scoops the water back up afterwards.
//!
//! The landing block comes from stepping the player's fall forward tick by tick (gravity and air
//! drag, no input), where the Java ran its full movement simulation. The fall damage counts the
//! blocks already fallen as well as those left; protection enchantments are not taken off.
//! Items in the main inventory are swapped onto the hotbar with a click, without opening the
//! inventory screen.

use mod_api::{ClientHost, CrosshairTarget, Host, LevelRef, MenuClick, SwapWith};

use crate::core::actions::Action;
use crate::core::inventory::{self, Inv, HOTBAR, MAIN};
use crate::core::local;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{self, Accel, Driver, Fixed};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, NumberValue, RangeValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "MLG",
    category: Category::World,
    description: "Automatically places water under you when you fall",
    default_key: None,
    visible_by_default: true,
    // (int) 7584752828418109695L
    color: 0xFF00_30FF,
};

const ID_PICK_UP: &str = "Use buckets-Pick up water";
const ID_CLICK_DELAY: &str = "Check inventory-Click Delay";
const ID_HEALTH: &str = "On at least X damage-Health";
const WATER_BUCKET: &str = "minecraft:water_bucket";
const BUCKET: &str = "minecraft:bucket";
const COBWEB: &str = "minecraft:cobweb";
/// Block interaction range.
const REACH: f64 = 4.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Idle,
    Equip,
    Aim,
    Conserve,
}

pub struct Mlg {
    use_buckets: BoolValue,
    pick_up_water: BoolValue,
    use_cobwebs: BoolValue,
    check_inventory: BoolValue,
    click_delay: RangeValue,
    silent_aim: BoolValue,
    aim_speed: NumberValue,
    on_lethal: BoolValue,
    on_x_damage: BoolValue,
    health: NumberValue,
    state: State,
    target: Option<[i32; 3]>,
    item: Option<&'static str>,
    ctrl: Option<Fixed>,
    driver: Driver,
    click_at: u64,
    placed_at: u64,
    placed: Option<[i32; 3]>,
    /// The held count when the use was clicked.
    clicked: Option<u32>,
    placements: u32,
}

impl Default for Mlg {
    fn default() -> Self {
        Self {
            use_buckets: BoolValue::new("Use buckets", "Use buckets", true),
            pick_up_water: BoolValue::new(ID_PICK_UP, "Pick up water", false),
            use_cobwebs: BoolValue::new("Use cobwebs", "Use cobwebs", true),
            check_inventory: BoolValue::new("Check inventory", "Check inventory", true),
            click_delay: RangeValue::new(ID_CLICK_DELAY, "Click Delay", (75.0, 125.0), 50.0, 200.0, 5.0),
            silent_aim: BoolValue::new("Silent aim", "Silent aim", false),
            aim_speed: NumberValue::new("Aim speed", "Aim speed", 5.0, 5.0, 15.0, 0.5),
            on_lethal: BoolValue::new("On lethal fall", "On lethal fall", true),
            on_x_damage: BoolValue::new("On at least X damage", "On at least X damage", false),
            health: NumberValue::new(ID_HEALTH, "Health", 5.0, 1.0, 20.0, 1.0),
            state: State::Idle,
            target: None,
            item: None,
            ctrl: None,
            driver: Driver::default(),
            click_at: 0,
            placed_at: 0,
            placed: None,
            clicked: None,
            placements: 0,
        }
    }
}

/// `calculateFallDamage` before armour: a block of damage per block past three (four, five...
/// with Jump Boost).
pub fn fall_damage(distance: f64, jump_boost: i32) -> f64 {
    (distance - 3.0 - f64::from(jump_boost)).ceil().max(0.0)
}

/// Steps a falling box forward up to `ticks` ticks (gravity 0.08, drag 0.98 down and 0.91
/// across) and returns the box's position the tick before it would hit something.
pub fn predict_landing(mut bbox: [f64; 6], mut vel: [f64; 3], ticks: u32, hits: impl Fn([f64; 6]) -> bool) -> Option<[f64; 6]> {
    for _ in 0..ticks {
        let next = [bbox[0] + vel[0], bbox[1] + vel[1], bbox[2] + vel[2], bbox[3] + vel[0], bbox[4] + vel[1], bbox[5] + vel[2]];
        if hits(next) {
            return Some(bbox);
        }
        bbox = next;
        vel = [vel[0] * 0.91, (vel[1] - 0.08) * 0.98, vel[2] * 0.91];
    }
    None
}

fn solid(level: LevelRef, h: &dyn Host, p: [i32; 3]) -> bool {
    let b = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
    level.has_collisions(h, [b[0] + 0.01, b[1] + 0.01, b[2] + 0.01, b[0] + 0.99, b[1] + 0.99, b[2] + 0.99]).unwrap_or(false)
}

fn water(level: LevelRef, h: &dyn Host, p: [i32; 3]) -> bool {
    level.fluid_height(h, p).is_some_and(|f| f > 0.0) && level.block(h, p).is_some_and(|b| b.id(h) == "minecraft:water")
}

impl Mlg {
    fn reset(&mut self, cx: &mut Cx) {
        cx.claims.rotation.release(INFO.name);
        (self.state, self.target, self.item, self.ctrl, self.placed, self.clicked) = (State::Idle, None, None, None, None, None);
    }

    fn wanted(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.use_buckets.get() {
            v.push(WATER_BUCKET);
        }
        if self.use_cobwebs.get() {
            v.push(COBWEB);
        }
        v
    }

    /// The block the player will land on: the first solid block under the predicted landing box.
    fn landing(host: &dyn ClientHost, me: &Me) -> Option<[i32; 3]> {
        let h: &dyn Host = host;
        let [lo, hi] = me.entity.bounding_box(h)?;
        let bbox = [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]];
        let at = predict_landing(bbox, me.velocity, 50, |b| me.level.has_collisions(h, b).unwrap_or(true))?;
        let (x, z) = (((at[0] + at[3]) / 2.0).floor() as i32, ((at[2] + at[5]) / 2.0).floor() as i32);
        let top = at[1].floor() as i32;
        (top - 3..=top).rev().map(|y| [x, y, z]).find(|&p| solid(me.level, h, p))
    }

    fn should_activate(&self, host: &dyn ClientHost, me: &Me, cx: &Cx) -> Option<[i32; 3]> {
        let h: &dyn Host = host;
        let (dy, fallen) = local::my_fall();
        if host.observed_screen_id().is_some() || fallen < 2.0 || dy >= 0.0 || me.on_ground {
            return None;
        }
        let player = host.local_player()?;
        let flying = player.abilities(h).is_some_and(|a| a.flying || a.instabuild);
        if flying || player.is_creative(h).unwrap_or(false) || player.is_spectator(h).unwrap_or(false) {
            return None;
        }
        if me.entity.is_in_water(h).unwrap_or(false) || me.living.is_climbing(h).unwrap_or(false) || cx.claims.rotation.owner() == Some("Freecam") {
            return None;
        }
        let land = Self::landing(host, me)?;
        if (0..=3).any(|d| water(me.level, h, [land[0], land[1] + d, land[2]])) {
            return None;
        }
        let left = me.pos[1] - f64::from(land[1] + 1);
        if left <= 0.0 {
            return None;
        }
        let jump = me.living.effects(h).unwrap_or_default().iter().find(|e| e.id.id(h).ends_with(":jump_boost")).map_or(0, |e| e.amplifier + 1);
        let damage = fall_damage(fallen + left, jump);
        let health = f64::from(me.living.health(h).unwrap_or(20.0));
        let x_damage = self.on_x_damage.get() && damage >= self.health.get();
        (x_damage || (self.on_lethal.get() && health - damage <= 0.0)).then_some(land)
    }

    /// Holds a usable item; true once it is in hand.
    fn equip(&mut self, inv: &Inv, cx: &mut Cx) -> Option<bool> {
        for want in self.wanted() {
            if let Some(i) = (0..9).find(|&i| inv.get(HOTBAR + i).is_some_and(|s| s.id == want)) {
                self.item = Some(want);
                if inv.selected != i {
                    cx.actions.push(Action::SelectSlot(i as u8));
                    return Some(false);
                }
                return Some(true);
            }
        }
        if !self.check_inventory.get() {
            return None;
        }
        for want in self.wanted() {
            if let Some(slot) = (MAIN..HOTBAR).find(|&i| inv.get(i).is_some_and(|s| s.id == want)) {
                if cx.now.saturating_sub(self.click_at) >= inventory::delay_ms(&self.click_delay, cx.rng) {
                    cx.actions.push(Action::MenuClick(vec![MenuClick::Swap { slot, with: SwapWith::Hotbar(inv.selected as u8) }]));
                    self.click_at = cx.now;
                }
                return Some(false);
            }
        }
        None
    }

    fn aim_at(&mut self, me: &Me, block: [i32; 3]) {
        let top = [f64::from(block[0]) + 0.5, f64::from(block[1]) + 1.0, f64::from(block[2]) + 0.5];
        let (yaw, pitch) = rotation::aim(me.eye, top);
        let yaw = rotation::continue_yaw(me.rotation.0, yaw);
        match self.ctrl.as_mut() {
            Some(c) => c.target = (yaw, pitch),
            None => {
                let mut c = Fixed::new(yaw, pitch);
                c.speed = self.aim_speed.get() as f32;
                c.tolerance = 2.0;
                c.accel = Accel::Linear;
                self.ctrl = Some(c);
                self.driver.reset();
            }
        }
    }

    /// Looking at the top of `block` (within a few degrees) with it in reach now or after this
    /// tick's fall. The game's own pick only sees the block inside reach, and a fast fall can
    /// pass through reach between two ticks, so the click goes out a tick early.
    fn place_window(&self, me: &Me, block: [i32; 3]) -> bool {
        let top = [f64::from(block[0]) + 0.5, f64::from(block[1]) + 1.0, f64::from(block[2]) + 0.5];
        let (yaw, pitch) = rotation::aim(me.eye, top);
        let aimed = rotation::wrap(yaw - me.rotation.0).abs() < 6.0 || pitch > 85.0;
        let aimed = aimed && (pitch - me.rotation.1).abs() < 6.0;
        let d = |eye: [f64; 3]| ((top[0] - eye[0]).powi(2) + (top[1] - eye[1]).powi(2) + (top[2] - eye[2]).powi(2)).sqrt();
        let next = [me.eye[0] + me.velocity[0], me.eye[1] + me.velocity[1], me.eye[2] + me.velocity[2]];
        aimed && (d(me.eye) <= REACH || d(next) <= REACH)
    }

    /// The crosshair is on the top of `block` and it is in reach.
    fn on_top(host: &dyn ClientHost, me: &Me, block: [i32; 3]) -> bool {
        let top = [f64::from(block[0]) + 0.5, f64::from(block[1]) + 1.0, f64::from(block[2]) + 0.5];
        let d = [top[0] - me.eye[0], top[1] - me.eye[1], top[2] - me.eye[2]];
        let in_reach = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() <= REACH;
        in_reach
            && matches!(host.crosshair_target(), Some(CrosshairTarget::Block { pos, hit, .. })
                if [pos.x, pos.y, pos.z] == block && hit.face == [0, 1, 0])
    }
}

impl Module for Mlg {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.use_buckets),
            ValueRef::Bool(&mut self.pick_up_water),
            ValueRef::Bool(&mut self.use_cobwebs),
            ValueRef::Bool(&mut self.check_inventory),
            ValueRef::Range(&mut self.click_delay),
            ValueRef::Bool(&mut self.silent_aim),
            ValueRef::Number(&mut self.aim_speed),
            ValueRef::Bool(&mut self.on_lethal),
            ValueRef::Bool(&mut self.on_x_damage),
            ValueRef::Number(&mut self.health),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            ID_PICK_UP => self.use_buckets.get(),
            ID_CLICK_DELAY => self.check_inventory.get(),
            ID_HEALTH => self.on_x_damage.get(),
            _ => true,
        }
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(INFO.name, 10);
        self.reset(cx);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.reset(cx);
    }

    fn debug(&self) -> String {
        format!("state {:?} target {:?} item {:?} placed {} fall {:?}", self.state, self.target, self.item, self.placements, local::my_fall())
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let (Some(me), Some(inv)) = (Me::read(host), Inv::read(host)) else { return };
        if self.state == State::Idle {
            let Some(land) = self.should_activate(host, &me, cx) else { return };
            (self.state, self.target) = (State::Equip, Some(land));
        }
        if self.state == State::Aim
            && let (Some(t), Some(before)) = (self.target, self.clicked)
        {
            let held = inv.get(HOTBAR + inv.selected).filter(|s| Some(s.id.as_str()) == self.item).map_or(0, |s| s.count);
            if held < before {
                // The click placed it.
                self.placements += 1;
                if self.item == Some(WATER_BUCKET) && self.pick_up_water.get() {
                    (self.state, self.placed, self.placed_at, self.clicked) = (State::Conserve, Some(t), cx.now, None);
                } else {
                    self.reset(cx);
                }
                return;
            }
        }
        if me.on_ground && matches!(self.state, State::Equip | State::Aim) {
            self.reset(cx);
            return;
        }
        if matches!(self.state, State::Equip | State::Aim) {
            if let Some(t) = Self::landing(host, &me) {
                self.target = Some(t);
            }
            match self.equip(&inv, cx) {
                None => {
                    self.reset(cx);
                    return;
                }
                Some(false) => return,
                Some(true) => self.state = State::Aim,
            }
        }
        match self.state {
            State::Aim => {
                let Some(t) = self.target else { return self.reset(cx) };
                if !cx.claims.rotation.acquire(INFO.name) {
                    return;
                }
                self.aim_at(&me, t);
                if self.place_window(&me, t) {
                    // Clicked again each tick until the item is used up.
                    cx.actions.push(Action::Click("key.use"));
                    self.clicked = inv.get(HOTBAR + inv.selected).map(|s| s.count);
                }
            }
            State::Conserve => {
                let Some(t) = self.placed else { return self.reset(cx) };
                let elapsed = cx.now.saturating_sub(self.placed_at);
                if elapsed < 100 {
                    return;
                }
                if elapsed > 2000 || !inv.get(HOTBAR + inv.selected).is_some_and(|s| s.id == BUCKET) {
                    self.reset(cx);
                    return;
                }
                self.aim_at(&me, t);
                if water(me.level, host, [t[0], t[1] + 1, t[2]]) && Self::on_top(host, &me, t) {
                    cx.actions.push(Action::Click("key.use"));
                    self.reset(cx);
                }
            }
            _ => {}
        }
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if !matches!(self.state, State::Aim | State::Conserve) || !cx.claims.rotation.is_owned_by(INFO.name) {
            return;
        }
        let (Some(me), Some(ctrl)) = (Me::read(host), self.ctrl.as_mut()) else { return };
        let sens = host.input_options().sensitivity;
        if let Some((yaw, pitch)) = self.driver.run(ctrl, me.rotation, sens, cx.now) {
            cx.actions.push(Action::Rotate { yaw, pitch });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage() {
        assert_eq!(fall_damage(3.0, 0), 0.0);
        assert_eq!(fall_damage(23.5, 0), 21.0);
        assert_eq!(fall_damage(5.0, 1), 1.0);
    }

    #[test]
    fn lands() {
        // Ground at y = 60: a box from y = 70 falling stops just above it.
        let at = predict_landing([0.2, 70.0, 0.2, 0.8, 71.8, 0.8], [0.0, -0.5, 0.0], 50, |b| b[1] < 60.0).unwrap();
        assert!(at[1] >= 60.0 && at[1] < 62.5, "{at:?}");
        assert!(predict_landing([0.0, 70.0, 0.0, 1.0, 71.0, 1.0], [0.0, 0.0, 0.0], 3, |b| b[1] < 0.0).is_none());
    }
}

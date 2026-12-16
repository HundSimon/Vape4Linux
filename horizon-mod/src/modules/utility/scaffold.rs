//! Scaffold (`module/blatant/Scaffold.java` and `scaffold/`). Three modes:
//!
//! - Legit: crouches at the edge of a block while walking backwards (ninja/eagle bridging); the
//!   player places the blocks.
//! - GodBridge: after "Activation blocks" placed by hand while walking back off an edge, takes
//!   over: holds the back key (and a side key on straight bridges), turns to the god-bridge
//!   angle and clicks use whenever the crosshair is on a side face. Tapping left or right turns
//!   the bridge by 45°.
//! - TellyBridge: after the activation blocks, sprints and jumps along the bridge and places
//!   the blocks behind the player while airborne, with "Y increase" one-block steps up.
//!
//! The Java's movement tasks (`TargetPositionMovementTask`) are `core::movement::MoveTask`, and
//! the keys it pressed are a `movement::Keys` override applied in `movement_input`. Until a
//! mode activates, GodBridge and TellyBridge crouch at edges as Legit does
//! (`ScaffoldEdgeSneakHelper`).
//!
//! Horizon gaps: the rotations turn the real view (no outgoing-rotation override). The Java
//! stopped when the mouse moved 10 units in three ticks; this watches for view turns the
//! module did not make, counted in mouse units. The block-count readout is drawn under the
//! crosshair (the Java put it in its active-module frame).

use mod_api::{ClientHost, CrosshairTarget, DrawContext, Hand, Host, ItemStack, LevelRef, MovementInputEvent};

use crate::core::actions::Action;
use crate::core::items;
use crate::core::movement::{self, Body, Keys, MoveTask};
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::rotation::{self, Accel, Driver, Fixed};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ListValue, ModeValue, NumberValue, RangeValue, ValueRef};
use crate::ui::frame;

static INFO: ModuleInfo = ModuleInfo {
    name: "Scaffold",
    category: Category::Utility,
    description: "Helps you make bridges/scaffold walk.",
    default_key: None,
    visible_by_default: true,
    // (int) 5194648552353087966L
    color: 0x0000_C1DE,
};
const ME: &str = INFO.name;

const PITCH: &str = "Pitch check-Pitch";
const BLACKLIST: &str = "Blacklist-scaffold-blacklist";
const WHITELIST: &str = "Whitelist-scaffold-allowedblocks";
const LEGIT_DELAY: &str = "Mode-Legit-Sneak delay";
const LEGIT_REQUIRE: &str = "Mode-Legit-Require sneak";
const GOD_ACTIVATION: &str = "Mode-GodBridge-Activation blocks";
const TELLY_RIGHT: &str = "Mode-TellyBridge-Require right click";
const TELLY_ACTIVATION: &str = "Mode-TellyBridge-Activation Blocks";
const TELLY_Y: &str = "Mode-TellyBridge-Y increase";

const BLACKLIST_DEFAULT: &[&str] = &[
    "Dispenser", "Note Block", "Cobweb", "TNT", "Monster Spawner", "Enchantment Table", "Oak Fence", "Jukebox",
    "Melon", "Command Block", "Anvil", "Glass Pane", "White Stained Glass Pane", "Iron Bars", "Ice", "Packed Ice",
    "Anvil", "Block of Redstone", "Gold Ore", "Iron Ore", "Coal Ore", "Lapis Lazuli Ore", "Redstone Ore",
    "Acacia Wood Stairs", "Wooden Pressure Plate", "Stone Pressure Plate", "Beacon", "Oak Sapling", "Powered Rail",
    "Detector Rail", "Shrub", "Dead Bush", "Dandelion", "Poppy", "Mushroom", "Ladder", "Rail", "Wooden Trapdoor",
    "Lily Pad", "Tripwire Hook", "Carpet", "Snow", "Trapped Chest", "Daylight Sensor", "Hopper", "Chest", "Torch",
    "Lever", "Redstone Torch", "Button", "Cactus",
];

/// `directionCycle`: the eight bridge directions in turning order.
const CYCLE: [i32; 8] = [5, 4, 6, 1, 7, 2, 8, 3];

// ---- Pure geometry (Scaffold.java) ----

/// `getCardinalDirection`: the axis behind the player. 5 is -Z, 6 +X, 7 +Z, 8 -X.
pub fn cardinal(yaw: f32) -> i32 {
    let y = f64::from(yaw.rem_euclid(360.0) + 180.0) % 360.0;
    if y > 315.0 || y <= 45.0 {
        7
    } else if y <= 135.0 {
        8
    } else if y <= 225.0 {
        5
    } else {
        6
    }
}

/// `offsetPosition`: `d` blocks along `dir` (1..4 are the diagonals).
pub fn offset(p: [f64; 3], d: f64, dir: i32) -> [f64; 3] {
    let [mut x, y, mut z] = p;
    match dir {
        1 => (x, z) = (x + d, z + d),
        2 => (x, z) = (x - d, z + d),
        3 => (x, z) = (x - d, z - d),
        4 => (x, z) = (x + d, z - d),
        6 => x += d,
        8 => x -= d,
        7 => z += d,
        5 => z -= d,
        _ => {}
    }
    [x, y, z]
}

/// `rotateDirection`: `by` steps round `CYCLE`.
pub fn turn(dir: i32, by: i32) -> i32 {
    let i = CYCLE.iter().position(|&d| d == dir).map_or(-1, |i| i as i32) + by;
    CYCLE[i.rem_euclid(8) as usize]
}

/// `getPlacementY`: the block under the feet (the feet's own block on a half slab).
pub fn placement_y(y: f64) -> f64 {
    if (y - y.trunc()).abs() == 0.5 { y.floor() } else { (y - 1.0).floor() }
}

/// `angularDistance` as written (it reads `|360 - a + b|`, not a proper wrap).
pub fn angular(a: f64, b: f64) -> f64 {
    (a - b).abs().min((360.0 - a + b).abs())
}

fn perpendicular(dir: i32) -> usize {
    if dir % 2 == 0 { 2 } else { 0 }
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// `hasPlacementDrifted`: the player walked off the line of manual placements.
pub fn drifted(place: [f64; 3], player: [f64; 3], dir: i32, activation: f64, placed: u32) -> bool {
    let a = perpendicular(dir);
    if dir > 4 && place[a] != player[a] {
        return true;
    }
    if dir < 5 && (place[0] - player[0]).abs() >= 4.0 || (place[2] - player[2]).abs() >= 4.0 {
        return true;
    }
    if place[1] != player[1] {
        return true;
    }
    dist3(offset(place, -f64::from(placed), dir), player) > activation + 2.0
}

/// `computePlacementPoint` (GodBridge): where to stand on the block `[x, z]`.
pub fn god_point(p: [f64; 2], dir: i32, reversed: bool) -> [f64; 2] {
    let (bx, bz) = (p[0].floor(), p[1].floor());
    let (ox, oz) = match (dir, reversed) {
        (1, true) => (0.65, 0.35),
        (1, false) => (0.35, 0.65),
        (2, true) => (0.65, 0.65),
        (2, false) => (0.35, 0.35),
        (3, true) => (0.35, 0.65),
        (3, false) => (0.65, 0.35),
        (4, true) => (0.35, 0.35),
        (4, false) => (0.65, 0.65),
        (6, true) => (0.8, 0.8),
        (6, false) => (0.8, 0.2),
        (8, true) => (0.2, 0.2),
        (8, false) => (0.2, 0.8),
        (7, true) => (0.2, 0.8),
        (7, false) => (0.8, 0.8),
        (5, true) => (0.8, 0.2),
        (5, false) => (0.2, 0.2),
        _ => return p,
    };
    [bx + ox, bz + oz]
}

/// `computeDiagonalRotation`: the god-bridge yaw for a straight bridge, nudged by how far the
/// player is off the line; pitch 78 for the first 300 ms, 80 after.
pub fn god_rotation(dir: i32, target: [f64; 2], pos: [f64; 2], yaw: f32, reversed: bool, long: bool) -> (f32, f32) {
    let (tx, tz) = (target[0], target[1]);
    let (px, pz) = (pos[0], pos[1]);
    let (rev, fwd) = match dir {
        6 => (135.0 + 20.0 * (tz - pz), 45.0 + 20.0 * (tz - pz)),
        8 => (-45.0 - 20.0 * (tz - pz), -135.0 - 20.0 * (tz - pz)),
        7 => (-135.0 - 20.0 * (tx - px), 135.0 + 20.0 * (px - tx)),
        5 => (45.0 + 20.0 * (tx - px), -45.0 - 20.0 * (px - tx)),
        _ => (f64::from(yaw), f64::from(yaw)),
    };
    ((if reversed { rev } else { fwd }) as f32, if long { 80.0 } else { 78.0 })
}

/// `computePlacementRotation` (diagonal bridges): a fixed yaw per diagonal, shifted by the
/// side of the path the player is on.
pub fn diagonal_rotation(dir: i32, side: f32, long: bool) -> (f32, f32) {
    let off = 0.1 * side;
    let yaw = match dir {
        1 => 135.0 - off,
        2 => -135.0 - off,
        3 => -45.0 - off,
        _ => 45.0 - off,
    };
    (yaw, if long { 83.0 } else { 81.0 })
}

/// `computeSideOfPath` as written (it adds the block count to the distance it steps along).
pub fn side_of_path(point: [f64; 2], player: [f64; 2], dir: i32, blocks: u32) -> f32 {
    let rel = (((point[0] - player[0]).powi(2) + (point[1] - player[1]).powi(2)).sqrt() + f64::from(blocks)).trunc();
    let adj = offset([point[0], 0.0, point[1]], rel, dir);
    ((adj[0] - point[0]) * (player[1] - point[1]) - (adj[2] - point[1]) * (player[0] - point[0])) as f32
}

/// `getDirectionYawBounds`.
fn yaw_bounds(dir: i32) -> Option<(f64, f64)> {
    Some(match dir {
        6 => (135.0, 45.0),
        8 => (315.0, 225.0),
        7 => (225.0, 135.0),
        5 => (45.0, 315.0),
        _ => return None,
    })
}

/// `isPastCorner`.
pub fn past_corner(pos: [f64; 2], dir: i32) -> bool {
    let (x, z) = (pos[0], pos[1]);
    let (bx, bz) = (x.floor(), z.floor());
    match dir {
        1 => x - bx + (z - bz) > 1.0,
        2 => bx - x + (z - bz) > 1.0,
        3 => bx - x + (bz - z) > 1.0,
        4 => x - bx + (bz - z) > 1.0,
        6 => x - bx > 0.5,
        8 => bx - x > 0.5,
        7 => z - bz > 0.5,
        5 => bz - z > 0.5,
        _ => false,
    }
}

/// `computeTargetPosition` (TellyBridge): where to stand on block `[x, z]`.
pub fn telly_point(p: [f64; 2], dir: i32) -> [f64; 2] {
    let (bx, bz) = (p[0].floor(), p[1].floor());
    match dir {
        6 => [bx + 0.3, bz + 0.6],
        8 => [bx + 0.7, bz + 0.4],
        7 => [bx + 0.4, bz + 0.3],
        5 => [bx + 0.6, bz + 0.7],
        _ => p,
    }
}

/// `computePlacementAimPoint`: a point on the far face of block `p`, toward `dir`.
pub fn aim_point(p: [f64; 3], lateral: f64, vertical: f64, dir: i32) -> [f64; 3] {
    let [x, y, z] = p;
    let y = y + 0.5 + vertical;
    match dir {
        6 => [x + 1.0, y, z + 0.5 - lateral],
        8 => [x, y, z + 0.5 + lateral],
        7 => [x + 0.5 + lateral, y, z + 1.0],
        5 => [x + 0.5 - lateral, y, z],
        _ => [x, y, z],
    }
}

/// `computeElevatedPlacementPoint`: a point on top of block `p`, `random` (0.45..0.65) in.
pub fn elevated_point(p: [f64; 3], lateral: f64, dir: i32, random: f64) -> [f64; 3] {
    let [x, y, z] = p;
    let (x, z) = match dir {
        6 => (x + random, z + 0.5 - lateral),
        8 => (x + 1.0 - random, z + 0.5 + lateral),
        7 => (x + 0.5 + lateral, z + random),
        5 => (x + 0.5 - lateral, z + 1.0 - random),
        _ => (x, z),
    };
    [x, y + 1.0, z]
}

/// `computeBridgeRotation` (TellyBridge, on the ground) before its random jitter.
pub fn telly_rotation(dir: i32, yaw: f32) -> (f32, f32) {
    let yaw = match dir {
        6 => 230.0,
        8 => 50.0,
        7 => 320.0,
        5 => 140.0,
        _ => yaw,
    };
    (yaw, 90.0)
}

/// `RotationUtil.p`: the player's previous block is already past `place` toward `dir`.
pub fn passed(prev_block: [i32; 3], place: [f64; 3], dir: i32) -> bool {
    let (px, pz) = (place[0].floor() as i32, place[2].floor() as i32);
    match dir {
        5 => prev_block[2] < pz,
        6 => prev_block[0] < px,
        7 => prev_block[2] > pz,
        8 => prev_block[0] > px,
        _ => false,
    }
}

/// `getDirectionRotationSpeed` / `computeRotationSpeed`: faster for a bigger turn, 2..12.
pub fn turn_speed(yaw: f32, target: f64, divisor: f64) -> f32 {
    (2.0 + angular(f64::from(yaw.rem_euclid(360.0)), target) / divisor).min(12.0) as f32
}

fn dir_yaw(dir: i32, yaw: f32) -> f64 {
    match dir {
        6 => 90.0,
        8 => 270.0,
        7 => 0.0,
        5 => 180.0,
        _ => f64::from(yaw.rem_euclid(360.0)),
    }
}

/// The block-count colour: red, yellow from 16, green from 32.
pub fn count_color(n: u32) -> u32 {
    if n >= 32 {
        0xFF02_BE3A
    } else if n >= 16 {
        0xFFFF_F912
    } else {
        0xFFFF_1414
    }
}

// ---- The world, read once a tick ----

struct World<'a> {
    h: &'a dyn Host,
    level: LevelRef,
}

impl World<'_> {
    fn air(&self, p: [f64; 3]) -> bool {
        let at = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
        self.level.block(self.h, at).is_none_or(|b| b.id(self.h).ends_with("air"))
    }

    /// The box `shrink` in from the player's, moved by the velocity and a block down, touches
    /// nothing: there is no ground ahead (`isFrontClear`, the Legit edge test).
    fn edge(&self, bbox: [[f64; 3]; 2], vel: [f64; 3], shrink: f64) -> bool {
        let [lo, hi] = bbox;
        let b = [
            lo[0] + shrink + vel[0],
            lo[1] - 1.0,
            lo[2] + shrink + vel[2],
            hi[0] - shrink + vel[0],
            hi[1] - 1.0,
            hi[2] - shrink + vel[2],
        ];
        self.level.has_collisions(self.h, b) == Some(false)
    }
}

/// What a tick reads of the player.
struct P {
    me: Me,
    bbox: [[f64; 3]; 2],
    sneaking: bool,
    sprinting: bool,
    flying: bool,
    creative: bool,
    held: Option<ItemStack>,
    selected: usize,
    hotbar: [Option<ItemStack>; 9],
}

impl P {
    fn read(host: &dyn ClientHost) -> Option<P> {
        let me = Me::read(host)?;
        let h: &dyn Host = host;
        let player = host.local_player()?;
        let bbox = me.entity.bounding_box(h)?;
        let menu = player.container_menu(h);
        let mut hotbar: [Option<ItemStack>; 9] = Default::default();
        if let Some(menu) = menu {
            for (i, slot) in hotbar.iter_mut().enumerate() {
                *slot = menu.slot(h, 36 + i).flatten();
            }
        }
        Some(P {
            bbox,
            sneaking: me.entity.is_crouching(h).unwrap_or(false),
            sprinting: me.entity.is_sprinting(h).unwrap_or(false),
            flying: player.abilities(h).is_some_and(|a| a.flying),
            creative: player.is_creative(h).unwrap_or(false),
            held: me.living.hand_item(h, Hand::Main),
            selected: player.selected_slot(h).unwrap_or(0),
            hotbar,
            me,
        })
    }

    fn xz(&self) -> [f64; 2] {
        [self.me.pos[0], self.me.pos[2]]
    }

    fn block(&self) -> [f64; 3] {
        [self.me.pos[0].floor(), placement_y(self.me.pos[1]), self.me.pos[2].floor()]
    }

    fn yaw360(&self) -> f32 {
        self.me.rotation.0.rem_euclid(360.0)
    }

    fn body(&self) -> Body {
        Body {
            pos: self.xz(),
            vel: [self.me.velocity[0], self.me.velocity[2]],
            yaw: self.me.rotation.0,
            sneaking: self.sneaking,
            sprinting: self.sprinting,
            on_ground: self.me.on_ground,
        }
    }
}

fn item_id(h: &dyn Host, s: &ItemStack) -> String {
    s.item().id(h)
}

// ---- Shared settings ----

struct Blocks<'a> {
    host: &'a dyn ClientHost,
    /// The enabled entries of each list, when its toggle is on.
    blacklist: Option<Vec<String>>,
    whitelist: Option<Vec<String>>,
}

fn enabled(list: &ListValue) -> Vec<String> {
    list.items.iter().filter(|i| i.enabled).map(|i| i.text.clone()).collect()
}

impl Blocks<'_> {
    fn list_has(&self, list: &[String], stack: &ItemStack) -> bool {
        list.iter().any(|e| items::entry_matches(e, self.host, Some(stack), None))
    }

    /// `isValidBlockStack`: a block item, not blacklisted, whitelisted (an empty whitelist allows all).
    fn valid(&self, stack: Option<&ItemStack>) -> bool {
        let Some(s) = stack else { return false };
        if self.host.item_block(s.item()).is_none() {
            return false;
        }
        if self.blacklist.as_ref().is_some_and(|l| self.list_has(l, s)) {
            return false;
        }
        self.whitelist.as_ref().is_none_or(|l| l.is_empty() || self.list_has(l, s))
    }
}

/// The edge crouch (`LegitScaffoldMode` and `ScaffoldEdgeSneakHelper`).
#[derive(Default)]
struct EdgeSneak {
    delay_ms: u64,
    edge_at: u64,
    stand_at: u64,
    /// Crouched last tick: the game reports a player held exactly at an edge as off the ground.
    holding: bool,
}

impl EdgeSneak {
    fn enable(&mut self, now: u64, delay: u64) {
        self.edge_at = now;
        self.delay_ms = delay;
    }

    /// One tick: whether to force the sneak key, and to what. `require_sneak` is Legit's option.
    #[allow(clippy::too_many_arguments)]
    fn tick(&mut self, at_edge: bool, forward: f32, p: &P, sneak_down: bool, require_sneak: bool, now: u64, new_delay: u64) -> Option<bool> {
        let mut sneak = at_edge;
        let mut skip_reset = false;
        if !sneak && now.saturating_sub(self.edge_at) < self.delay_ms && self.delay_ms > 30 {
            sneak = true;
            skip_reset = true;
        }
        let held_at_edge = self.holding && p.me.velocity[1] > -0.2;
        if !p.me.on_ground && !held_at_edge {
            self.holding = false;
            return None;
        }
        self.holding = sneak;
        if sneak {
            if !p.sneaking {
                self.delay_ms = new_delay;
            }
            self.stand_at = now;
            if !skip_reset {
                self.edge_at = now;
            }
            return Some(true);
        }
        if require_sneak {
            return (now.saturating_sub(self.stand_at) < 1000 && forward < 0.0).then_some(false);
        }
        (!sneak_down).then_some(false)
    }
}

fn forward_input(host: &dyn ClientHost) -> f32 {
    f32::from(i8::from(movement::down(host, "key.forward")) - i8::from(movement::down(host, "key.back")))
}

/// Where the module stands this tick, for the modes to share.
struct Ctx<'a, 'b> {
    host: &'a dyn ClientHost,
    world: World<'a>,
    p: P,
    cx: &'a mut Cx<'b>,
    blocks: Blocks<'a>,
}

impl Ctx<'_, '_> {
    fn valid_held(&self) -> bool {
        self.blocks.valid(self.p.held.as_ref())
    }

    fn block_slot(&self) -> Option<usize> {
        self.p.hotbar.iter().position(|s| self.blocks.valid(s.as_ref()))
    }

    fn slot_of(&self, item: &str) -> Option<usize> {
        self.p.hotbar.iter().position(|s| s.as_ref().is_some_and(|s| item_id(self.world.h, s) == item))
    }

    fn count(&self, s: &ItemStack, exact: bool) -> u32 {
        if self.p.creative && !exact { 64 } else { s.count() }
    }

    /// `countHeldBlocks`: valid blocks in the off hand.
    fn offhand_blocks(&self, exact: bool) -> u32 {
        let off = self.p.me.living.hand_item(self.world.h, Hand::Off);
        off.filter(|s| self.blocks.valid(Some(s))).map_or(0, |s| self.count(&s, exact))
    }

    /// `countBlocks(1)`: valid blocks in the hotbar and off hand.
    fn hotbar_blocks(&self, exact: bool) -> u32 {
        let bar: u32 = self.p.hotbar.iter().flatten().filter(|s| self.blocks.valid(Some(s))).map(|s| self.count(s, exact)).sum();
        self.offhand_blocks(exact) + bar
    }

    /// `ensureBlockSelected` / `ensureBlockSlot`: keep holding the activation block.
    fn keep_block(&mut self, held: &Option<String>) -> bool {
        let Some(slot) = self.block_slot() else { return false };
        let h = self.world.h;
        if let Some(item) = held
            && self.p.held.as_ref().is_none_or(|s| item_id(h, s) != *item)
        {
            if let Some(s) = self.slot_of(item) {
                self.cx.actions.push(Action::SelectSlot(s as u8));
            } else if self.p.selected != slot {
                self.cx.actions.push(Action::SelectSlot(slot as u8));
            }
        }
        true
    }

    fn at_edge(&self, shrink: f64) -> bool {
        self.world.edge(self.p.bbox, self.p.me.velocity, shrink)
    }

    /// The crosshair is on a block, on a face `face_ok` accepts (`RayTraceResult.sideHit`
    /// numbering: 0 down, 1 up, 2.. the sides).
    fn crosshair(&self) -> Option<([f64; 3], i32)> {
        match self.host.crosshair_target() {
            Some(CrosshairTarget::Block { pos, hit, .. }) => {
                let side = match hit.face {
                    [0, -1, 0] => 0,
                    [0, 1, 0] => 1,
                    _ => 2,
                };
                Some(([f64::from(pos.x), f64::from(pos.y), f64::from(pos.z)], side))
            }
            _ => None,
        }
    }
}

/// The scaffold's rotation (`rotationController`): a fixed target, or a point it aims at.
struct Turn {
    ctrl: Fixed,
    point: Option<Point>,
}

struct Point {
    at: [f64; 3],
    dir: i32,
    place: [f64; 3],
    speed_set: bool,
}

/// The `Manual blocks placed before bridging` count both bridging modes share.
#[derive(Default)]
struct Manual {
    place: Option<[f64; 3]>,
    placed: u32,
    direction: i32,
}

impl Manual {
    /// `updatePlacement` / `evaluateManualActivation` up to the hand-over: Some(place) once
    /// `activation` blocks were placed in a line.
    fn step(&mut self, c: &Ctx, activation: f64) -> Option<[f64; 3]> {
        if !c.valid_held() {
            self.place = None;
            self.placed = 0;
            return None;
        }
        let dir = cardinal(c.p.me.rotation.0);
        if self.direction != 0 && dir != self.direction {
            self.place = None;
            self.placed = 0;
        }
        self.direction = dir;
        let here = c.p.block();
        match self.place {
            None if c.p.me.on_ground => {
                self.place = [here, offset(here, 1.0, dir), offset(here, 2.0, dir)].into_iter().find(|p| c.world.air(*p));
            }
            None => {}
            Some(place) => {
                if f64::from(self.placed) >= activation {
                    self.place = None;
                    self.placed = 0;
                    return Some(place);
                }
                if !c.world.air(place) {
                    self.placed += 1;
                    let next = offset(place, 1.0, dir);
                    let next_empty = c.world.air(next);
                    if next_empty && f64::from(self.placed) < activation {
                        self.place = Some(next);
                    } else if !next_empty {
                        self.place = None;
                        self.placed = 0;
                    }
                } else if drifted(place, here, dir, activation, self.placed) {
                    self.place = None;
                    self.placed = 0;
                }
            }
        }
        None
    }
}

/// View turns the module did not make (`updatePlacementHistory` / `sumPlacementHistory`).
#[derive(Default)]
struct MouseWatch {
    expected: Option<(f32, f32)>,
    history: [f32; 3],
}

impl MouseWatch {
    /// Mouse units the player turned since the last tick, kept for three ticks.
    fn tick(&mut self, cur: (f32, f32), sens: f32) -> f32 {
        let unit = rotation::unit_deg(sens).max(1e-3);
        let moved = self.expected.map_or(0.0, |e| (rotation::wrap(cur.0 - e.0).abs() + (cur.1 - e.1).abs()) / unit);
        self.history = [moved, self.history[0], self.history[1]];
        self.expected = Some(cur);
        self.history.iter().sum()
    }

    fn turned(&mut self, to: (f32, f32)) {
        self.expected = Some(to);
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

// ---- GodBridge (BlatantScaffoldMode) ----

#[derive(Default)]
struct God {
    pending: bool,
    manual: Manual,
    target: Option<[f64; 2]>,
    task: Option<MoveTask>,
    task_ticks: u32,
    task_limit: u32,
    task_blocks: bool,
    rotation: Option<(f32, f32)>,
    rotation_pending: bool,
    prev_left: bool,
    prev_right: bool,
    switching: bool,
    key_idle: bool,
    direction: i32,
    pending_dir: i32,
    reversed: bool,
    pending_reversed: bool,
    pending_pos: Option<[f64; 2]>,
    held: Option<String>,
    move_at: u64,
    switch_at: u64,
}

// ---- TellyBridge ----

#[derive(Default)]
struct Telly {
    pending: bool,
    manual: Manual,
    active: bool,
    path: Vec<[f64; 3]>,
    level: i32,
    vertical: Option<[f64; 3]>,
    task: Option<MoveTask>,
    held: Option<String>,
    airborne: bool,
    activated: bool,
    rises: u32,
    last_aim: Option<[f64; 3]>,
    direction: i32,
}

pub struct Scaffold {
    mode: ModeValue,
    block_count: BoolValue,
    pitch_check: BoolValue,
    pitch: NumberValue,
    blacklist_on: BoolValue,
    blacklist: ListValue,
    whitelist_on: BoolValue,
    whitelist: ListValue,
    legit_delay: RangeValue,
    legit_require: BoolValue,
    god_activation: NumberValue,
    telly_right: BoolValue,
    telly_activation: NumberValue,
    telly_y: NumberValue,

    keys: Keys,
    legit: EdgeSneak,
    helper: EdgeSneak,
    god: God,
    telly: Telly,
    turn: Option<Turn>,
    driver: Driver,
    mouse: MouseWatch,
    count: Option<u32>,
    mode_seen: usize,
    seen: String,
}

impl Default for Scaffold {
    fn default() -> Self {
        Self {
            mode: ModeValue::new("Mode", "Mode", &["Legit", "GodBridge", "TellyBridge"], 0),
            block_count: BoolValue::new("Block count", "Block count", false),
            pitch_check: BoolValue::new("Pitch check", "Pitch check", false),
            pitch: NumberValue::new(PITCH, "Pitch", 45.0, 0.0, 90.0, 1.0),
            blacklist_on: BoolValue::new("Blacklist", "Blacklist", true),
            blacklist: ListValue::new(BLACKLIST, "Block Blacklist", BLACKLIST_DEFAULT),
            whitelist_on: BoolValue::new("Whitelist", "Whitelist", false),
            whitelist: ListValue::new(WHITELIST, "Block Whitelist", &["blocks"]),
            legit_delay: RangeValue::new(LEGIT_DELAY, "Sneak delay", (100.0, 200.0), 0.0, 500.0, 1.0),
            legit_require: BoolValue::new(LEGIT_REQUIRE, "Require sneak", false),
            god_activation: NumberValue::new(GOD_ACTIVATION, "Activation blocks", 2.0, 1.0, 4.0, 1.0),
            telly_right: BoolValue::new(TELLY_RIGHT, "Require right click", true),
            telly_activation: NumberValue::new(TELLY_ACTIVATION, "Activation Blocks", 2.0, 1.0, 4.0, 1.0),
            telly_y: NumberValue::new(TELLY_Y, "Y increase", 1.0, 0.0, 3.0, 1.0),
            keys: Keys::default(),
            legit: EdgeSneak::default(),
            helper: EdgeSneak::default(),
            god: God { pending: true, key_idle: true, ..God::default() },
            telly: Telly { pending: true, ..Telly::default() },
            turn: None,
            driver: Driver::default(),
            mouse: MouseWatch::default(),
            count: None,
            mode_seen: 0,
            seen: String::new(),
        }
    }
}

fn random_ms(r: &RangeValue, cx: &mut Cx) -> u64 {
    (r.low + cx.rng.unit() * (r.high - r.low)).max(0.0) as u64
}

impl Scaffold {
    fn release_rotation(&mut self) {
        self.turn = None;
        self.driver.reset();
    }

    /// `releaseControls`: rotation, movement task and every forced key.
    fn release_controls(&mut self) {
        self.release_rotation();
        self.god.task = None;
        self.telly.task = None;
        self.keys.restore();
    }

    /// `applyFixedRotation`.
    fn fixed(&mut self, rot: (f32, f32), speed: f32) {
        let speed = speed.clamp(2.0, 12.0);
        match &mut self.turn {
            Some(t) if t.point.is_none() => {
                t.ctrl.speed = speed;
                t.ctrl.target = rot;
            }
            _ => {
                let mut ctrl = Fixed::new(rot.0, rot.1);
                ctrl.speed = speed;
                ctrl.clamp_step_to_remaining = true;
                ctrl.tolerance = 0.5;
                ctrl.accel = Accel::Linear;
                self.turn = Some(Turn { ctrl, point: None });
                self.driver.reset();
            }
        }
    }

    /// GodBridge's own `applyRotation`: no tolerance, both axes finishing together.
    fn fixed_exact(&mut self, rot: (f32, f32), speed: f32) {
        let speed = speed.clamp(2.0, 12.0);
        if let Some(t) = &mut self.turn {
            t.ctrl.speed = speed;
            t.ctrl.target = rot;
            return;
        }
        let mut ctrl = Fixed::new(rot.0, rot.1);
        ctrl.speed = speed;
        ctrl.clamp_step_to_remaining = true;
        ctrl.tolerance = 0.0;
        ctrl.accel = Accel::Linear;
        ctrl.scale_axes_proportionally = true;
        self.turn = Some(Turn { ctrl, point: None });
        self.driver.reset();
    }

    /// `applyPointRotation` with `ScaffoldPointRotationController`.
    fn point(&mut self, at: [f64; 3], speed: f32, dir: i32, place: [f64; 3], cur: (f32, f32)) {
        let speed = speed.clamp(2.0, 12.0);
        if let Some(t) = &mut self.turn
            && let Some(p) = &mut t.point
        {
            t.ctrl.speed = speed;
            p.at = at;
            return;
        }
        let mut ctrl = Fixed::new(cur.0, cur.1);
        ctrl.speed = speed;
        ctrl.clamp_step_to_remaining = true;
        ctrl.tolerance = 0.0;
        ctrl.accel = Accel::Linear;
        self.turn = Some(Turn { ctrl, point: Some(Point { at, dir, place, speed_set: false }) });
        self.driver.reset();
    }

    fn mode_index(&self) -> usize {
        self.mode.index
    }

    fn should_run(&self, host: &dyn ClientHost, p: &P) -> bool {
        if host.observed_screen_id().is_some() || p.flying {
            return false;
        }
        !(self.pitch_check.get() && f64::from(p.me.rotation.1) < self.pitch.get())
    }

    fn blocks<'a>(&self, host: &'a dyn ClientHost) -> Blocks<'a> {
        Blocks {
            host,
            blacklist: self.blacklist_on.get().then(|| enabled(&self.blacklist)),
            whitelist: self.whitelist_on.get().then(|| enabled(&self.whitelist)),
        }
    }

    /// `canActivate`: Legit needs a whitelisted item in hand when the whitelist is on.
    fn can_activate(&self, c: &Ctx) -> bool {
        self.mode_index() != 0
            || !self.whitelist_on.get()
            || self.whitelist.items.is_empty()
            || c.p.held.as_ref().is_some_and(|s| c.blocks.list_has(&enabled(&self.whitelist), s))
    }

    // ---- Legit ----

    fn legit_tick(&mut self, c: &mut Ctx) {
        if !self.can_activate(c) || !self.should_run(c.host, &c.p) {
            return;
        }
        let sneak_down = movement::down(c.host, "key.sneak");
        if self.legit_require.get() && !sneak_down {
            return;
        }
        let forward = forward_input(c.host);
        let ground = c.p.me.on_ground || self.legit.holding && c.p.me.velocity[1] > -0.2;
        let at_edge = forward <= 0.0 && ground && c.at_edge(0.2);
        let delay = random_ms(&self.legit_delay, c.cx);
        self.keys.sneak = self.legit.tick(at_edge, forward, &c.p, sneak_down, self.legit_require.get(), c.cx.now, delay);
    }

    /// `ScaffoldEdgeSneakHelper.onPreEntityUpdate`, while a bridging mode waits to activate.
    fn helper_tick(&mut self, c: &mut Ctx) {
        if !self.should_run(c.host, &c.p) {
            c.cx.claims.rotation.release(ME);
            return;
        }
        let sneak_down = movement::down(c.host, "key.sneak");
        let forward = forward_input(c.host);
        let mut at_edge = false;
        let ground = c.p.me.on_ground || self.helper.holding && c.p.me.velocity[1] > -0.2;
        if forward <= 0.0 && ground && c.at_edge(0.2) {
            at_edge = true;
            c.cx.claims.rotation.acquire(ME);
        }
        if c.cx.claims.rotation.is_owned_by(ME) && (forward > 0.0 || !at_edge && c.cx.now.saturating_sub(self.helper.edge_at) >= 500) {
            c.cx.claims.rotation.release(ME);
        }
        // `LegitScaffoldMode`'s range is the helper's default too (100..200 ms).
        let delay = 100 + c.cx.rng.below(101) as u64;
        self.keys.sneak = self.helper.tick(at_edge, forward, &c.p, sneak_down, false, c.cx.now, delay);
    }

    // ---- GodBridge ----

    fn god_reset(&mut self, c: &mut Ctx) {
        let g = &mut self.god;
        g.pending = true;
        g.target = None;
        g.task = None;
        g.task_ticks = 0;
        g.rotation = None;
        g.prev_left = false;
        g.prev_right = false;
        g.switching = false;
        g.direction = 0;
        g.pending_dir = 0;
        g.held = None;
        g.pending_reversed = false;
        g.key_idle = true;
        self.mouse.reset();
        c.cx.claims.movement_input.unlock(ME);
        c.cx.claims.right_click_use.unlock(ME);
    }

    fn god_task(&mut self, target: [f64; 2], blocks: bool, limit: u32) {
        let mut t = MoveTask::new(target);
        t.restore_on_done = false;
        self.god.task = Some(t);
        self.god.task_blocks = blocks;
        self.god.task_ticks = 0;
        self.god.task_limit = limit;
    }

    fn god_looking(&self, c: &Ctx) -> bool {
        let Some((_, side)) = c.crosshair() else { return false };
        let vy = c.p.me.velocity[1];
        if vy > 0.1 || vy < -0.1 || self.god.switching { side != 0 } else { side > 1 }
    }

    /// `isAtEdge`.
    fn god_at_edge(&self, c: &Ctx, dir: i32) -> bool {
        if dir > 4 {
            let Some(t) = self.god.target else { return true };
            let (mut x, mut z) = (c.p.me.pos[0], c.p.me.pos[2]);
            match dir {
                6 => (x, z) = (x - 0.15, t[1]),
                8 => (x, z) = (x + 0.15, t[1]),
                7 => (x, z) = (t[0], z - 0.15),
                _ => (x, z) = (t[0], z + 0.15),
            }
            return c.world.air([x.floor(), placement_y(c.p.me.pos[1]), z.floor()]);
        }
        c.at_edge(0.16)
    }

    /// `isNextBlockEmpty` (true when the block ahead is there, as the Java names it backwards).
    fn god_next_solid(&self, c: &Ctx) -> bool {
        let (mut x, mut z) = (c.p.me.pos[0], c.p.me.pos[2]);
        let t = self.god.target.unwrap_or([x, z]);
        match self.god.direction {
            1 => (x, z) = (x + 0.2, z + 0.2),
            2 => (x, z) = (x - 0.2, z + 0.2),
            3 => (x, z) = (x - 0.2, z - 0.2),
            4 => (x, z) = (x + 0.2, z - 0.2),
            6 => (x, z) = (x + 0.25, t[1]),
            8 => (x, z) = (x - 0.25, t[1]),
            7 => (x, z) = (t[0], z + 0.25),
            5 => (x, z) = (t[0], z - 0.25),
            _ => return true,
        }
        !c.world.air([x.floor(), placement_y(c.p.me.pos[1]), z.floor()])
    }

    fn god_should_reverse(&self, dir: i32, yaw: f32) -> bool {
        match yaw_bounds(dir) {
            Some((a, b)) => angular(f64::from(yaw), a) <= angular(f64::from(yaw), b),
            None => !self.god.reversed,
        }
    }

    fn god_rotation_now(&self, c: &Ctx) -> (f32, f32) {
        let g = &self.god;
        let long = c.cx.now.saturating_sub(g.move_at) >= 300;
        let target = g.target.unwrap_or(c.p.xz());
        god_rotation(g.direction, target, c.p.xz(), c.p.me.rotation.0, g.reversed, long)
    }

    fn god_diag_rotation(&self, c: &Ctx, point: [f64; 2]) -> (f32, f32) {
        let side = side_of_path(point, c.p.xz(), self.god.direction, c.hotbar_blocks(false));
        diagonal_rotation(self.god.direction, side, c.cx.now.saturating_sub(self.god.move_at) > 500)
    }

    /// `updateBridgeInput`: walk back (and to the side on a straight bridge) until the edge.
    fn god_input(&mut self, c: &Ctx) {
        let at_edge = self.god_at_edge(c, self.god.direction);
        if !at_edge {
            self.god.move_at = c.cx.now;
        }
        self.keys.back = Some(!at_edge);
        self.keys.left = Some(false);
        self.keys.right = Some(false);
        if !at_edge && self.god.direction > 4 {
            if self.god.reversed {
                self.keys.right = Some(true);
            } else {
                self.keys.left = Some(true);
            }
        }
    }

    /// `shouldReleaseControl`.
    fn god_release(&mut self, c: &mut Ctx, mouse_sum: f32) -> bool {
        if !c.cx.claims.rotation.is_owned_by(ME) {
            self.god.pending = true;
            self.keys.restore();
            return true;
        }
        let held = self.god.held.clone();
        if !c.keep_block(&held) {
            self.god.pending = true;
            self.keys.release_walk();
            return true;
        }
        if !movement::down(c.host, "key.back") {
            if !c.p.flying && !self.god_next_solid(c) {
                return false;
            }
            self.keys.release_walk();
            self.god.pending = true;
            return true;
        }
        if mouse_sum >= 10.0 {
            self.keys.release_walk();
            self.god.pending = true;
            return true;
        }
        false
    }

    /// `isRotationOffTarget` and `advanceTask`: true while a turn or a blocking task runs.
    fn god_busy(&mut self, c: &Ctx) -> bool {
        let mut off = false;
        if let Some(t) = &self.turn {
            let yaw = f64::from(c.p.yaw360());
            if angular(yaw, f64::from(t.ctrl.target.0.rem_euclid(360.0))) > 4.0 {
                off = self.god.rotation_pending;
            } else if self.god.rotation_pending {
                self.release_rotation();
                self.god.rotation_pending = false;
            }
        }
        let g = &mut self.god;
        let mut blocking = false;
        if let Some(task) = &mut g.task {
            if !task.completed && g.task_ticks < g.task_limit {
                g.task_ticks += 1;
                blocking = g.task_blocks;
            } else if task.completed {
                g.task_ticks = 0;
                g.task_blocks = false;
            } else {
                g.task = None;
                g.task_ticks = 0;
                g.task_blocks = false;
                self.keys.release_walk();
                blocking = true;
            }
        }
        off || blocking
    }

    /// `handleDirectionSwitch`: a tap of left or right turns the bridge 45°.
    fn god_switch(&mut self, c: &mut Ctx) -> bool {
        if self.god.switching && self.god.task.is_some_and(|t| t.completed) {
            let g = &mut self.god;
            g.task = None;
            g.target = g.pending_pos;
            g.direction = g.pending_dir;
            g.reversed = g.pending_reversed;
            g.switching = false;
            g.move_at = c.cx.now;
            g.switch_at = c.cx.now;
            self.keys.release_walk();
            let target = self.god.target.unwrap_or(c.p.xz());
            if self.god.direction < 5 {
                let rot = self.god_diag_rotation(c, god_point(target, self.god.direction, self.god.reversed));
                self.fixed_exact(rot, turn_speed(c.p.me.rotation.0, f64::from(rot.0.rem_euclid(360.0)), 15.0));
            } else {
                let rot = self.god_rotation_now(c);
                self.fixed_exact(rot, turn_speed(c.p.me.rotation.0, f64::from(rot.0.rem_euclid(360.0)), 12.0));
            }
            self.god.rotation_pending = true;
            return true;
        }
        let left = movement::down(c.host, "key.left");
        let right = movement::down(c.host, "key.right");
        let g = &mut self.god;
        if !g.switching {
            let (lt, rt) = if g.key_idle {
                (left && !g.prev_left, right && !g.prev_right)
            } else {
                (!left && g.prev_left, !right && g.prev_right)
            };
            g.prev_left = left;
            g.prev_right = right;
            if g.key_idle {
                g.key_idle = !lt && !rt;
                if lt {
                    g.pending_dir = turn(g.direction, 1);
                } else if rt {
                    g.pending_dir = turn(g.direction, -1);
                }
            } else {
                g.key_idle = lt || rt;
                if lt {
                    g.pending_dir = turn(g.direction, -1);
                } else if rt {
                    g.pending_dir = turn(g.direction, 1);
                }
            }
            g.switching = lt || rt;
            if !g.switching {
                return false;
            }
        }
        self.god.task = None;
        let here = c.p.block();
        let dir = self.god.direction;
        if !(c.world.air(here) || c.at_edge(0.2) || past_corner(c.p.xz(), dir)) {
            let pending = self.god.pending_dir;
            self.god.pending_reversed = self.god_should_reverse(pending, c.p.yaw360());
            let pos = god_point([here[0], here[2]], pending, self.god.pending_reversed);
            self.god.pending_pos = Some(pos);
            self.release_controls();
            let rev = self.god.reversed;
            let back_turn = dir > 4 && (!rev && pending == turn(dir, -1) || rev && pending == turn(dir, 1));
            if !back_turn && ((c.p.me.pos[0] - pos[0]).abs() > 0.15 || (c.p.me.pos[2] - pos[1]).abs() > 0.15) {
                self.god_task(pos, true, 40);
            } else {
                self.god.task = Some(MoveTask::done());
            }
        }
        false
    }

    /// `recoverIfStuck`: no progress for 800 ms, walk back onto the line.
    fn god_recover(&mut self, c: &mut Ctx) -> bool {
        if c.cx.now.saturating_sub(self.god.move_at) < 800 {
            return false;
        }
        let dir = self.god.direction;
        let y = if c.p.me.velocity[1] > 0.0 { placement_y(c.p.me.pos[1]) + 1.0 } else { placement_y(c.p.me.pos[1]) };
        let mut anchor = [c.p.me.pos[0].floor(), y, c.p.me.pos[2].floor()];
        if c.world.air(anchor) {
            anchor = offset(anchor, -1.0, dir);
            if c.world.air(anchor) {
                anchor = offset(anchor, 1.0, turn(dir, 2));
                if c.world.air(anchor) {
                    anchor = offset(anchor, -2.0, turn(dir, 2));
                }
            }
        }
        self.god.target = Some(god_point([anchor[0], anchor[2]], dir, self.god.reversed));
        let rot = self.god_rotation_now(c);
        self.god.rotation = Some(rot);
        self.fixed(rot, turn_speed(c.p.me.rotation.0, f64::from(rot.0.rem_euclid(360.0)), 15.0));
        let target = self.god.target.unwrap_or(c.p.xz());
        self.god_task(target, true, 40);
        self.god.move_at = c.cx.now;
        true
    }

    fn god_update_rotation(&mut self, c: &Ctx) {
        let g = &self.god;
        let rot = if g.direction == 0 {
            (c.p.me.rotation.0, 90.0)
        } else if g.direction < 5 {
            let target = g.target.unwrap_or(c.p.xz());
            self.god_diag_rotation(c, god_point(target, g.direction, g.reversed))
        } else {
            self.god_rotation_now(c)
        };
        if self.turn.is_none() || self.god.rotation != Some(rot) {
            self.fixed(rot, turn_speed(c.p.me.rotation.0, f64::from(rot.0.rem_euclid(360.0)), 15.0));
        }
        self.god.rotation = Some(rot);
    }

    fn god_tick(&mut self, c: &mut Ctx, mouse_sum: f32) {
        if !self.god.pending && self.god_looking(c) {
            c.cx.actions.push(Action::Click("key.use"));
        }
        if !(self.god.pending || self.god.rotation_pending || self.god.task_blocks) {
            self.god_input(c);
        }
        if self.god.pending {
            if self.god.task.is_some() || self.god.rotation.is_some() {
                self.release_controls();
                self.helper.enable(c.cx.now, 100 + c.cx.rng.below(101) as u64);
            }
            self.god_reset(c);
            let activation = self.god_activation.get();
            if let Some(place) = self.god.manual.step(c, activation) {
                self.god.pending = false;
                let dir = self.god.manual.direction;
                self.god.direction = dir;
                self.god.reversed = self.god_should_reverse(dir, c.p.yaw360());
                self.god.target = Some(god_point([place[0], place[2]], dir, self.god.reversed));
                self.god.held = c.p.held.as_ref().map(|s| item_id(c.world.h, s));
                if !movement::down(c.host, "key.jump") && !c.p.flying {
                    let target = self.god.target.unwrap_or(c.p.xz());
                    self.god_task(target, true, 40);
                    let rot = self.god_rotation_now(c);
                    self.god.rotation = Some(rot);
                    self.fixed(rot, turn_speed(c.p.me.rotation.0, f64::from(rot.0.rem_euclid(360.0)), 15.0));
                }
                self.god.move_at = c.cx.now;
            }
            return;
        }
        c.cx.claims.movement_input.lock(ME);
        c.cx.claims.right_click_use.lock(ME);
        if self.god_release(c, mouse_sum) {
            self.release_rotation();
            self.helper.enable(c.cx.now, 100 + c.cx.rng.below(101) as u64);
            c.cx.claims.movement_input.unlock(ME);
            c.cx.claims.right_click_use.unlock(ME);
            return;
        }
        if self.god_busy(c) || self.god_switch(c) || self.god_recover(c) {
            return;
        }
        self.god_update_rotation(c);
        self.god_input(c);
    }

    // ---- TellyBridge ----

    fn telly_reset(&mut self) {
        let t = &mut self.telly;
        t.pending = true;
        t.rises = 0;
        t.task = None;
        t.active = false;
        t.direction = 0;
        t.path.clear();
        t.held = None;
        self.mouse.reset();
    }

    fn telly_task(&mut self, target: [f64; 2]) {
        let mut t = MoveTask::new(target);
        t.restore_on_done = false;
        t.wait_for_ground = true;
        self.telly.task = Some(t);
    }

    fn telly_last(&self) -> Option<[f64; 3]> {
        self.telly.path.last().copied()
    }

    fn telly_repeat(&mut self, n: usize) {
        if let Some(last) = self.telly_last() {
            self.telly.path = vec![last; n];
        }
    }

    fn telly_move_target(&self, initial: bool) -> [f64; 2] {
        let last = self.telly_last().unwrap_or_default();
        let d = if initial { if self.telly.activated { 4.0 } else { 3.0 } } else { 2.0 };
        let o = offset(last, d, self.telly.direction);
        telly_point([o[0], o[2]], self.telly.direction)
    }

    fn telly_next_aim(&self, c: &mut Ctx) -> Option<[f64; 3]> {
        let last = self.telly_last()?;
        if self.telly.level != 0 && self.telly.path.len() == 4 {
            Some(elevated_point(last, 0.2, self.telly.direction, 0.45 + c.cx.rng.unit() * 0.2))
        } else {
            Some(aim_point(last, 0.3, 0.2, self.telly.direction))
        }
    }

    fn telly_aim(&mut self, c: &mut Ctx) {
        let Some(aim) = self.telly_next_aim(c) else { return };
        let changed = self.telly.last_aim.is_none_or(|l| (0..3).any(|i| l[i].floor() != aim[i].floor()));
        if changed {
            self.telly.last_aim = Some(aim);
            let place = self.telly_last().unwrap_or_default();
            let speed = turn_speed(c.p.me.rotation.0, dir_yaw(self.telly.direction, c.p.me.rotation.0), 8.0);
            self.point(aim, speed, self.telly.direction, place, c.p.me.rotation);
        }
    }

    fn telly_looking(&self, c: &Ctx) -> bool {
        let Some((hit, side)) = c.crosshair() else { return false };
        let Some(place) = self.telly_last() else { return false };
        let ok = if self.telly.level != 0 && self.telly.path.len() == 4 { side == 1 } else { side > 1 };
        hit == place && ok
    }

    fn telly_prune(&mut self, c: &Ctx) {
        let len = self.telly.path.len();
        let mut i = len as i64 - 1;
        while i >= (len as i64 - 3).max(0) && c.world.air(self.telly.path[i as usize]) {
            self.telly.last_aim = None;
            self.telly.path.remove(i as usize);
            i -= 1;
        }
        let Some(last) = self.telly_last() else { return };
        let n = self.telly.path.len();
        let next = if self.telly.level != 0 && n == 4 { [last[0], last[1] + 1.0, last[2]] } else { offset(last, 1.0, self.telly.direction) };
        if !c.world.air(next) {
            if n == 6 {
                self.telly.path.clear();
            }
            self.telly.path.push(next);
            self.release_rotation();
        }
    }

    fn telly_edge(&self, c: &Ctx, last: [f64; 3]) -> bool {
        let (x, z) = (c.p.me.pos[0], c.p.me.pos[2]);
        match self.telly.direction {
            6 => x - (last[0] + 0.8) >= -0.05,
            8 => x - (last[0] - 0.2) <= 0.05,
            7 => z - (last[2] + 0.8) >= -0.05,
            5 => z - (last[2] - 0.2) <= 0.05,
            _ => false,
        }
    }

    fn telly_passed_edge(&self, c: &Ctx) -> bool {
        let Some(l) = self.telly_last() else { return false };
        let (x, z) = (c.p.me.pos[0], c.p.me.pos[2]);
        match self.telly.direction {
            6 => x - (l[0] + 1.0) < -0.1 && (z - (l[2] + 0.6)).abs() <= 0.15,
            8 => x - l[0] > 0.1 && (z - (l[2] + 0.4)).abs() <= 0.15,
            7 => z - (l[2] + 1.0) < -0.1 && (x - (l[0] + 0.4)).abs() <= 0.15,
            5 => z - l[2] > 0.1 && (x - (l[0] + 0.6)).abs() <= 0.15,
            _ => false,
        }
    }

    fn axis_speed(&self, c: &Ctx) -> f64 {
        if self.telly.direction % 2 == 0 { c.p.me.velocity[0].abs() } else { c.p.me.velocity[2].abs() }
    }

    fn telly_rises(&self, c: &mut Ctx) -> u32 {
        let y = self.telly_y.get() as i64;
        if y == 0 {
            return 0;
        }
        let r = c.cx.rng.unit();
        (if r < 0.15 { y + 1 } else if r < 0.25 { y - 1 } else { y }) as u32
    }

    /// `updateMovementKeys`: jump at the path's edge, sprint otherwise.
    fn telly_keys(&mut self, c: &Ctx) {
        let Some(last) = self.telly_last() else { return };
        // `is_sprinting` can read false on a sprinting client; the forced sprint and forward keys
        // stand in for it.
        let sprinting = c.p.sprinting || self.keys.sprint == Some(true) && self.keys.forward == Some(true);
        if c.p.me.on_ground && (self.telly.level != 0 || sprinting) && self.telly_edge(c, last) {
            self.keys.jump = Some(true);
            return;
        }
        self.keys.jump = Some(false);
        self.keys.sprint = Some(true);
    }

    fn telly_update(&mut self, c: &mut Ctx) {
        if !self.telly.active {
            return;
        }
        if !c.p.me.on_ground {
            self.telly.airborne = true;
        }
        self.telly_prune(c);
        if self.telly.path.is_empty() {
            return;
        }
        if c.p.me.on_ground && (self.telly.activated || self.telly.airborne) {
            self.telly.level = if self.telly.activated || self.axis_speed(c) < 0.1 && self.telly_passed_edge(c) { 0 } else { 1 };
            self.telly.activated = false;
            self.telly.last_aim = None;
            self.telly.vertical = None;
            let rises = self.telly_rises(c);
            if self.telly.rises >= rises && self.telly.level == 1 {
                if self.telly_y.get() == 0.0 && self.axis_speed(c) >= 0.6 {
                    let t = self.telly_move_target(false);
                    self.telly_task(t);
                    self.telly_repeat(5);
                    self.telly.airborne = false;
                    self.telly_keys(c);
                    return;
                }
                self.telly.level = 0;
                if self.telly.vertical.is_none() {
                    let last = self.telly_last().unwrap_or_default();
                    let v = elevated_point(offset(last, 1.0, self.telly.direction), 0.0, self.telly.direction, 0.45 + c.cx.rng.unit() * 0.2);
                    self.telly.vertical = Some(v);
                    self.telly_task(telly_point([v[0], v[2]], self.telly.direction));
                }
                self.telly_repeat(1);
                self.telly_aim(c);
                return;
            }
            if self.telly.level == 0 {
                let (yaw, pitch) = telly_rotation(self.telly.direction, c.p.me.rotation.0);
                let jitter = if c.cx.rng.chance(0.5) { -4.0 } else { 4.0 } * c.cx.rng.unit();
                let rot = (yaw + jitter as f32, pitch - (c.cx.rng.unit() * 5.0) as f32);
                self.fixed(rot, turn_speed(c.p.me.rotation.0, f64::from(rot.0.rem_euclid(360.0)), 8.0));
                self.keys.sprint = Some(true);
                let t = self.telly_move_target(true);
                self.telly_task(t);
                self.telly_repeat(1);
                self.telly.airborne = false;
                self.telly.rises = 0;
            } else {
                let t = self.telly_move_target(false);
                self.telly_task(t);
                self.telly_repeat(4);
                self.telly.rises += 1;
                self.telly.airborne = false;
            }
        }
        if !c.p.me.on_ground {
            self.telly_aim(c);
        }
        self.telly_keys(c);
    }

    /// `shouldReset`.
    fn telly_should_reset(&mut self, c: &mut Ctx, mouse_sum: f32) -> bool {
        if !c.cx.claims.rotation.is_owned_by(ME) {
            self.telly.pending = true;
            self.keys.restore();
            return true;
        }
        let held = self.telly.held.clone();
        if c.hotbar_blocks(false) < 5 || !c.keep_block(&held) {
            self.telly.pending = true;
            self.keys.release_all();
            return true;
        }
        let back = movement::down(c.host, "key.back");
        let use_ok = !self.telly_right.get() || c.cx.mouse[1];
        if !back || !use_ok {
            if self.telly.active {
                let ground_ahead = self.telly_ground_ahead(c);
                if !c.p.flying && !ground_ahead {
                    return false;
                }
                self.keys.release_all();
            }
            self.telly.pending = true;
            return true;
        }
        if self.telly.active && mouse_sum >= 10.0 {
            self.keys.release_all();
            self.telly.pending = true;
            return true;
        }
        false
    }

    /// `isGroundPositionClear` (true when there is a block ahead to stand on).
    fn telly_ground_ahead(&self, c: &Ctx) -> bool {
        let (mut x, mut z) = (c.p.me.pos[0], c.p.me.pos[2]);
        match self.telly.direction {
            6 => x += 0.15,
            8 => x -= 0.15,
            7 => z += 0.15,
            5 => z -= 0.15,
            _ => return true,
        }
        !c.world.air([x.floor(), placement_y(c.p.me.pos[1]), z.floor()]) && c.p.me.on_ground
    }

    fn telly_tick(&mut self, c: &mut Ctx, mouse_sum: f32) {
        if self.telly.active {
            c.cx.claims.movement_input.lock(ME);
            c.cx.claims.right_click_use.lock(ME);
        } else {
            c.cx.claims.movement_input.unlock(ME);
            c.cx.claims.right_click_use.unlock(ME);
        }
        if !self.telly.pending && self.telly.active && self.telly_looking(c) {
            c.cx.actions.push(Action::Click("key.use"));
        }
        if self.telly.pending {
            if self.telly.active {
                self.helper.enable(c.cx.now, 100 + c.cx.rng.below(101) as u64);
                self.release_controls();
            }
            self.telly_reset();
            let activation = self.telly_activation.get();
            if let Some(place) = self.telly.manual.step(c, activation) {
                self.telly.pending = false;
                let dir = self.telly.manual.direction;
                self.telly.direction = dir;
                self.telly.path.push(place);
                let anchor = elevated_point(offset(place, -1.0, dir), 0.0, dir, 0.45 + c.cx.rng.unit() * 0.2);
                self.telly_task(telly_point([anchor[0], anchor[2]], dir));
                self.telly.held = c.p.held.as_ref().map(|s| item_id(c.world.h, s));
                self.telly.activated = true;
            }
            return;
        }
        if self.telly_should_reset(c, mouse_sum) {
            self.helper.enable(c.cx.now, 100 + c.cx.rng.below(101) as u64);
            return;
        }
        if !self.telly.active && self.telly.task.is_some_and(|t| t.completed) {
            self.telly.active = true;
        }
        self.telly_update(c);
    }

    /// Runs the active move task (`PlayerMovementTaskManager`) after the mode decided.
    fn drive_task(&mut self, p: &P) {
        let task = match self.mode_index() {
            1 => &mut self.god.task,
            2 => &mut self.telly.task,
            _ => return,
        };
        // The manager drops a task once it finished, after letting go of its keys once.
        if let Some(t) = task {
            let was_done = t.completed;
            t.update(p.xz(), p.me.on_ground);
            if !was_done {
                t.drive(&p.body(), &mut self.keys);
            }
        }
    }

    fn mode_pending(&self) -> bool {
        match self.mode_index() {
            1 => self.god.pending,
            2 => self.telly.pending,
            _ => true,
        }
    }

    fn reset_all(&mut self, cx: &mut Cx) {
        self.release_controls();
        self.god = God { pending: true, key_idle: true, ..God::default() };
        self.telly = Telly { pending: true, ..Telly::default() };
        self.mouse.reset();
        cx.claims.release_all(ME);
        cx.claims.movement_input.unlock(ME);
        cx.claims.right_click_use.unlock(ME);
    }
}

impl Module for Scaffold {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.mode),
            ValueRef::Range(&mut self.legit_delay),
            ValueRef::Bool(&mut self.legit_require),
            ValueRef::Number(&mut self.god_activation),
            ValueRef::Bool(&mut self.telly_right),
            ValueRef::Number(&mut self.telly_activation),
            ValueRef::Number(&mut self.telly_y),
            ValueRef::Bool(&mut self.block_count),
            ValueRef::Bool(&mut self.pitch_check),
            ValueRef::Number(&mut self.pitch),
            ValueRef::Bool(&mut self.blacklist_on),
            ValueRef::List(&mut self.blacklist),
            ValueRef::Bool(&mut self.whitelist_on),
            ValueRef::List(&mut self.whitelist),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        match id {
            LEGIT_DELAY | LEGIT_REQUIRE => self.mode.is("Legit"),
            GOD_ACTIVATION => self.mode.is("GodBridge"),
            TELLY_RIGHT | TELLY_ACTIVATION | TELLY_Y => self.mode.is("TellyBridge"),
            PITCH => self.pitch_check.get(),
            BLACKLIST => self.blacklist_on.get(),
            WHITELIST => self.whitelist_on.get(),
            _ => true,
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().to_owned())
    }

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        cx.claims.rotation.set_priority(ME, 6);
        if self.mode_seen != self.mode_index() {
            self.reset_all(cx);
            self.mode_seen = self.mode_index();
        }
        let Some(p) = P::read(host) else {
            self.count = None;
            return;
        };
        let h: &dyn Host = host;
        let level = p.me.level;
        let sens = host.input_options().sensitivity;
        let mouse_sum = self.mouse.tick(p.me.rotation, sens);
        // The sneak override lasts one tick, as the Java's post-tick restore does.
        self.keys.sneak = None;
        let blocks = self.blocks(host);
        let mut c = Ctx { host, world: World { h, level }, p, cx, blocks };
        // Mode logic, then the edge crouch while a bridging mode waits.
        match self.mode_index() {
            0 => self.legit_tick(&mut c),
            1 => self.god_tick(&mut c, mouse_sum),
            _ => self.telly_tick(&mut c, mouse_sum),
        }
        if self.mode_index() != 0 && self.mode_pending() {
            self.helper_tick(&mut c);
        }
        self.seen = format!(
            "mode {} pending {} edge {} ground {} keys {:?} manual {:?}/{} telly {} path {} claim {:?}",
            self.mode.get(),
            self.mode_pending(),
            c.at_edge(0.2),
            c.p.me.on_ground,
            self.keys,
            self.god.manual.place.or(self.telly.manual.place),
            self.god.manual.placed.max(self.telly.manual.placed),
            self.telly.active,
            self.telly.path.len(),
            c.cx.claims.rotation.owner(),
        );
        let count = if self.block_count.get() {
            if self.mode_index() == 0 {
                // `countBlocks(0)`: the held stack and the off hand.
                let held = c.p.held.as_ref().filter(|s| c.blocks.valid(Some(s))).map_or(0, ItemStack::count);
                Some(held + c.offhand_blocks(true))
            } else {
                Some(c.hotbar_blocks(true))
            }
        } else {
            None
        };
        let p = c.p;
        self.count = count;
        self.drive_task(&p);
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        if host.observed_screen_id().is_some() {
            return;
        }
        let Some(me) = Me::read(host) else { return };
        let Some(turn) = self.turn.as_mut() else { return };
        if let Some(p) = &mut turn.point {
            // `ScaffoldPointRotationController.update`: aim the pitch at the point, and the yaw
            // only once the player's last block is past the one being placed against.
            let (yaw, pitch) = rotation::aim(me.eye, p.at);
            let prev = [
                (me.pos[0] - me.velocity[0]).floor() as i32,
                (me.pos[1] - me.velocity[1]).floor() as i32,
                (me.pos[2] - me.velocity[2]).floor() as i32,
            ];
            let yaw_target = if passed(prev, p.place, p.dir) {
                if !p.speed_set {
                    turn.ctrl.speed = turn_speed(me.rotation.0, dir_yaw(p.dir, me.rotation.0), 8.0).clamp(2.0, 12.0);
                    p.speed_set = true;
                }
                rotation::continue_yaw(me.rotation.0, yaw)
            } else {
                me.rotation.0
            };
            turn.ctrl.target = (yaw_target, pitch);
        }
        let sens = host.input_options().sensitivity;
        if let Some((yaw, pitch)) = self.driver.run(&mut turn.ctrl, me.rotation, sens, cx.now) {
            cx.actions.push(Action::Rotate { yaw, pitch });
            self.mouse.turned((yaw, pitch));
        }
    }

    fn debug(&self) -> String {
        self.seen.clone()
    }

    fn movement_input(&mut self, _: &dyn ClientHost, event: &mut MovementInputEvent) {
        self.keys.apply(event);
    }

    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, _: &mut Cx) {
        let Some(n) = self.count else { return };
        if host.observed_screen_id().is_some() {
            return;
        }
        let s = n.to_string();
        let size = draw.size();
        let w = frame::text_width(draw, &s, 0.6);
        frame::text(draw, &s, [size[0] / 2.0 - w / 2.0, size[1] / 2.0 + 8.0], 0.6, count_color(n), true);
    }

    fn on_enable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.reset_all(cx);
        self.mode_seen = self.mode_index();
        let delay = random_ms(&self.legit_delay, cx);
        self.legit.enable(cx.now, delay);
        self.helper.enable(cx.now, 100 + cx.rng.below(101) as u64);
    }

    fn on_disable(&mut self, _: &dyn ClientHost, cx: &mut Cx) {
        self.reset_all(cx);
        self.count = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directions() {
        // Facing north (yaw 180) the bridge runs south (+Z, 7).
        assert_eq!(cardinal(180.0), 7);
        assert_eq!(cardinal(0.0), 5);
        assert_eq!(cardinal(90.0), 6);
        assert_eq!(cardinal(-90.0), 8);
        assert_eq!(offset([0.0, 64.0, 0.0], 2.0, 6), [2.0, 64.0, 0.0]);
        assert_eq!(offset([0.0, 64.0, 0.0], 1.0, 3), [-1.0, 64.0, -1.0]);
        assert_eq!(turn(5, -1), 3);
        assert_eq!(turn(3, 1), 5);
        assert_eq!(turn(6, 1), 1);
    }

    #[test]
    fn placement_geometry() {
        assert_eq!(placement_y(64.0), 63.0);
        assert_eq!(placement_y(64.5), 64.0);
        assert_eq!(god_point([3.4, -2.2], 6, false), [3.8, -2.8]);
        assert_eq!(telly_point([3.4, -2.2], 7), [3.4, -2.7]);
        assert_eq!(aim_point([1.0, 63.0, 1.0], 0.3, 0.2, 7), [1.8, 63.7, 2.0]);
        assert!(drifted([0.0, 63.0, 3.0], [1.0, 63.0, 0.0], 7, 2.0, 0));
        assert!(!drifted([0.0, 63.0, 2.0], [0.0, 63.0, 1.0], 7, 2.0, 1));
        assert!(past_corner([0.6, 0.0], 6));
        assert!(!past_corner([0.4, 0.0], 6));
    }

    #[test]
    fn rotations() {
        let (yaw, pitch) = god_rotation(6, [0.0, 0.5], [0.0, 0.5], 0.0, false, false);
        assert_eq!((yaw, pitch), (45.0, 78.0));
        assert_eq!(god_rotation(6, [0.0, 0.6], [0.0, 0.5], 0.0, true, true).1, 80.0);
        assert_eq!(telly_rotation(5, 10.0), (140.0, 90.0));
        assert!(passed([0, 63, 5], [0.0, 63.0, 4.0], 7));
        assert!(!passed([0, 63, 4], [0.0, 63.0, 4.0], 7));
        assert_eq!(count_color(40), 0xFF02_BE3A);
        assert_eq!(count_color(3), 0xFFFF_1414);
        assert!((turn_speed(0.0, 90.0, 8.0) - 12.0).abs() < 1e-6);
    }
}

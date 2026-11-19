# horizon-mod

OpenVape rewritten as a Horizon native mod (Minecraft 26.3, Rust, `mod_api`). The plan, the rules and the
event-to-hook table are in `../docs/horizon-rewrite-guide.md`. Module behaviour is in `specs/`; the Java in
`../src/main/java/gg/vape` is the reference when a spec is unclear, never something to translate line by line.

## Working rules

- The API is the pinned SDK in `.horizon/sdk/api/crates/`. Take every hook and host signature from it; grep it
  instead of guessing. `cargo horizon-mod hooks <words>` searches hooks offline.
- Most reads are handle methods, not host methods: `let h: &dyn Host = host;` then `entity.position(h)`,
  `living.health(h)`, `level.entities_in(h, min, max)`, `stack.item().id(h)`. The list of handle methods is in
  `.horizon/sdk/api/crates/horizon-mod-vocab/generated/mod_api_generated_host.rs` (`impl EntityRef {`, ...).
  `host.<fn>` exists for the client traits (`local_player`, `crosshair_target`, `raycast`, `project`, `camera`,
  `playing`, `window_focused`, `mapping`, `input_options`, `millis`, `data_files`). An empty item slot is `None`.
- Hooks only read the host and push `core::actions::Action`s. The dispatcher in `lib.rs` runs them after releasing
  the registry lock. Never call a host write while holding the registry.
- Rotation, attack, use and movement go through `core::control` claims (`cx.claims`).
- No `unwrap`/`expect` on host results in hook code.
- Put pure logic (maths, timing, state machines) in functions with unit tests that need no host.
- Before finishing: `cargo horizon-mod check` and `cargo test` pass, with no warnings from your files.

## Writing a module

Copy the shape of the reference modules: `src/modules/combat/left_clicker.rs` (values with prefixed ids, tick
state, per-frame clicking, jitter, claims) and `src/modules/render/esp.rs` (world boxes, HUD projection, hiding
name tags). HUD modules use `src/ui/frame.rs` (position, background, alpha rule, scaled text).

- One file per module: `src/modules/<category>/<module>.rs` (snake case), HUD modules in
  `src/modules/render/hud/<module>.rs`. Add only `pub mod <module>;` to that folder's `mod.rs`. Do not edit
  `src/modules/mod.rs`, `src/lib.rs`, `src/core/`, `src/render/` or `src/ui/`: report what you need instead.
- `ModuleInfo`: `name` is the Java module name (the profile's `"name"`); `color` and `description` come from the
  Java constructor `super(name, color, Category.X, description)` (color as `u32` ARGB: `-16711936` is
  `0xFF00FF00`); `default_key` is an input name like `"key.keyboard.r"` or None.
- Value ids must match the Java's `Value.getId()`: `name`, prefixed by `"<SubModule name>-"` for values owned
  by a sub-module, then by `"<parent id>-"` for each parent (set by `addDependentValues`,
  `ModeValue.whenEqualTo(..).applyTo(..)`, `addActiveMode`; the last call wins). Example: `Break blocks-Break
  blocks delay`. Some specs list ids without the prefix: check the constructor in the Java. Keep `values()` in
  the Java's `addValue` order and write `value_visible` for "shown when" rules.
- Value types (`core::value`): `BoolValue`, `NumberValue`, `ModeValue` (options = serialized names),
  `RangeValue` (`RandomValue`), `ColorValue` (h, s, b, a in 0..1), `TextValue` (`.base64()` for `b64:`),
  `ListValue` (`LimitValue`/`OptionalLimitValue`; match held items with `core::items::held_matches`),
  `FilterValue` (`EntityTargetFilterValue`, id `"Target Settings <module>"`, check with `core::targets::is_valid`).
- Hooks are `Module` trait methods (`core::registry`): `tick_pre/post`, `frame` (every rendered frame, for
  clicking and smooth aim), `hud`, `world`, `name_tag`, `entity_outline`, `render_living_pre`, `camera_pose`,
  `compute_fov`, `render_fog`, `movement_input`, `mouse_button`, `interaction`, `attack_target`, `packet_send`,
  `packet_receive`, `on_enable/on_disable`, `level_load/unload`, `menu_background`, `profile_load/profile_save` (profile data that is not a value). If a module needs a hook that is not there, write
  the logic as a plain method, note the hook it needs in your report, and leave it uncalled.
- `cx` gives `actions`, `notify`, `claims` (claims plus cross-module signals such as `hit_select_pause`),
  `social` (friends/enemies), `rng`, `positions` (old/current entity positions and `living`, the living
  entities near the player at the last tick), `frames`, `mouse` (physical buttons) and `now`.
- Shared helpers: `core::targets` (`Me::read`, `scan`, `is_valid`, `Kind`), `core::rotation` (`aim`, `wrap`,
  sensitivity grid, `Fixed` + `Driver`), `core::clicks` (`Engine`, `ClickCycle`, `RandomClickDelay`, `Jitter`),
  `core::items`, `render::world` (box lines/quads), `render::screen` (projection), `render::gui`, `ui::frame`.
  Horizon has no outgoing-rotation override: "silent" rotations turn the real view.
- Features that need something Horizon lacks: implement what you can and list the gap in your report. Do not
  invent host methods.

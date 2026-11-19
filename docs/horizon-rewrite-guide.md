# Rewriting OpenVape as a Horizon mod

This guide is for whoever does the rewrite, a person or an agent. It says what to build, in which order, and how
to check each piece. The Horizon facts below were checked against `horizon-rust/horizon` `main` on 2026-11-19.
Anything marked *verify* was not confirmed; check it against the SDK of the Horizon commit you pin before relying
on it.

## What you are building

A Horizon native mod (`.hmod`) for Minecraft 26.3, written in Rust against `mod_api` (the `horizon-mod-api`
crate). The Horizon launcher compiles it on the player's machine and links it against the prebuilt game of one
pinned Horizon commit. There is no injector, JVMTI agent, payload JAR or wrapper session.

The Java tree in `src/main/java/gg/vape` is the specification. Read it for behaviour, defaults, thresholds and
timing, and do not translate it line by line: 303 of the 456 module files import the `wrapper`, `mapping`,
`protocol` or `unmap` layers, which exist only to reach obfuscated Minecraft across nine versions. When a module
branches by Minecraft version, follow the 1.21 and 26.x branch (`reflect/Vanilla262Mappings.java`,
`module/MinecraftVersionConstraint.java`). That is the combat and movement model Horizon plays.

- Mod id: `openvape`.
- Crate location: `horizon-mod/` at the root of this repository, so the Java reference stays next to it.
- Mod kind: native. Reach, silent rotations, Step and Timer need the native route (`[[native.mixin]]`), which a
  WebAssembly mod cannot declare. Keep native-route code in `src/native/` and everything else on the public hooks,
  so most of the crate stays portable to wasm.

## What not to port

| Java | Why |
| --- | --- |
| `mapping`, `wrapper`, `unmap`, `reflect`, `asm`, `runtime`, `lifecycle` | Name resolution, bytecode patching and the JVM lifecycle. Horizon hooks bind to real Rust identifiers. |
| `protocol` | Packet classes for old versions. Horizon exposes packets through `client_packet`, `client_packet_send` and `ClientHost::send_packet`. |
| `native/`, `tools/`, `gui/` | Injection and the injector GUI. |
| `account`, `api`, `sync`, `friend/activity`, `friend/ping`, `config/PublicProfile*`, `config/OnlineSettingsPayload.java` | The Vape backend. There is nothing to talk to. A local friends list for target filters is new code in `core/targets.rs`. |
| `AntiFML`, `DiscardedBlink`, `KnockbackTest`, `C02Debug`, `C08Debug`, `NoOpModuleShellA`, `MouseDelayFix`, `SelfDestruct` | The Forge handshake, dead or debug code, 1.8 packet names, a 1.8 input bug, and unloading an injected client. |

Anything else under `gg/vape` that exists only to talk to the JVM or the Vape backend is out too.

## Setup

1. Install the Horizon launcher and `cargo horizon-mod`, as step 1 of Horizon's "Your first content mod" page
   describes.
2. From the repository root, run `cargo horizon-mod new horizon-mod --template native`. It pins the build of the
   current Nightly; pass `--horizon <build>` to choose one.
3. Add `horizon-mod/.horizon/` to `.gitignore`. The SDK is fetched there by any `cargo horizon-mod` command and is
   never committed.
4. Build into a test instance: `horizon-launcher native-build horizon-mod --instance "<instance>" --trust-native-code`.

The commands used on every iteration:

| Command | Use |
| --- | --- |
| `cargo horizon-mod check` | Package rules, `cargo check` for this machine and for wasm32, and a list of the API items the mod uses. Run it before every commit. |
| `cargo horizon-mod hooks <words>` | Searches the pinned build's hooks offline by id, doc text and NeoForge, Fabric and Paper names. Use it to confirm every hook this guide names. |
| `horizon-launcher native-build …` | Compiles the mod into an instance. Failures are in `native/build.log`. |
| `horizon-ctl` | Drives a running game over a local socket: `launch` a world, read `state`, press `keys`, `turn`, run a `command`, take a `screenshot`. `horizon-ctl mcp`, or `horizon-launcher mcp`, serves the same commands as MCP tools. Build it from a Horizon checkout with `cargo build --profile fast -p horizon-client-lib --bin horizon-ctl`. |
| `cargo horizon-mod update` | Moves the pin and lists what the move breaks. Only between waves. |
| `cargo horizon-mod fits` | Whether the mod fits newer builds. Exit code 1 means it does not; run it in scheduled CI. |

Take hook and host signatures from the pinned SDK's rustdoc, not from this guide. Some client hooks receive a
read-only `&dyn ClientHost` (input and drawing hooks, for example) and others a `&mut dyn ClientHost`.

## Crate layout

```text
horizon-mod/
├── horizon-mod.toml
├── Cargo.toml
├── src/
│   ├── lib.rs              # the one #[mod_api::horizon_mod] impl Hooks; forwards to the registry
│   ├── core/
│   │   ├── registry.rs     # Module trait, registration, enable/disable, dispatch
│   │   ├── value.rs        # value types
│   │   ├── bind.rs         # key binds, toggle and held modes
│   │   ├── profile.rs      # profiles in Host::data_files(), Vape JSON format
│   │   ├── actions.rs      # the action queue
│   │   ├── control.rs      # claims on rotation, attack, use and movement for this tick
│   │   ├── rotation.rs     # angle maths, smoothing
│   │   ├── clicks.rs       # CPS and random click delays
│   │   ├── inventory.rs    # port of module/utility/inventory
│   │   ├── targets.rs      # entity filters, teams, friends, bots
│   │   └── notify.rs       # notifications
│   ├── render/
│   │   ├── gui.rs          # rounded rects, outlines, shadows on DrawContext
│   │   ├── world.rs        # boxes, lines and tracers on WorldDrawContext
│   │   ├── project.rs      # world to screen through ClientHost::project
│   │   └── font.rs
│   ├── ui/
│   │   ├── hud/            # array list, watermark, info panels
│   │   └── clickgui/
│   ├── modules/
│   │   ├── mod.rs
│   │   ├── render/ combat/ blatant/ utility/ world/ macros/
│   └── native/             # native-route support code only
├── specs/                  # one Markdown spec per module
└── tests/
```

`lib.rs` is the one file every hook passes through. Wave 0 writes its forwarding methods: each locks the registry,
calls the matching method on every enabled module, releases the lock, and drains the action queue where the host
allows writes. Later work adds a forwarding method only when a module needs a hook nobody forwards yet. Each
category's `mod.rs` holds one `register(...)` line per module, so parallel work collides only on one-line
additions.

## Rules for every module

1. Inside a hook, a module reads from the host and pushes actions (`Rotate`, `ClickAttack`, `HoldKey`,
   `SendPacket`, `CloseScreen`, `Notify` and so on) onto the queue in `core/actions.rs`. The dispatcher runs them
   after it releases the registry lock. Some host calls fire other hooks synchronously (closing a screen runs the
   screen-closing hooks), which would deadlock on the registry's `Mutex`. Input and drawing hooks also get a
   read-only host, so their writes have to wait for the next client tick anyway. Horizon's own `widget_screen`
   example defers its close the same way.
2. Anything that turns the view, attacks, uses an item or moves the player goes through `core/control.rs`, the port
   of `module/control` (`PrimaryActionControlClaim`, `SecondaryActionControlClaim`, `MouseOverUpdateControlClaim`
   and the rest). Each tick has one owner per claim, chosen by priority. Without this, AimAssist, KillAura and
   Scaffold fight over the rotation.
3. Prefer the vanilla paths. `ClientHost::click_mapping` and `set_mapping_down` press attack, use, movement and
   hotbar keys through vanilla's own checks, and `set_local_rotation` turns the view; the game then sends the
   packets a normal client sends. Use `send_packet` or a native mixin only when that is impossible, and say why in
   the module's spec.
4. Read the world through the handles in events and through host reads: `level_all_entities`, `level_entities_in`,
   `entity_bounding_box`, `entity_eye_position`, `raycast`, `crosshair_target`, `camera`. Check a stored
   `EntityRef` again each tick, because an entity's handle goes stale once it is removed.
5. Every value keeps the Java value's id and aliases, so old profiles still load.
6. Treat a panic in a hook as a game crash. Handle every `Result` and `Option` the host returns.

## Vape events and their Horizon hooks

The most used events in `module/` are `EventPreTick` (53 files), `EventRender` (30), `EventPrePlayerTick` (27),
`EventPreRenderTick` (16), `EventPacketSend` and `EventPacketReceive` (15 each), and `EventPostTick` and
`EventMouseButton` (13 each).

| Vape event | Horizon | Notes |
| --- | --- | --- |
| `EventPreTick`, `EventPostTick` | `client_tick_pre`, `client_tick_post` | Drain the action queue in `client_tick_pre`. |
| `EventPrePlayerTick`, `EventPreLocalPlayerTick` | `client_tick_pre` while a local player exists | *Verify* whether `entity_tick_pre` fires for the local player on the client. |
| `EventPreMotion`, `EventMotion`, `EventPostMotion` | No direct hook | `set_local_rotation` before the tick's player sync puts the look into that tick's move packet. A rotation the camera does not show (a silent rotation) needs a mixin on the player sync, or a cancelled move packet in `client_packet_send` plus a replacement sent with `send_packet`. |
| `EventPreMove`, `EventMove`, `EventPostMove` | `movement_input` | Edits the seven movement keys and the axes before vanilla applies them. Changing the motion vector itself needs a mixin. |
| `EventPacketSend` | `client_packet_send` | Observes or cancels outgoing play packets; it cannot change them. Send with `ClientHost::send_packet`. |
| `EventPacketReceive` | `client_packet` | *Verify* the side of `player_velocity` before using it for Velocity. |
| `EventRender2D` | `register_gui_layers`, `gui_layer_draw`, `gui_render_post` | HUD layers sit among vanilla's, so other mods can hide them. |
| `EventRender3D`, `EventRenderWorldPass*`, `EventRenderTracers3D` | `render_level_stage`, `submit_custom_geometry` | `WorldDrawContext::lines` and `quads`. |
| `EventPreRenderLiving`, `EventRenderPlayerPre`, `EventRenderPlayerPost` | `render_living_pre`, `render_living_post`, `render_player_pre`, `render_player_post` | Chams. |
| `EventNameFormat` | `render_name_tag`, `player_name_format` | NameTags. |
| Glow ESP | `entity_outline` | Sets the outline colour this client draws for any entity. |
| `EventKeyPress`, `EventKeyBindingState` | `input_key`, `key_mapping_pre` | Binds. These hooks get a read-only host. |
| `EventMouseButton`, `EventClickMouse` | `mouse_button_pre`, `mouse_button_post`, `interaction_key_mapping_triggered` | |
| `EventPreAttack`, `EventPostAttack`, `SyntheticAttackRequestEvent` | `client_attack_target`; `click_mapping("key.attack")` for a synthetic attack | `client_attack_target` can replace or add targets, but the client rechecks reach, held-item range and occlusion for each one. |
| `EventRightClickMouse`, `EventPlayerUseItem` | `interaction_key_mapping_triggered`, `right_click_item` | *Verify* that `right_click_item` fires on the client. |
| `EventGuiOpen` | `screen_opening`, `screen_closing` | |
| `EventWorldChange` | `client_level_load`, `client_level_unload` | |
| `EventChat` | `client_chat`, `client_chat_received` | |
| `EventSetSprinting` | The sprint flag of `movement_input`; `player_sprint` | *Verify* the side of `player_sprint`. |
| `EventFogDensity` | `render_fog`, `compute_fog_color` | |
| XRay block events | `block_render_visibility`, then `ClientHost::refresh_render_visibility` | *Verify*. |
| Freecam, Zoom | `camera_pose`, `camera_read`, `ClientHost::set_camera_entity`, `zoom`, `compute_fov` | |
| `EventStep`, `EventStepHeightOverride`, `EventLivingTravel*` | No hook | Native mixin. |
| `EventWindowClick` | *Verify* with `cargo horizon-mod hooks container click` | |

## Values and profiles

Port these value types from `value/`: `BooleanValue`, `NumberValue`, `ModeValue`, `ListValue`, `StringValue`,
`ColorValue`, `BindValue`, `LimitValue` and `OptionalLimitValue`, `RandomValue`, `RandomClickDelayValue`,
`EntityTargetFilterValue`, `StringMapValue`, `SubModuleValue` and `ItemLimitDataGroupValue`, plus
`ConditionalValue` and `ValueCondition`, which hide values in the GUI. The suggestion providers are GUI
autocomplete and can wait until the click GUI needs them.

Keep Vape's JSON shape so old profiles load unchanged. From `module/Mod.java` (`toJson`, `loadJson`) and
`value/Value.java`, each module object has:

- `name`, matched case-insensitively;
- `keybinds_2`, the current key codes, or the older `keybinds`, which `loadJson` converts;
- `bind_mode`, `TOGGLE` or `HELD`;
- `values`, an array of objects matched by `id` or one of the value's aliases, holding only non-default values;
- `visible`, present only when it differs from the default.

*Verify* which encoding `keybinds_2` uses (find the conversion in `input/`) and map it to the GLFW encoding that
Horizon's input hooks use.

Store profiles with `Host::data_files()`, which is rooted at `<game>/horizon-mod-data/openvape/`, as
`profiles/<name>.json`. Do not keep module values in Horizon settings: a setting is one file per key and appears on
the mod's page in Options > Mods. Register a few settings for what a player expects to find there, such as the
click GUI key and the active profile.

The mod cannot read outside its own folders, so importing from Vape's directory (`~/.vapeclient/`, see
`lifecycle/ClientLifecycleLogWriter.java`) is a separate step: either the player copies profiles into
`horizon-mod-data/openvape/import/`, or a small command in the existing `gui/` crate copies them. Confirm the
profile file layout in `config/Profile.java` before writing it.

## Rendering

The 2D path is the `DrawContext` a HUD layer or screen hook receives, in GUI pixels: `fill`, `fill_gradient`,
`quad` (any four points), `sprite`, `text`, `text_width`, `item_stack`, `push_clip` and `pop_clip`, and the pose
calls `push`, `pop`, `translate` and `scale`. Vape's rounded rectangles, shadows and outlines become quads built in
`render/gui.rs`.

Vape ships its own fonts (`poppins_rg.ttf`, `proxima.ttf`, `proximabd.ttf`, `noto.ttf` in
`src/main/resources/resources`) and a 6,069-line font renderer in `ui/font`. Start with vanilla text. For the custom
fonts, rasterize an atlas, upload it with `ClientHost::mod_image` and draw glyphs from it (*verify* how a
`mod_image` is addressed when drawing).

Vape's shaders (`universal_*`, `block_esp_*`) map to Horizon render pipelines registered in
`register_render_pipelines` (Horizon's render-pipelines page). Leave them until the visual modules work with plain
quads.

In the world, `render_level_stage` hands a `WorldDrawContext` with `lines(&[WorldLine])` and `quads(&[WorldQuad])`
for boxes, tracers, trajectories and block highlights. For 2D ESP and name tags, project points with
`ClientHost::project` and draw on a HUD layer.

The 206 textures in `src/main/resources/resources/textures` go into the package's `assets/` (*verify* the path and
how mod sprites are named).

A mod's own screen, which the click GUI needs, follows Horizon's `docs/modding/examples/src/widget_screen.rs`: state
in a `Mutex`, input through the `screen_*_pre` hooks, drawing in `screen_render_post`, closing deferred to the next
client tick.

## Waves

Each wave starts after the previous one is merged. Within a wave, modules are independent units of work.

### Wave 0: the foundation

Done in order by one owner, because everything else depends on it. Scaffold the crate, write `lib.rs`'s
forwarding methods, and build the registry, values, binds, profiles, action queue, control claims, rotation maths,
click timing, target filters, notifications and render helpers. Add a debug chat command that toggles any module
by name and sets a value, so `horizon-ctl command` can drive tests. Set up CI to run `cargo horizon-mod check` and
the unit tests.

It is done when a stub module toggles by bind and by command, its values round-trip through a profile, and a real
Vape profile object loads. Reference: `module/Mod.java`, `value/`, `input/`, `config/Profile*.java`,
`module/control/`, `rotation/` (2,369 lines), `click/`, `notification/`.

### Wave 1: HUD and visuals, public hooks only

HUD and array list (`module/render/hud`, 1,624 lines), on-screen notifications, ESP, Tracers, NameTags, Chams,
ItemESP, StorageESP, Search, SpawnerFinder, BedPlates, Indicators, Health, Arrows, Trajectories, Explosions,
Freecam, Fullbright, AntiDebuff, PropHunt, XRay and MurderFinder.

The click GUI also starts in this wave, with one owner. It is the largest piece of the project (`ui/click`, 532
files, 51,613 lines) and every module appears in it. Build the frame, category panels and the editors for each
value type first, then theming and animation.

### Wave 2: combat and utility through vanilla input

`module/utility/inventory` (10,557 lines) is a shared library for this wave. Port it first, with one owner, as
`core/inventory.rs`.

Then LeftClicker, RightClicker, ClickerMod, AimAssist, Triggerbot, HitSelect, WTap, JumpReset, Sprint, BlockHit,
HitSwap, ShieldBreaker, NoItemRelease, BowAimbot, AutoMace, CrystalAura, AutoAnchor, AutoTool, AutoArmor,
ArmorSwitch, InvCleaner, InventoryManager, InventoryFill, Refill, AutoHotbar, AutoTotem, AutoPearl, PearlCatch,
Throwpot, ThrowDebuff, WindCharge, MLG, Parkour, Panic, AutoFish, ChestSteal, BedBreaker, FastPlace, AntiAFK and
the macros. The biggest are CrystalAura (2,731 lines with its package), AimAssist (1,433) and AutoMace (1,432).

### Wave 3: packets, movement and the native route

Velocity, KnockbackDelay, Blink, FakeLag, Backtrack, Timer, NoFall, Fly, Speed, Strafe, Step, LongJump, Phase,
NoSlowdown, KeepSprint, OmniSprint, SafeWalk, InvWalk, Scaffold, Clutch, BlockIn, AutoLadder, AntiFall, Reach,
HitBoxes, KillAura, SilentAura, HitFlick, AntiBot, AutoHeal, Regen and PotionSaver. The biggest are BlockIn (4,715
lines across `blatant/blockin` and `utility/BlockIn`), AutoLadder (3,395), Clutch (3,335 in `blatant`) and Scaffold
(2,218).

Mixins tie the mod to one game build, and a change elsewhere in a target function's body is not reported. Every
mixin target goes in `native/TARGETS.md` with the function path, so a pin move knows what to re-read.

Test these in single player or on a local server. Horizon's dedicated server runs an anticheat by default: its
`combat` check kicks and then bans a client that attacks two entities in one tick or attacks without swinging, and
its `ground` check does the same for false on-ground claims. Its `prediction` and `timer` checks only log for now.

## Porting one module

This is the unit of work, for a person or an agent.

1. Write the spec. Read the module's class and its lower-case sibling package, for example
   `module/combat/AimAssist.java` and `module/combat/aimassist/`. Fill in `specs/<category>/<Module>.md` from the
   template below. The recovered source still has obfuscated names in places (`Mod.Q()`, `Mod.v(long, boolean)`);
   name things by what they do and note the original name in the spec.
2. Map each Vape event the module uses with the table above, and confirm every hook with
   `cargo horizon-mod hooks`. If a capability is missing, write "needs native route" and the reason in the spec,
   and move the module to wave 3.
3. Implement `src/modules/<category>/<module>.rs` and add its `register(...)` line.
4. Unit-test the pure logic (angles, timing, filters, state machines) with plain Rust tests. Horizon's
   `testing::FakeHost` has no client backend, so client writes refuse there. Keep logic out of host calls so it can
   be tested without the game.
5. Run `cargo horizon-mod check`.
6. Check it in the game: build into the test instance, launch a creative world with `horizon-ctl`, toggle the
   module with the debug command, then read `state` and take a `screenshot`. Attach the screenshot to the pull
   request.
7. Add a profile test: a Vape JSON object with the module's non-default values loads, and saving writes it back
   the same.

A module is done when its spec, code, unit tests and profile test are merged, `check` passes, and the in-game check
has a screenshot.

### Spec template

Wave 0 creates this file as `specs/TEMPLATE.md`.

```markdown
# <Module>

Java: <main class path>, <package path>
Category: <render | combat | blatant | utility | world | macros>
Wave: <1 | 2 | 3>

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |

## Behaviour

What it does on enable, on each tick, on each event it listens to, and on disable.
Follow the 1.21/26.x branch. List each version branch that was dropped and why.

## Effects on the game

Keys it presses, rotations it requests, packets it sends or cancels, screens it opens.
Which control claims it takes, and at what priority.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |

## Native route

None, or: the target function, what the mixin changes, and why no hook can do it.

## Original names

Obfuscated names in the Java and what they turned out to be.
```

## Pin moves

Use one pin for a whole wave. Between waves, run `cargo horizon-mod update`, fix what it lists, and re-read every
function in `native/TARGETS.md`. Run `cargo horizon-mod fits` in a scheduled CI job so a breaking Horizon change
shows up before players hit it.

## Distribution

Each install has to allow native code before the launcher builds the mod (`--trust-native-code`, revocable in
Settings > Storage). Listing it in Horizon's registry needs a public source repository, a signed release file and a
pull request to `horizon-rust/horizon-mods`, which a maintainer reviews. Otherwise players build it themselves from
source.

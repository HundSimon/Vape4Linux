# LeftClicker (module name "AutoClicker")

Java: `module/combat/LeftClicker.java` (extends `ClickerMod`); engine in `click/ClickEngine.java`
Category: combat
Wave: 2

The shared click engine, timing models, jitter and deferral rules are in `ClickerMod.md`. This file lists what is specific to the left button.

## Values

The Java module is constructed with the name `AutoClicker`, so the module id in profiles is `AutoClicker`. A value id is the constructor name string (a value owned by a plain module has no prefix). Display order is the order below.

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Hold to click` | none | bool | true | | always |
| `Trigger mode` | none | bool | false | description "Only clicks while hovering an entity" | always |
| `Break blocks` | none | bool | false | | always |
| `Break blocks delay` | none | random range (ms, 2 numbers) | 0 to 10 | allowed 0 to 2000, format `#`, no suffix | `Break blocks` on |
| `Break blocks whitelist` | none | bool | false | | `Break blocks` on |
| `autoclicker-blockbreak-items` | none | item list | `pickaxes`, `shovels` | allow-list; entries are item classes | `Break blocks whitelist` on (which itself needs `Break blocks`) |
| `CPS` | none | random range (2 numbers) | 6 to 13 | allowed 1 to 20, format `#.#`, display with 0 fraction digits; only the integer parts are used | always |
| `Randomization` | none | mode | `Extra` | `Normal`, `Extra`, `Extra+` (indexes 0, 1, 2) | always |
| `Jitter` | none | bool | false | | always |
| `Limit items` | none | bool | false | | always |
| `autoclicker-allowed-items` | none | item list | `swords` | allow-list | `Limit items` on |

Notes:
- The two item-list ids are not display names; `LimitValue.create(owner, id, name, ...)` uses the first string as the id. `autoclicker-allowed-items` is also the id used by RightClicker (different module, no clash).
- `Break blocks delay` is a `RandomValue`: a draw in `[min, max]` is made at each use.
- Detail suffix shown in the HUD: `"<cps display>cps"`.

## Behaviour

Per cycle behaviour is the engine in `ClickerMod.md` with these left-only parts.

### Blocked state (`computeBlocked`, evaluated each `EventPreTick`)

`blocked` (volatile flag read by the worker; `isClickCycleBlocked`) is true when any of these holds, in this order (each of the first four also clears `breakingBlock`):

1. The global client input switch is off (`ClientSettings.INSTANCE.isInputEnabled()`).
2. The window is not focused.
3. The claim `SharedModuleControlClaims.mouseButtons.isLocked()` (another module has locked the mouse buttons).
4. The local player is null.
5. Otherwise `blocked = breakingBlock = !shouldAllowClick(player)`.

While `blocked`, the click cycle does nothing.

### Break blocks (`shouldAllowClick`)

Returns `true` (clicking allowed, not mining) except in this situation:

```
if the physical attack button is not down:   breakBlockTimer.reset(); return true
if Break blocks on and breakBlockTimer.elapsed >= random(Break blocks delay):
    if the current screen is of class MappedClasses.Ft: return true      // original class Ft, a container/GUI screen; unresolved
    if Break blocks whitelist on and held item not in autoclicker-blockbreak-items: return true
    if playerController is null: return true
    ray = RotationManager.rayTraceUsingManagedRotation(reach = playerController.N(), expansion 0, extended=false)
          // N() is the survival block reach (the gamemode block-reach distance)
    if ray is a block hit: return false           // => breakingBlock = true
    breakBlockTimer.reset()
return true
```

So the crosshair must stay on a block for `delay` ms without the timer being reset (it resets every time the ray is not on a block and every time the button is released).

When `breakingBlock` is true, the pre-tick handler does this extra work:

```
if breakingBlock && window focused && input enabled && no screen open
   && engine.isActivationHeld() && !key.attack.isKeyDown():
        engine.pressClickButton()          // holds attack down so vanilla mines the block
```

and `shouldSuppressClickRelease()` returns `breakingBlock`, so a running cycle will not release the attack key. The key is released later by the user releasing the mouse (the physical state drives it) or by the next cycle once `breakingBlock` clears. `pressClickButton` also calls `generateJitter`.

The 1.8.9 handler `keepLegacyBlockBreakingResponsive` (`EventSendClickBlockToController`, resets `leftClickCounter` to 0) applies to 1.8.9 only. Dropped.

### Overrides to the base engine

- `isTriggerModeEnabled()` returns `Trigger mode`.
- `isHitSelectActive()` is true when the HitSelect module exists, is enabled and its Pause sub-mode is currently cancelling (`HitSelect.isRightClickCancelActive()`; see `HitSelect.md`).
- `shouldSimulateBlockHit()`: true when the `BlockHit` module exists and `blockHit.shouldBlock()`. While true, `key.use` is pressed together with `key.attack` for the hold phase and released afterwards. (Pre-1.9 sword block-hit; BlockHit has its own spec. If BlockHit is not ported yet, return false.) The method also sets the dead legacy state described in `ClickerMod.md`; ignore.
- `isClickCycleBlocked()` returns `blocked`; `shouldBlockClick` returns false (base).

### HitSelect link

`ClickerMod.shouldDeferAttack` consults `isHitSelectActive()` and then also needs the entity under the crosshair to have `hurtResistantTime > 12` while `player.onGround`; if so the click is skipped for this cycle.

## Effects on the game

- Presses and releases `key.attack` through a synthetic attack request. Presses `key.use` only for block-hit.
- Holds `key.attack` down for as long as the crosshair is on a block and the delay has elapsed (vanilla mining).
- Jitter: view rotation as in `ClickerMod.md`.
- Claims read: `mouseButtons` (blocked while locked). Claims taken: none. The synthetic-attack veto path is `AttackKeyController.requestSyntheticAttack`.
- Vanilla applies the 1.9+ attack cooldown itself; the clicker does not check the cooldown (except trigger mode in the pre-1.9 branch, dropped).

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreTick` (`updateBlockedState`) | `client_tick_pre` | unconfirmed |
| Click scheduling | see `ClickerMod.md` | unconfirmed |
| `pressAttack` | `ClientHost::click_mapping("key.attack")`; for the mining hold use `set_mapping_down("key.attack", true/false)` | unconfirmed |
| `pressUseItem` (block-hit) | `ClientHost::set_mapping_down("key.use", ...)` | unconfirmed |
| physical attack button state | `mouse_button_pre`/`input_key` tracking, or a host read | unconfirmed |
| `RotationManager.rayTraceUsingManagedRotation` with block reach | `ClientHost::raycast` / `crosshair_target` | unconfirmed |
| `ClientSettings.isInputEnabled`, focus | Rust-side client state flag plus host read of window focus | unconfirmed |
| `SharedModuleControlClaims.mouseButtons` | `core/control.rs` | n/a |

## Native route

None.

## Original names

- `Hold to click` field: `holdToClick`; `Trigger mode`: `triggerMode`; `CPS`: `cps` (RandomValue); `Break blocks*`: `breakBlocks`, `breakBlocksDelay`, `breakBlocksWhitelist`, `blockBreakItems`.
- `blocked`/`computeBlocked`: recovered names.
- `LeftClicker.shouldAllowClick`: returns "may click (not mining)".
- `MappedClasses.Ft`: unresolved screen class (probably the generic container/inventory screen base); treat as "any container screen is open".
- `playerController.N()`: block reach distance (`PlayerControllerMP.N`, float).
- `GuiComponent.setLegacyComponentState` / `ClickEngine.clickStateMarker`: dead tamper-state, ignore.

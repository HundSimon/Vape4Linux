# RightClicker

Java: `module/combat/RightClicker.java` (extends `ClickerMod`); engine in `click/ClickEngine.java`
Category: combat
Wave: 2

The shared click engine, timing models and jitter are in `ClickerMod.md`. This file lists the right-button specifics.

## Values

Module id in profiles: `RightClicker`. Display order is the Java `addValue` order. `Hold to Click` is created but never passed to `addValue` (last row).

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `CPS` | none | random range (2 numbers) | 7 to 13 | allowed 1 to 20, format `#.#`, display with 0 fraction digits | always |
| `Start Delay` | none | number (ms) | 0 | min 0, max 1000, format `#.#` | always |
| `Randomization` | none | mode | `Extra+` | `Normal`, `Extra`, `Extra+` (indexes 0, 1, 2) | always |
| `Jitter` | none | bool | false | | always |
| `Use item whitelist` | none | bool | false | | always |
| `autoclicker-allowed-items` | none | item list | `blocks` (also matches the off hand) | allow-list | `Use item whitelist` on |
| `Hold to Click` | none | bool | true | note the capital C (the left clicker uses `Hold to click`) | not registered with `addValue` in the recovered code, so it is neither shown nor saved; the engine still reads its value, which stays true. Treat as constant true. |

Notes:
- The item list is built with `setIncludeOffhand(true)`.
- HUD suffix: `"<cps display>cps"`.

## Behaviour

The engine runs as in `ClickerMod.md` with `button = RIGHT`, plus:

- Start delay: `getStartDelayMillis()` returns `Start Delay`. The wait after the key goes down is `50 ms + Start Delay`.
- `shouldBlockClick(player)`: true when `SharedModuleControlClaims.rightClickUse.isClaimed()`. Some other module (for example a scaffold, an auto-block or an item-use module) owns right-click use; the right clicker must not click while it is claimed. The claim is not owned by this module.
- 1.12.2 branch of `shouldBlockClick` (skip when the main-hand item is usable but only the off hand is on the whitelist): dropped, 1.12.2 only.
- Activation (with `Hold to Click` constant true): `key.use` physically down. The cycle then presses and releases `key.use` at each delay.
- No attack deferral (that is left-only), no block breaking, no block-hit.
- The left clicker's blocked state does not exist here; the worker only consults `isClickCycleBlocked()` for LEFT.

## Effects on the game

- Presses `key.use` with `pressUseItem` and releases it after the hold phase. Vanilla then uses the held item (place a block, eat, throw, raise a shield). Because the engine sets `key.use` down, holding-type items (bow, food) are kept in use only for the hold time, so the whitelist usually restricts to `blocks`.
- Jitter: view rotation as in `ClickerMod.md`.
- Claims read: `rightClickUse` (`isClaimed`). Claims taken: none.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| Click scheduling, jitter | see `ClickerMod.md` | unconfirmed |
| `pressUseItem` / `releaseUseItem` | `ClientHost::click_mapping("key.use")` | unconfirmed |
| physical use-key state | `input_key` / `mouse_button_pre` tracking | unconfirmed |
| held item and off-hand item for the whitelist | host read of the player's main-hand and off-hand stacks | unconfirmed |
| `rightClickUse` claim | `core/control.rs` | n/a |

## Native route

None.

## Original names

- `Hold to Click`: `holdToClick`, assigned in the constructor but never added to the module's value list.
- `useItemWhitelist` is the item-limit toggle named `Use item whitelist`; `itemWhitelist` is the list.
- `isUsableItem`: `item.I(stack, player) > 0`, the item's max use duration; only used in the dropped 1.12.2 branch.

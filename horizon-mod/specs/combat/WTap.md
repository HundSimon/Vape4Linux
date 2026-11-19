# WTap

Java: `module/combat/WTap.java`
Category: combat
Wave: 2

Releases the forward key for a moment after you hit a player so sprint resets and the target takes full knockback. (The `wtap/` package belongs to HitSelect, see `HitSelect.md`.)

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Chance` | none | number (%) | 90 | 0 to 100, format `#`. "Chance of WTapping when hitting a target" | always |
| `Release delay` | none | number (ms) | 0 | 0 to 500, step 50, format `#`, 0 fraction digits. "Delay before releasing W key after hitting a target" | always |
| `Re-press delay` | none | number (ms) | 0 | 0 to 500, step 50, format `#`. "Delay before re-pressing W key after releasing it" | always |
| `Select hits` | none | bool | true | "Only WTap when the target is vulnerable" | always |

HUD suffix: the `Release delay` display value. `shouldTrigger()` is `Chance >= random(0..100)`.

## Behaviour

State: `releasePending`, `rePressPending`, `releaseTimer`, `rePressTimer` (ms since last reset).

### Intended behaviour (port this)

`EventPreAttack` (the local player is about to attack `target`):

```
if target is not a player: return
if releasePending || rePressPending: return
if SelectHits && target.hurtResistantTime > 14: return       // target is still in its damage-immunity window
if shouldTrigger(): releasePending = true; releaseTimer.reset(); handleRelease()
```

`EventPreTick`:

```
if a screen is open: return
if releasePending: handleRelease(); return
if rePressPending: handleRePress(); return
```

`handleRelease()`: if `releaseTimer.elapsed >= ReleaseDelay`: set the forward key (`key.up`, W) not pressed; `releasePending = false; rePressTimer.reset(); rePressPending = true`.

`handleRePress()`: if `rePressTimer.elapsed >= RePressDelay`: if the forward key is **physically** down (user still holding W) set `key.up` pressed again; `rePressPending = false`.

With both delays at 0 the release happens inside the attack event and the key is set down again on the next tick, i.e. the key is up for one tick.

### What the recovered Java actually does (open question)

Both handlers branch on `Packet.A()` (a static boolean in the wrapper, set true by the class's static initialiser and never cleared, so always true) and its negation `Packet.h()`. With the flag true:
- `onPreAttack` takes the `else` branch: any player target triggers the release at once, with **no** Chance, **no** Select hits and **no** pending check;
- `onTick` only calls `handleRePress()` (when no screen is open) and never `handleRelease()`, so a Release delay above 0 never finishes (the key stays up until the next hit). `handleRePress` also runs without `rePressPending`, so W is set down again as soon as the re-press delay since the last release has elapsed.

The "if/else" structure looks like an obfuscator opaque predicate, so the full-featured branches above are the likely intent; a literal port would ignore Chance and Select hits. The spec's target is the intended behaviour. If the recovered runtime behaviour has to be matched exactly, say so.

Dropped branches: none by version. The flag-dependent code paths are the only duplication.

## Effects on the game

- Sets `key.up` (forward) not pressed after an attack, then pressed again if W is still physically held. Vanilla stops sprinting when forward input is lost.
- No rotation, no packets, no claims. Takes the forward key without a claim (it conflicts with other modules that drive forward movement; `core/control.rs` should treat it as a transient override of the movement keys).

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreAttack` | `client_attack_target` (fires with the target before the client attacks) | unconfirmed |
| `EventPreTick` | `client_tick_pre` | unconfirmed |
| release of W | `ClientHost::set_mapping_down("key.up", false)`, or clear the forward input in `movement_input` | unconfirmed |
| re-press of W | `set_mapping_down("key.up", true)` only when the physical key is down (`input_key`/`key_mapping_pre` track the physical state) | unconfirmed |
| target hurt-resistance and class | host reads | unconfirmed |

## Native route

None.

## Original names

- `KeyBinding forwardKey = gameSettings().Y()`: the forward key (`key.up`). `setPressed(bool)` sets the logical state; `ClientSettings.isPhysicalKeyDown` reads the physical state.
- `MappedClasses.lG`: player class. `Entity.V$src$I$fk0dv5()`: `hurtResistantTime`.
- `Packet.A()` / `Packet.h()`: hard-wired boolean flag pair, see above.

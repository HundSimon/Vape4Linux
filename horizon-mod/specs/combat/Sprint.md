# Sprint

Java: `module/combat/Sprint.java`
Category: combat
Wave: 2

"Sets your sprinting to true." Holds the sprint key every tick.

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Cancel Invis` | none | bool | false | "Does not sprint when you are invisible. Useful to prevent sprint particles." | always |

## Behaviour

On each `EventPreEntityUpdate` (the local player's pre-update, once per client tick):

```
if a screen is open: return
if SharedModuleControlClaims.movementInput.isLocked(): return          // another module owns movement input
if CancelInvis && player has the Invisibility effect && !abilities.<flag H>: return
sprintKey = key.sprint
shouldStart = !Scaffold.isActivelyScaffolding() && !player.<flag B> && !player.<flag r>
if !sprintKey.isDown() && shouldStart: set sprintKey down (logical key state)
```

Scaffold is a separate module; if it is not ported, treat `isActivelyScaffolding` as false.

Unresolved flags (non-blocking, pick the vanilla-safe reading): `Entity.B$src$Z$f90iek()` and `Entity.r()` are two boolean player states; the recovered code gives no name. By the vanilla sprint rules they are most likely "is sneaking" and "is using an item" / "has horizontal collision". `ModelPlayer.H()` (called on the player-abilities object, whose `isCreativeMode()` neighbour is a known name) is another unnamed boolean, likely `isFlying`. Port suggestion: skip the key press while the player is sneaking; implement the other two flags once resolved by a `hooks`/mapping check.

`onDisable`: set `key.sprint` not down.

Vanilla decides whether the player actually sprints (forward input, enough food, not blind, not using an item). The module only keeps the key state down. Vanilla clears key states when a screen opens, which is why the module re-asserts each tick.

## Effects on the game

- Holds `key.sprint` down while enabled (and not blocked). No rotation, no packets.
- Claims: reads `movementInput` (`isLocked`). Takes none.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreEntityUpdate` | `client_tick_pre` while a local player exists (or `entity_tick_pre` for the local player) | unconfirmed |
| set sprint key state | `ClientHost::set_mapping_down("key.sprint", true)`; or set the sprint flag of `movement_input` | unconfirmed |
| `EventSetSprinting` | guide: the sprint flag of `movement_input`, `player_sprint` | unconfirmed (verify the side of `player_sprint`) |
| invisibility effect, abilities | host reads | unconfirmed |

## Native route

None.

## Original names

- `Minecraft.gameSettings().r()`: sprint key (`key.sprint`). `PotionRegistry.R`: Invisibility. `getModManager().getMod(Scaffold.class)`: Scaffold module.
- `Entity.B$src$Z$f90iek()`, `Entity.r()`, `ModelPlayer.H()`: unresolved booleans, see above.
- `MODULE_ID` (-2755412642150416500) is the numeric module id, not needed for profiles.

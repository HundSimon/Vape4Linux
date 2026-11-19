# NoJumpDelay

Java: `module/render/hud/NoHurtDelayHudModule.java` (class name is a misnomer)
Category: render (Game group)
Wave: 2

## Values

None. Module name `NoJumpDelay`; description "Removes the delay between jumps when hitting a block above you".

## Behaviour

Every player tick (`EventPrePlayerTick`): set the player's jump cooldown (`jumpTicks`, `L(int)`) to 0.

## Effects on the game

Writes the local player's jump delay field to 0 each tick. No packets.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPrePlayerTick` | `client_tick_pre` while a local player exists | unconfirmed |
| jump delay write | `ClientHost` player field setter, probably missing | unconfirmed |

## Native route

Likely: the field is private; a mixin on the jump-delay decrement/check, or hold the jump key via `movement_input`.

## Original names

`player.L(0)` = set `jumpTicks` (legacy name `jumpTicks`).

# Time Changer

Java: `module/render/hud/TimeChangerHudModule.java`
Category: render (Game group)
Wave: 1

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Time` | none | number | 12 | 0..24, step 1, unit "hours", format `#` | always |

Module name `Time Changer`; description "Sets the in-game world time".

## Behaviour

Each render tick (`EventPreRenderTick`, world present; on 1.8.9 this path is skipped):
```
h = Time - 6; if h < 0: h += 24
ticks = round(h * 1000)
level.game_time = ticks; level.day_time = ticks          // client-side level info only
```
So `Time = 6` is 0 ticks (sunrise) and `Time = 12` is 6000 (noon), `Time = 0` is 18000.
The `EventWorldTime` / tick path (`overriddenWorldTime`) is the 1.8.9 branch only and is dropped.

## Effects on the game

Overwrites the client's level time every frame (server time packets are overridden visually). No packets.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreRenderTick` | render-start / `client_tick_pre` | unconfirmed |
| set day time | `ClientHost` level time setter | unconfirmed |

## Native route

Unknown; check whether `ClientHost` can write the client level clock. If not, a mixin on the level day-time read.

## Original names

`worldClient.i(time)` (old API) / `getWorldInfo().setGameTime/setDayTime` (1.16+).

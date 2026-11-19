# Weather

Java: `module/render/hud/WeatherChangerHudModule.java`
Category: render (Game group)
Wave: 1

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Weather` | none | mode | `Clear` | `Clear`, `Raining` | always |

Module name `Weather`; description "Change the weather".

## Behaviour

On enable (world present): save `rain_level`, `old_rain_level`, `thunder_level`, `old_thunder_level` (the four client-level weather fields).

Each render tick with a world:
- `Clear`: `rain_level = old_rain_level = 0`, `thunder_level = old_thunder_level = 0`.
- `Raining`: `rain_level = 1`, `old_rain_level = 1` (thunder untouched).

On disable (world present): write the four saved values back.

## Effects on the game

Client-side visual only.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreRenderTick` | render-start / `client_tick_pre` | unconfirmed |
| rain/thunder level setters | `ClientHost` level weather setters | unconfirmed |

## Native route

Unknown; if no setter exists, a mixin on the level's rain/thunder gradient getters.

## Original names

`WorldClient.T/o/f/g` = set rain, prev rain, set thunder, prev thunder; `n/N/y/V` the getters.

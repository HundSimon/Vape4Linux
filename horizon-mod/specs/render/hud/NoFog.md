# Clear Water

Java: `module/render/hud/NoFogHudModule.java`
Category: render (Game group)
Wave: 1

## Values

None. Module name `Clear Water`; description "Makes water clear when under water".

## Behaviour

On `EventFogDensity`: if a player exists and the player is in water (`isInWater`, mapped `h$src$Z`), cancel the vanilla fog and set density `0.01` (1.16.5+).

## Effects on the game

Replaces underwater fog distance.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventFogDensity` | `render_fog` (set fog end/density), `compute_fog_color` | unconfirmed |

## Native route

None expected.

## Original names

`h$src$Z$ftwoya` = player `isInWater`.

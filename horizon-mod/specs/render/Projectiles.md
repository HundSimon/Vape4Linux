# Projectiles

Java: `module/render/proj/Projectiles.java`, `Projectile.java`, `IProjectile.java`, `ArrowProjectile.java`, `PotionProjectile.java`, `EnderPearlProjectileBridge.java`
Category: render
Wave: 1

Shared with Indicators and Trajectories (projectile kinds and sizes: see [Indicators.md](Indicators.md)).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Show Arrows` | none | boolean | `true` | | always |
| `Show Pearls` | none | boolean | `true` | | always |
| `Show Potions` | none | boolean | `false` | | always |
| `Show Eggs` | none | boolean | `false` | | always |
| `Show Snowballs` | none | boolean | `false` | | always |

Module name `Projectiles`, colour `-16535661` = `0xFF03AF93`. Description "Shows projectile trajectories while in air".

## Behaviour

Each `EventPreTick`: clear the vertex lists; for every entity that is a thrown projectile (base class `lv`) with an enabled kind (stuck/in-ground and stationary-in-xz entities excluded), simulate its path from its current position and velocity and store a polyline in the kind's colour:

```
points = [pos]
loop:
    box = (pos.x ± r, pos.y .. pos.y + h, pos.z ± r)        // r, h per kind (arrow 0.25 x 0.5, others 0.125 x 0.25)
    hit = block raycast(pos, pos + motion, ignore_no_collision = arrow)
    if hit: end = hit.pos
    nearest entity (other than the local player, living, collidable) whose box grown 0.3 meets the segment -> hit
    pos.x += motion.x; pos.z += motion.z; pos.y += motion.y
    stop if hit (collision, type != miss) or pos.y < -128
    drag = in water ? 0.8 : 0.99; motion *= drag; motion.y -= 0.05
    points.push(pos + motion)
```
(The Java adds `motion` once more as a look-ahead vertex; keep that to match.) At most the number of loaded projectiles; no step limit besides `y < -128` and a collision.

`EventRender3D`: draw each polyline as a line strip, width 1.5, colour = kind colour (pearl purple etc.), depth test off, blend on. Skip if there are fewer than two vertices.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreTick` | `client_tick_pre` | unconfirmed |
| `EventRender3D` | `render_level_stage` + `WorldLine` | unconfirmed |
| block raycast, entity query | `ClientHost` | unconfirmed |

## Native route

None.

## Original names

`world.S()` = list of loaded entities in `onTick`, `world.z()` the same elsewhere; `drawLegacyVertices` = GL vertex arrays (dropped), `drawBufferedSegments` = the 26.x line drawing.

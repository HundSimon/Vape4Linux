# Trajectories

Java: `module/render/Trajectories.java`, `module/render/trajectories/*.java`, uses `module/render/proj/*`
Category: render
Wave: 1

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Aiming Color` | none | colour | (255, 255, 255) | RGBA | always |
| `Trajectory Color` | none | colour | (255, 0, 0, 255) | RGBA | always |
| `Target Color` | none | colour | (0, 0, 255, 255) | RGBA | always |
| `Ghost Bow Charge` | none | boolean | `false` | "Draws a ghost trajectory of a fully charged shot when not pulling back bow" | always |

Module name `Trajectories`, colour `-16535661` = `0xFF03AF93`. Description "Shows a path of where your projectile will land. Target Color will only be used on the cross if there is an entity intersecting it".

## Behaviour

On `EventRender3D`, if a local player and world exist:

1. Projectile choice from the held stack (26.x: check main hand then off hand, first stack with a known item): bow (`Vl`) -> arrow, crossbow (`YA`) -> arrow, snowball (`Vb`), ender pearl (`ZH`), egg (`YH`), potion (`o`) -> `potion`. Arrows use `WideArrowProjectile` (radius 0.5, height 0.5), others as in [Indicators.md](Indicators.md) kinds.
2. Gating:
   - crossbow: needs a loaded crossbow (`isCharged`) unless `Ghost Bow Charge`; uses full power;
   - bow: draws only while the use-item counter `> 0` (bow being drawn) unless `Ghost Bow Charge`;
   - throwables and potions: always draw.
   `useTicks = 40` by default; when a bow is drawn or a crossbow is charged, `useTicks = player.useItemCount`. 
   `charge_ticks = 72000 - useTicks; power = charge_ticks / 20; power = (power*power + power*2)/3; if power < 0.1 return; power = min(power, 1)`.
   (As coded the formula yields 1 immediately for any bow draw with `useItemCount` from a 72000 counter; keep it, then clamp. Open question: confirm in game that the value is the remaining-use counter, in which case the charge is `(72000 - remaining) / 20` ticks.)
3. Start position and velocity (`pitch`, `yaw` in radians from the player's rotation, not the silent rotation):
   ```
   speed = bow ? 1.0 : 0.4                       // direction scale before normalisation
   eye_y = player.eyeHeight
   26.x (>= 1.21.4): start = camera_pos (x, y + eye_y + (-1.6), z);   // verticalOffset -1.6 is applied for >= 1.16.5
   older:           start = (x - cos(yaw)*0.16, y + eye_y - 0.1 + (-1.6), z - sin(yaw)*0.16)
   motion = (-sin(yaw)*cos(pitch), -sin(pitch), cos(yaw)*cos(pitch)) * speed
   normalise motion to unit length, then scale by (bow ? power * 2 : 1) * 1.5
   ```
   Open question: with `-1.6` and the camera position being the eye position, confirm the start height in game; the 1.21.4+ branch uses the camera (eye) position so the extra `-1.6` looks wrong; the Java wraps it as `RenderManager.getInterpolatedRenderPosY() + player.X()`, where `player.X()` may be eye height minus 1.6 offset or the player's eye offset. Compare with a screenshot.
4. Simulation, each step:
   ```
   hit = block raycast(pos, pos + motion; include liquids=false; ignore_no_collision = bow)
   if hit.type != miss: collided; end = hit.pos
   half = radius / 2; box = (pos.x ± half, pos.y .. pos.y + height, pos.z ± half)
   for entity in entities within box grown by motion and 1.0 (excluding the local player):
       26.x: must be living (`zm`), not `uz`, not the local player
       eb = entity.hitbox grown 0.3; ehit = eb.intercept(start, end); nearest hit wins; mark collided; entity_hit = true
   pos += motion
   motion *= 0.99; motion.y -= (bow or potion) ? 0.05 : 0.03
   record segment from the previous recorded point (the first point is skipped: the first step records the start only)
   stop when collided, or pos.y < -128
   ```
5. Colour: the line is `Trajectory Color` if the previous frame's trajectory hit an entity, otherwise `Aiming Color`; `entityHitLastFrame` is reset every frame.
6. Draw all segments with width 1.5, depth test off, blend on.
7. Impact marker at the last position (translate): if the hit is a block, rotate so the cross lies on the hit face: side with axis Y (index 0,1) none, sides 2 and 3 (north/south) rotate 90 deg about X, sides 4 and 5 (west/east) rotate 90 deg about Z. For entity hits find the nearest of the three face distances of the 0.3-grown hitbox: X face -> rotate 90 about Z, Z face -> 90 about X, Y face -> none. Marker colour: `Target Color` if an entity was hit, else `Aiming Color`. Marker is a 3D cross: six half-lines of length 0.25 along +-X and +-Z, line width 1, in the XZ plane (before rotation).

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` | `render_level_stage` + `WorldDrawContext::lines` | unconfirmed |
| held stack, use-item count, crossbow charged | `ClientHost` player queries | unconfirmed |
| block raycast, entity queries | `ClientHost` | unconfirmed |

## Native route

None expected (needs block raycast and depth-less line drawing).

## Original names

`TrajectoriesProjectileRenderState` = one line segment (start, end, width, optional colour); `WideArrowProjectile` = arrow with radius 0.5; `player.j$src$I` = use-item count; `TrajectoriesItemBridge.isCharged` = crossbow charged; `RenderUtils.w(color)` = set draw colour; `hit.getSideHit().Y()` = facing index.

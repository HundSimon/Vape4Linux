# NoHurtCam

Java: `module/render/hud/NoHurtCameraHudModule.java`
Category: render (Game group)
Wave: 1

## Values

None. Module name `NoHurtCam`; description "Disables the hurt camera shaking effect".

## Behaviour

`EventPreRenderTick`: if the player's `hurtTime > 0`, remember it in `saved_hurt_time` and set `hurtTime = 0` for the render.
`EventPostRenderTick`: if `saved_hurt_time > 0`, write it back and clear it. Net: camera shake is skipped, the red tint
(which uses hurt state elsewhere) is unaffected only if it reads the restored value.

## Effects on the game

Temporarily zeroes `hurtTime` during the render step only.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreRenderTick` / `EventPostRenderTick` | render-start and render-end hooks (not in the guide table) | unconfirmed |
| hurt tilt | `camera_pose` (undo the tilt) | unconfirmed |

## Native route

Possibly: if `camera_pose` includes the hurt roll, subtract it there instead; otherwise mixin on the hurt-camera bob.

## Original names

`c$src$I$15a9iwo` = `hurtTime`; `I(int)` setter.

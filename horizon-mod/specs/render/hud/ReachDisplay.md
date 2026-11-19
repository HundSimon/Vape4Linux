# Reach Display

Java: `module/render/hud/ReachDisplayHudModule.java`, frame `ReachDisplayHudFrame.java`
Category: render (HUD group)
Wave: 2

Common rules: [_shared.md](_shared.md).

## Values

Only `Render background`. Module name `Reach Display`, frame id `ReachDisplayFrame`, size `50 x 20`. Description "Shows how far away your last attack was".

## Behaviour

State: `lastReach: f32`, `lastAttackTime`.

On `EventPostAttack` (target is a living entity and not the local player, and a crosshair ray result exists with an entity):
```
reach = playerController.block_reach (the interaction range, `N()`)
eye = player eye pos (partial 1.0); look = look vector, using the silent-aim yaw/pitch if RotationManager has an adaptive controller (rotation is temporarily swapped, then restored)
end = eye + look * reach
box = target.bounding_box expanded by target.collision_border (`entity.b()`)
hit = box.intercept(eye, end); if none: return
lastReach = distance(eye, hit); lastAttackTime = now
```
`getLastReach()`: if `now - lastAttackTime >= 5000 ms` reset `lastReach = 0`, `lastAttackTime = 0`; return it.

Frame text: `format("0.00", lastReach) + " blocks"` (`"0.00 blocks"` when 0), font 1.0 bold at `(x + 5, y + 5.5)`, foreground colour.

## Effects on the game

None (the rotation swap is restored in the same call).

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| `EventPostAttack` | `client_attack_target` (observe) or `interaction_key_mapping_triggered` for `key.attack` | unconfirmed |
| eye pos, look vector, entity box | `ClientHost` queries | unconfirmed |

## Native route

None. Open question: whether `client_attack_target` fires after the swing with the target known.

## Original names

`Minecraft.p$src$...RayTraceResult` = crosshair target; `playerController.N()` = reach distance; `RotationManager.getManagedYaw/Pitch` = silent rotation.

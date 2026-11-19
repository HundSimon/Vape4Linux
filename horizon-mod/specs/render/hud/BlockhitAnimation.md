# Blockhit Animation

Java: `module/render/hud/BlockhitAnimationHudModule.java`
Category: render (Game group)
Wave: 3 (needs to replace first-person item rendering; see Native route)

Shared HUD notes: [_shared.md](_shared.md). This module has no frame.

## Values

None. Module name `Blockhit Animation`; description "Shows 1.7 style blockhit animation constantly when blockhitting".

## Behaviour

Shows the old 1.7 sword-blocking pose while the player holds a sword and holds use-item, including while swinging.

State: `renderBlockhit: bool`, `blockhitTimer`.

Every client tick (`EventPreTick`):

```
holding_sword = no screen open && main-hand item is a sword (ItemStackScoreUtil.h(item))
if holding_sword && use_item_button_down:
    if player.swinging && player.swing_progress_int > 0:   // mapped o$src$Z / j$src$I
        blockhitTimer.reset()
    if !blockhitTimer.elapsed(200 ms):
        renderBlockhit = true; return
renderBlockhit = shouldRenderBlockhit()
```

`shouldRenderBlockhit()`:

```
if no player: false
hit = RotationManager.extendedReachRayTrace
if hit exists && hit.type == BLOCK: false       // never while aiming at a block
if holding_sword:
    if player.swinging && swing_progress_int > 0: blockhitTimer.reset()
    return !blockhitTimer.elapsed(200 ms)
false
```

So the pose shows while use-item is held, or for 200 ms after the last swing while holding a sword and not looking at a block.

On `EventRenderItemInFirstPerson` (cancellable): if `renderBlockhit`, draw the held item with the transform below and
cancel vanilla's draw.

Transform, in order (OpenGL-style, each op multiplies the current matrix; `equip` = `1 - (prevEquipProgress + (equipProgress - prevEquipProgress) * pt)`, `swing` = `player.getSwingProgress(pt)`):

```
view: rotate_x(lerp(prevPitch, pitch, pt)); rotate_y(lerp(prevYaw, yaw, pt)); lighting on
camera lag: rotate_x((pitch - lerp(renderArmPitch..., pt)) * 0.1); rotate_y((yaw - lerp(renderArmYaw..., pt)) * 0.1)
push
  translate(0.56, -0.52, -0.71999997)
  translate(0, equip * -0.6, 0)
  rotate_y(45)
  s1 = sin(swing * swing * PI); s2 = sin(sqrt(swing) * PI)
  rotate_y(s1 * -20); rotate_z(s2 * -20); rotate_x(s2 * -80)
  scale(0.4)
  // blocking pose
  translate(-0.5, 0.2, 0)
  rotate_y(30); rotate_x(-80); rotate_y(60)
  render held item (first-person transform type)
pop
```

The "camera lag" step uses the player's `renderArmPitch/renderArmYaw` fields (mapped `n$src$F`/`t$src$F`,
`x$src$F`/`q$src$F`) which vanilla 1.8 interpolates for the arm sway.

Version branches dropped: the transform is the 1.8.9 legacy-GL code. On 26.x the first-person item render goes through the
pose stack; the numbers above are still the target, the matrix calls become `PoseStack` translate/rotate/scale.
`RenderHelper.e()/s()` lighting toggles are unnecessary.

## Effects on the game

Cancels vanilla first-person item rendering while `renderBlockhit`. No input, no packets. It does not make the player
block; it is a visual only.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreTick` | `client_tick_pre` | unconfirmed |
| use-item button down | `ClientHost` key-mapping state for `key.use` | unconfirmed |
| `EventRenderItemInFirstPerson` (cancel + custom pose) | no hook in the guide table | unconfirmed |
| Extended reach ray trace (`RotationManager`) | crosshair target from `ClientHost` | unconfirmed |

## Native route

Likely needed: a mixin on the first-person item render function (hand/item renderer, `renderArmWithItem` equivalent) to
substitute the pose for a sword when `renderBlockhit`. Open question: the guide lists no hook for first-person item
rendering; check `hooks` for `render_hand` or similar before deciding.

## Original names

`o$src$Z$1iprrmi` = player `isSwingInProgress`; `j$src$I$1in0s92` = `swingProgressInt`; `ItemRenderer.e/R` = previous and
current equip progress; `ItemStackScoreUtil.h` = "is sword"; `GlStateManager.d(angle, x, y, z)` = rotate.

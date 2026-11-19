# Freecam

Java: `module/render/Freecam.java`, `module/render/freecam/` (`FreecamController`, `FreecamModernController`, `FreecamLegacyController`, `FreecamPlayerBridge`, `FreecamMovementInputBridge`)
Category: world (the class registers `Category.WORLD` although it sits in `module/render`)
Wave: 2 (camera override through `camera_pose` / `set_camera_entity`; movement input and key suppression through `movement_input`, `key_mapping_pre`)

Shared helpers: [_shared.md](_shared.md) section 1 (ids). Shared control claim: `SharedModuleControlClaims.rotation` (priority 100 for Freecam), implemented in the foundation crate.

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Speed` | none | number | 3.0 | 1.0..5.0 step 0.1, format `#.#` ("Horizontal speed multiplier") | always |
| `Vertical Speed` | none | number | 3.0 | 1.0..5.0 step 0.1 ("Vertical speed multiplier") | always |
| `Spawn Fake` | none | bool | true | "Spawns an entity on where your player is server-sided. Using this will allow for simulated physics." | always |
| `Spawn Fake-Move Fake` | none | bool | false | "Move your fake entity with your arrow keys." | Spawn Fake on |
| `Allow Interacting` | none | bool | true | only registered for versions < 1.21.11, so NOT present on 26.x | n/a |

Registration order: Speed, Vertical Speed, Spawn Fake, Move Fake.

## Behaviour (26.x: `FreecamModernController`, chosen because version >= 1.21.11)

### Enable / disable

- `onEnable`: `initializationPending = true`; acquire the rotation claim (priority 100); register the controller listeners; controller `onEnable`: `active = false`, then `captureState()`.
- `setEnabled(false)` does not disable immediately; it sets `disableRequested = true`. The disable is completed in the next `EventPreTick`
  (`restorePlayerView`, remove fake player, `completeDisable()` which disables the module for real, releases the rotation claim).
- Automatic disable: at the start of each `EventPreTick`, if there is no world or player, or `player.health <= 0`, call `setEnabled(false)` (processed in the same tick).
- `onDisable` (controller): restore view bobbing, restore the player's rotation, remove the fake, `active = false`.

### `captureState()` (on enable, and again whenever `initializationPending || !active` at tick start)

```
savedYaw = player.yaw; savedPitch = player.pitch; savedPrevYaw = player.yawO; savedPrevPitch = player.pitchO
bodyYaw = cameraYaw = savedYaw ; bodyPitch = cameraPitch = savedPitch
pos = (player.x, player.y + player.eyeHeight, player.z) ; prevPos = pos
lastMouse = current mouse position
active = true ; initializationPending = false
```

### Per client tick (`EventPreTick`)

```
(see disable handling above)
acquire rotation claim (re-assert)
if initializationPending or !active: captureState()
handleMovement()
updateFakePlayer()
applyMovementInput()
```

`handleMovement` (skip entirely if any screen is open; positions keep their value but `prevPos = pos` is stored first):
```
prevPos = pos
forward = (+1 if forward key physically down) + (-1 if back key down)
strafe  = (+1 if left key physically down) + (-1 if right key down)          // strafe +1 is left
vertical= (+1 if jump key down) + (-1 if sneak key down)
if forward or strafe nonzero:
    len = hypot(forward, strafe) ; forward /= len ; strafe /= len
    speed = Speed / 5.0 ; if sprint key down: speed *= 2          // blocks per tick; default 0.6 b/t
    a = radians(cameraYaw + 90)
    pos.x += (forward * cos(a) + strafe * sin(a)) * speed
    pos.z += (forward * sin(a) - strafe * cos(a)) * speed
if vertical != 0:
    speed = Vertical Speed / 5.0 * 0.42 ; if sprint key down: speed *= 2   // default 0.252 b/t
    pos.y += vertical * speed
```
"physically down" means the raw key state (`ClientSettings.isPhysicalKeyDown`, bypasses key mapping), because the movement key mappings are cancelled below.
No collision: the camera passes through blocks. No acceleration or friction.

`updateFakePlayer` (every tick):
```
if !Spawn Fake: remove fake, return
if fake exists but is dead/removed (id 0 or not in the world): drop it
if no fake: spawn one:
    profile = (random UUID, local player's name)           // looks like the player to others' name display? it is client-only
    fake = remote-player entity copying the local player's model/skin data (copyFrom player, keep inventory)
    fake.entityId = ClientSettings.reserveEntityId()      // reserved ids make ESP/NameTags/Tracers skip it (ctx.isSynthetic)
    fake.uuid = random; position/rotation = player's; body yaw / head yaw copied
    world.addEntity(fake.entityId, fake)
every tick copy from the REAL player to the fake: position, yaw/pitch, previous position and rotations, head yaw, body yaw, motion,
    onGround, swing progress/state (as in the Java list: x,y,z,yaw,pitch; prev x/y/z; yawHead; renderYawOffset; velocity)
```
The fake is the stand-in body the player sees while the camera flies. It is hidden by name features through the reserved-id rule.

`applyMovementInput` (called each tick, again from `EventPreLocalPlayerTick`, `EventPreLivingTravel` and `EventPostTick`):
```
forward = strafe = 0
if Spawn Fake and Move Fake and no screen open:
    arrow Up (VK 38) +1 forward, Down (40) -1, Left (37) +1 strafe, Right (39) -1
player.input.forwardImpulse = forward ; player.input.leftImpulse = strafe ; jumping = false ; sprinting = false
player.zza = forward ; player.xxa = strafe ; player.jumping = false
movementInput.cancelled = false
```
So while Freecam is on the real player stands still (movement keys have no effect) unless `Move Fake` drives it with the arrow keys, in which
case the real (server-side) body walks and the fake mirrors it. Sprint and jump are forced off.

`EventKeyBindingState` (key mapping pressed events): when active, any press of forward/back/left/right/jump/sneak/sprint mappings is cancelled
so vanilla does not move or sneak the player; `isPhysicalKeyDown` is used for camera movement instead.

### Per frame (camera)

```
EventPreRenderTick (if active):
    suppress view bobbing: only when active AND Spawn Fake AND Move Fake are on (isActiveAndEnabled): save options.viewBobbing once, set it false, call resetBobbingState; otherwise restore the saved value
    restorePlayerRotation()                      // body yaw/pitch back to bodyYaw/bodyPitch so the real rotation never changes
    if a screen is open: lastMouse = current mouse; return
    updateMouseLook()
EventPreEntityRendererMouseUpdate (before the game picks / updates the mouse):  applyCameraToPlayer()  (see below)
EventEntityRendererMouseUpdate:  updateRenderViewPosition(partial)
EventPostEntityRendererMouseUpdate, EventPostRenderTick: restorePlayerRotation() (and restore view bobbing)
```
`updateMouseLook` (reads raw mouse position deltas, ignores the game's own turning):
```
f = (options.mouseSensitivity * 0.6 + 0.2)^3 * 8
cameraYaw   += (mouseX - lastMouseX) * f * 0.15
cameraPitch += (mouseY - lastMouseY) * f * 0.15 ; cameraPitch = clamp(cameraPitch, -90, 90)
lastMouse = mouse
```
`updateRenderViewPosition(partial)`: camera position = `lerp(prevPos, pos, partial)`; set the active camera position to it (original `ActiveRenderInfo.setPosition`). Yaw/pitch of the
camera come from `cameraYaw/cameraPitch`, applied to the player entity just before the frame is built:
```
applyCameraToPlayer (unless a render-blocking claim is active): player.yaw = player.yawO = cameraYaw ; player.pitch = player.pitchO = cameraPitch
                    and save the render yaw/pitch once (rotationSaved) to restore them in restorePlayerRotation
```
This is also what makes block/entity picking and block placement use the freecam look direction (interaction origin remains the real player's eye).
`restorePlayerRotation` writes `bodyYaw/bodyPitch` (the values from enable time, never updated) into yaw/pitch/yawO/pitchO/ yawHead / body yaw so the packets the game sends carry the original rotation.
Rotation claim (`SharedModuleControlClaims.rotation`, priority 100): other modules that claim rotation (Killaura etc.) lose the claim while Freecam holds it, which prevents
their rotation changes while the camera is detached.

### Restoring on disable

`restorePlayerView`: write `savedYaw/savedPrevYaw` into yaw/yawO/head yaw/body yaw, `savedPitch/savedPrevPitch` into pitch/pitchO, restore the saved render yaw/pitch;
remove the fake player (release the reserved id, remove entity from the world); restore view bobbing.

### Dropped version branches

- `FreecamLegacyController` (< 1.21.11): moves a client-side fake `EntityOtherPlayerMP` that holds the real player's server-side state, copies fake back into the local player on disable
  (`restorePlayerFromFake`), simulates the fake with `PlayerSimulationUtil`, plus `Allow Interacting` packet filtering (`shouldCancelPacket`: use-entity and two more
  interaction packets). None of it is used on 26.x: the modern path keeps the local player in place and only moves the camera.
- `Allow Interacting` value (< 1.21.11), `MC_1_21_4.d()` input-record construction in `FreecamMovementInputBridge` (the modern input record is immutable; just set the player's input fields).

## Effects on the game

- Claims: rotation claim, priority 100 (`SharedModuleControlClaims.rotation`), held from enable to completed disable.
- Cancels the pressed state of the seven movement key mappings while active.
- Forces the local player's input to the arrow-key values or zero, sprint and jump off.
- Writes the local player's yaw/pitch each frame around the render, restoring the body values straight after; no packets are sent by the module itself.
- Adds one client-only entity (the fake) with a reserved id; removes it on disable.
- Temporarily sets the `viewBobbing` option to false (only with Spawn Fake and Move Fake on).

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreTick`, `EventPostTick` | `client_tick_pre`, `client_tick_post` | unconfirmed |
| `EventPreLocalPlayerTick`, `EventPreLivingTravel` | `client_tick_pre` while a local player exists; `movement_input` | unconfirmed |
| `EventKeyBindingState` | `key_mapping_pre` | unconfirmed |
| `EventPreRenderTick`, `EventPostRenderTick`, `EventEntityRendererMouseUpdate*` | `camera_pose` / `camera_read` (camera override) | unconfirmed |
| detached camera position and rotation | `camera_pose`, `ClientHost::set_camera_entity` (alternative: set the camera to the fake entity and move it) | unconfirmed |
| `isPhysicalKeyDown`, raw mouse position | host input state accessor | unconfirmed |
| fake player spawn / remove | host client entity add/remove | unconfirmed |
| player yaw/pitch write | `set_local_rotation` | unconfirmed |
| `options.viewBobbing` | host options write | unconfirmed |

## Native route

Possibly none. If `camera_pose` can override position and rotation, the player entity's rotation never needs touching (drop the per-frame yaw/pitch
write and restore, which exist only because the original has no clean camera hook), and block interaction origin stays at the real eye. Keep
the "interactions use the freecam look direction" behaviour only if that is wanted; otherwise interactions use the real look.

## Original names

`FreecamModernController` fields: `posX/Y/Z`, `prevPos*`, `cameraYaw/Pitch` (free look), `bodyYaw/Pitch` (real rotation snapshot), `saved*` (state to restore on disable),
`active`. `ActiveRenderInfo.g(Vec3)` = set camera position. `Minecraft.s().R()/b()` = raw mouse x / y. `Minecraft.gameSettings().Y()/s()/x$/g$/O()/d$/r()` = forward, back, left, right, jump,
sneak, sprint key mappings. `SharedModuleControlClaims.renderPass` = other module's "render blocked" claim. `FreecamPlayerBridge` = cloak position accessors
(unused on 26.x except `resetBobbingState`). `FreecamMovementInputBridge` = wrapper over the player input record.

## Open questions

- Which of 26.3's camera hooks lets the mod move the camera without touching the player entity (`camera_pose` vs `set_camera_entity`)?

# Freelook

Java: `module/render/hud/FreeLookHudModule.java`
Category: render (Game group)
Wave: 3

Common rules: [_shared.md](_shared.md). No frame.

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Activate Freelook` | none | mode | `Hold` | `Hold`, `Toggle` | always |
| `Starting Position` | none | mode | `Forward` | `Forward`, `Backward` | always |
| `Use Custom Sensitivity` | none | boolean | `false` | | always |
| `Sensitivity` | none | number | 0.5 | 0.001..1.0, format `#.#` | `Use Custom Sensitivity` on |
| `Perspective` | none | mode | `3rd Person` | `3rd Person`, `1st Person` | never: not passed to `addValue`, so it is not shown or saved; behaves as a constant `3rd Person` |

Module name `Freelook`; description "Freely rotates your perspective". The module shows a keybind setting (`setShowKeybindSetting(true)`); it has no default key.

## Behaviour

Camera rotates independently of the player's real rotation while the bind is active. Names in the Java are swapped
(variables named "pitch" hold yaw and the reverse); this spec uses real meaning. Call `orig_yaw`, `orig_pitch` the player's rotation when freelook started.

Activation:
- `Hold`: every post tick (no screen, player exists) `enabled = bind.areBoundInputsDown()`.
- `Toggle`: `onBindActivated` (ignored if module off or a screen is open) toggles `enabled` on the next post tick.
- On leaving enabled: `active = false`; if a perspective was saved restore it (`saved_perspective`), clear it, then `restorePlayerView()`.

Per render tick (`EventPreRenderTick`, with `enabled`):
```
if !active:                      // first frame
    orig_yaw = player.yaw; orig_pitch = player.pitch; saved_perspective = options.perspective
    yaw_off = (Forward ? 0 : 180); pitch_off = 0; dx = dy = 0
    cam_yaw = orig_yaw; cam_pitch = orig_pitch; saved_yaw = orig_yaw; saved_pitch = orig_pitch
    active = true; return
perspective = (1st Person ? 0 : 1);  set if different       // 0 first person, 1 third person back
if a screen is open: yaw_off = pitch_off = 0; dx = dy = 0
(dx, dy) = (last_cursor_x - cursor_x, last_cursor_y - cursor_y);  last = cursor     // 1.16.5+ path; cursor in GLFW pixels
sens = custom ? Sensitivity : options.mouseSensitivity * 0.6 * 0.2 * 8     // note: options value is 0..1
d_yaw = dx * sens * 0.15; d_pitch = dy * sens * 0.15
cam_yaw   = d_yaw - yaw_off + orig_yaw
cam_pitch = clamp(d_pitch - pitch_off + orig_pitch, -90, 90)
yaw_off  += d_yaw
pitch_off = clamp(pitch_off + d_pitch, -(90 - orig_pitch), 90 + orig_pitch)
```
`last_cursor` is also reset to the current cursor when the bind is activated (so the first delta is zero). Open question: `pitch_off` clamp bounds use `orig_pitch` as recovered; verify in game that the result is a smooth orbit. If it jitters, simplify to `cam = orig - accumulated_offset`.

Applying the rotation: the camera uses `cam_yaw/cam_pitch` (also written to previous-rotation fields) during the world pass, entity render of the local player and mouse update; everything else (movement, attacks, packets) sees `saved_yaw/saved_pitch` = original rotation. Vape does this by writing entity rotation at `EventPreRenderWorldPass`/`EventRenderPlayerPre` and putting the saved rotation back at `EventPostRenderWorldPass`/`EventRenderPlayerPost`/`EventPostRenderTick` (lowest priority). Skipped while Silent-aim third-person aim view is on (`thirdPersonAimView` with an adaptive rotation controller) and while another module has claimed the render pass (`SharedModuleControlClaims.renderPass.isRenderBlocked()`).

## Effects on the game

Sets the third-person perspective option (first/third back) and restores it. Does not send rotation packets.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPostTick`, bind | `client_tick_post`, `input_key` | unconfirmed |
| `EventPreRenderTick`, `EventPostRenderTick` | `client_tick_pre`/render-start hook | unconfirmed |
| render rotation override | `camera_pose`, `camera_read`, `compute_fov` | unconfirmed |
| perspective | `ClientHost` camera-type setter | unconfirmed |

## Native route

None expected: `camera_pose` can rotate the camera while the entity keeps its rotation. Needs a check that `camera_pose` also rotates the local player model in third person (then use `render_player_pre`).

## Original names

`renderPitch/renderYaw` (really yaw/pitch of camera), `originalPitch/originalYaw` (really orig yaw/pitch), `EventPreEntityRendererMouseUpdate` (mouse-update step of `EntityRenderer`), `gameSettings.x()/I()` = get/set perspective, `Minecraft.s()` = mouse helper (`R/b` cursor x/y, `d/z` legacy deltas).

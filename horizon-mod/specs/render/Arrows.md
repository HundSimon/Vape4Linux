# Arrows

Java: `module/render/Arrows.java`
Category: render
Wave: 1

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Color` | none | colour | (255, 0, 0) | RGBA | always |
| `Radius Scale` | none | number | 0.5 | 0..1, step 0.05, format `#.##`, unit `x` | always |
| `Show Distance` | none | boolean | `false` | "Renders the distance next to the arrow." | always |
| `Scale Opacity` | none | boolean | `false` | "Lowers the opacity the farther they are." | always |

Module name `Arrows`, colour `(int)6320396365828000318` = `0x00D90A3E`. Description "Draws arrows on screen when entities are out of your field of view."

## Behaviour

Tracked entities (`shouldTrack`): players that are not the local player, not bots (AntiBot `isBot`), not teammates (`isTeammate`) and not friends; skipped while rendering offscreen.

`EventRender3D` (once per frame): clear the map; for each tracked entity compute the camera-relative interpolated position
`p = lerp(prev, cur, partial) - camera` and project it to the screen: `projected = project(p)` gives `[x, y, depth]` in framebuffer pixels, y from the bottom, `depth < 1` in front of the camera, `> 1` behind.

`EventRender2D` (same frame, after): for each entry
```
sx = projected.x;   sy = fb_height - projected.y
if projected.depth < 1 && on_screen(sx/2, sy/2): skip          // on_screen: 0 < x < fb_w/2 and 0 < y < fb_h/2  (half-res units)
cx = fb_w/4, cy = fb_h/4                                      // screen centre in half-res units (GUI scale 2 units)
angle = degrees(atan2(sy/2 - cy, sx/2 - cx)) + (depth > 1 ? 180 : 0)
rx = cx * RadiusScale, ry = cy * RadiusScale
ox = sqrt(1 / (1/rx^2 + tan(angle)^2 / ry^2))                  // point on ellipse at that angle
oy = tan(angle) * ox
w = wrap180(angle + 90)
if w < 0: ox = -ox; if w > -180: oy = -oy
dist = player.distanceTo(entity)
alpha_step = min(255, int(dist * 1.5))
if Show Distance && alpha_step < 255:
    text = int(dist) + "m"; drawn at (ox + cx, oy + cy), scaled 0.5, centred horizontally, white, alpha = 255 - (Scale Opacity ? alpha_step : 0), with shadow
arrow: at (ox + cx, oy + cy), rotate (angle - 90), scale (0.375, 0.5), sprite "exo" drawn at (-16, 0) size 1.0
    colour = Color value rgb; alpha = Scale Opacity ? 255 - alpha_step : Color alpha;  drawn with shadow
```
Port in true GUI units: replace `fb/4` by `gui_size/2` and keep the arithmetic in GUI units (the Java works in GUI scale 2 units because it divides framebuffer sizes by 2 and 4). The sprite `exo` is a triangular arrow (size unknown, about 32 px wide at scale 1; open question: read `src/main/resources/resources/textures/exo.*`).

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` projection | `ClientHost::project` (no 3D stage needed in 26.x; project during the 2D layer) | unconfirmed |
| `EventRender2D` | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| entity list, teams/friends | `ClientHost` entity queries + own AntiBot/friend registries | unconfirmed |

## Native route

None.

## Original names

`projectedPositions` = screen positions; `RenderUtil.W(x,y,z)` = world to screen projection returning `[x, y, depth]`; `ImageRenderer.drawResWithShadow(color, x, y, "exo", scale, false)`.

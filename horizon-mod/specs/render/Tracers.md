# Tracers

Java: `module/render/Tracers.java` (no sibling package; uses `module/render/entity/RenderEntityContext*`)
Category: render
Wave: 1

Shared helpers: [_shared.md](_shared.md).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Invisibles` | none | bool | false | | always |
| `Color by distance` | none | bool | false | | always |
| `Highlight if focusing` | none | bool | false | description: "If another player is looking at you their tracer will be highlighted" | always |
| `Render Players` | none | bool | true | | always |
| `Render Players-Enemy Only` | none | bool | false | | Render Players on |
| `Render Players-Distance Check` | none | bool | false | | Render Players on |
| `Render Players-Distance Check-Player Distance` | none | range | min 32, max 256 (allowed 0..256) | format `#`, JSON keys `minimum`/`maximum` | Render Players and Distance Check on |
| `Render Players-Player Color` | none | color | rgb(0,150,255) alpha 255 | | Render Players on |
| `Render Animals` | none | bool | false | | always |
| `Render Animals-Distance Check` | none | bool | false | | Render Animals on |
| `Render Animals-Distance Check-Animal Distance` | none | range | min 32, max 256 (allowed 0..256) | | Render Animals and Distance Check on |
| `Render Animals-Animal Color` | none | color | rgb(255,255,255) alpha 255 | | Render Animals on |
| `Render Mobs` | none | bool | false | | always |
| `Render Mobs-Distance Check` | none | bool | false | | Render Mobs on |
| `Render Mobs-Distance Check-Mob Distance` | none | range | min 32, max 256 (allowed 0..256) | | Render Mobs and Distance Check on |
| `Render Mobs-Mob Color` | none | color | rgb(255,154,0) alpha 255 | | Render Mobs on |

Registration (UI) order: Invisibles, Color by distance, Highlight if focusing, Render Players, Enemy Only, Distance Check, Player Distance,
Player Color, Render Animals, Distance Check, Animal Distance, Animal Color, Render Mobs, Distance Check, Mob Distance, Mob Color.
The range value is created with `RandomValue.create(owner, name, "#", "", 0, 32, 256, 256)`: allowed minimum 0, default pair (32, 256), allowed maximum 256.
`Enemies List Only` exists as a field but is never registered (always false); `Enemy Only` therefore uses `isValidTarget`.

## Behaviour

Runs every frame in the tracer stage (`EventRenderTracers3D`, a render stage that draws before the hand; use `render_level_stage`).

### 1. Collect (`collectEntities`)

Clear the entry map, then for every loaded entity that is a living entity and not the viewer:

```
ctx = RenderEntityContextCache.getOrCreate(entity, viewer)
skip if ctx.isSynthetic
skip if !Invisibles && ctx.isInvisibleWithoutEquipment
skip if ctx.isBot                                  // always, there is no Hide Bots value
skip if Enemy Only && !ClientSettings.isValidTarget(entity, false)    // Enemies List Only is false
d = (float) ctx.distance
if entity is a Player:
    skip if !Render Players
    skip if Player Distance Check && (d < playerDistance.min || d > playerDistance.max)
    colour = friend ? friendColor (if FriendManager.recolorVisuals)
           : enemy  ? enemyColor  (if EnemyManager.useColor)
           : Player Color
elif isMob(entity):          // Enemy interface, or the ender dragon class (original Yw || Zo)
    skip if !Render Mobs || (Mob Distance Check && d outside [mob.min, mob.max])
    colour = Mob Color
else:                        // animal: anything living that is not the dragon class
    skip if !Render Animals || entity is the dragon class || (Animal Distance Check && d outside range)
    colour = Animal Color
entries[entity] = (ctx, colour, scale = 1.0, focused = false)
```
Note: a dragon is classified as a mob and is excluded from animals. `Zo` is believed to be `EnderDragon`; confirm from the mapping.
Return early (draw nothing) when the entry map is empty.

### 2. Order and colour adjustments

```
sorted = entries.keys sorted ascending by ctx.distance
median = sorted list of ctx.distance over entries, element at index len/2          // upper median
if Color by distance:                       // applyDistanceColors
    for e in sorted:
        dist   = ctx.distance
        offset = round(dist / 3) * 3 - median / 3                // as written, round() on dist/3, integer
        hue    = 0.35 * (offset / median)
        if dist > median: hue = 0.35
        rgb    = HSBtoRGB(hue, 1.0, 1.0)                         // hue may be negative; java.awt.Color wraps with floor
        alpha  = 255
        if dist > median: alpha = max(150, (int)(255 / (dist / median)))
        entry.colour = (rgb, alpha)                              // overrides friend/enemy/type colours
if Highlight if focusing:                   // applyFocusHighlight
    focused = [e in sorted if RotationUtil.M(e, viewer) < 5.0]
    if focused not empty:
        for e in sorted:
            entry = entries[e]
            skip if !entry.ctx.canViewerSee
            if e in focused: entry.scale = 3.0; entry.focused = true
            else:            entry.scale = 0.75
reverse(sorted)                             // far to near, so near tracers are drawn last (on top)
```
`RotationUtil.M(a, b)`: take `a`'s yaw (`a.yRot`), build the point at distance `dist(a,b)` along yaw direction `(cos(yaw+90), sin(yaw+90))`
from `a`'s x/z, return the 3D distance (y both 0) between that point and `b`. It is the lateral miss distance in blocks of
a's gaze past `b`; the check `< 5.0` is in blocks (not degrees).
(If `dist(a,b)` is small the value is small even when `a` looks away; reproduce as written.)

### 3. Draw each tracer

```
for e in sorted:
    colour = entry.colour
    if e is a Player and entry.ctx.teamColor(false) != null: colour = teamColor     // AntiBot recolor wins over everything
    drawTracer(e, colour, lineWidth = entry.scale, outlined = entry.focused)
```
`drawTracer`:

```
target = lerp(prevPos, pos, partial) - cameraPos          // camera-relative, _shared.md 3
target.y += entity.eyeHeight                              // original entity.X()
dir    = (0, 0, 1) rotated about X by -radians(cameraPitchish) then about Y by -radians(cameraYawish)   // see note
start  = (dir.x, dir.y - viewer.eyeHeight, dir.z)          // MC_1_16_5.d()
if perspective != 0 (third person):
    target += interpolatedRenderPos - camera.pos          // keeps the tracer pointed at the entity from the player's eyes
if outlined: drawLine3D(start, target, width + width * 0.5, black)
drawLine3D(start, target, width, colour)
```
Line width is in pixels: normal tracers are 1.0 wide, focused 3.0 (plus black outline 4.5), dimmed (another player is focused and this one is visible) 0.75.
Depth test off, blend on, antialiased.

Note on `dir`: the original rotates `(0,0,1)` with `rotateAroundXAxis(-rad(renderManager.playerViewY))` then `rotateAroundYAxis(-rad(renderManager.playerViewX))`
where in the 26.x wrapper `playerViewY` is the camera pitch (`xRot`) and `playerViewX` is the camera yaw (`yRot`). The result is a unit vector along the camera's look direction,
so the line starts one block in front of the crosshair, not at the camera. The `- viewer.eyeHeight` term is there because the coordinate space the
original draws in is based at the viewer's feet-height interpolated position. When porting, work in camera-relative coordinates, start at
`camera.lookDirection` (unit vector), and verify visually that tracers emerge from the crosshair centre.

### 4. Cleanup

Entries are cleared at the end of every frame. There is no tick work.

### Dropped branches

1.7.10 (`startY = eyeHeight`), 1.8.9 to 1.12.1 (rotation via `player.pitch/yaw`, no third-person offset), 1.17-only mob test (`Yw`
is the 1.17+ test; `Fr` is the pre-1.17 `IMob`).

## Effects on the game

Draw only. No state outside the frame.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRenderTracers3D` | `render_level_stage` (stage before hand), `WorldDrawContext::lines` | unconfirmed |
| entity iteration, positions, eye height | host entity accessors | unconfirmed |
| camera look direction, perspective | `camera_read` / host camera accessor | unconfirmed |
| line width per segment | `WorldLine` width field | unconfirmed |
| `canEntityBeSeen` | host line-of-sight query | unconfirmed |

## Native route

None expected. If `WorldLine` has no width field, draw wide lines as a thin quad strip.

## Original names

`RenderEntityContextEntry` = tracer entry (colour, scale, focused). `EventRenderTracers3D` = world pass before the hand. `entity.X()` = eye height,
`RotationUtil.M` = `gazeMissDistance`. `MappedClasses.Yw` = `Enemy`, `Zo` = dragon-like class excluded from animals, `lG` = remote player class.

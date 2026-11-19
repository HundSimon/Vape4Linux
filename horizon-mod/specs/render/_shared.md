# Shared rendering behaviour (ESP, Tracers, NameTags, ItemESP, StorageESP, Search, SpawnerFinder)

Java: `module/render/entity/*`, `utils/render/RenderUtil.java`, `value/*`, `config/ClientSettings.java`
Targets 26.x only. `ForgeVersion.X.d()` means "version >= X", `.v()` means "version < X". Every branch below is the one taken
on 26.x (`MC_1_17.d()` true, `GuiRenderPrimitives.d()` true, `MC_1_21_10.v()` false).

## 1. Value ids in JSON

A profile stores each module value as `{"id": ..., "value": ...}`. Ids match case-insensitively; aliases are extra accepted ids
(none of the modules in `render/` define any). The id is NOT just the constructor name:

```
id(v) = name(v)
if v.owner is a SubModule:      id = subModule.name + "-" + id
if v.parent != null:            id = id(v.parent) + "-" + id        // recursive, evaluated at save time
```

`v.parent` is set by `addDependentValues` (and by `ModeValue.whenEqualTo(..).applyTo(..)` and `addActiveMode`). The LAST call wins.
So "shown when X is on" values carry X's id as a prefix: `Render Players-Distance Check-Player Distance`.
The specs list the final ids. Value kinds and their JSON:

| kind | JSON `value` |
| --- | --- |
| BooleanValue | `"true"` / `"false"` (string) |
| NumberValue | number as string, clamped to min..max, snapped to the increment |
| ModeValue | the option's serialized name (e.g. `"3D"`) |
| ColorValue | no `value`; keys `hue2`, `saturation2`, `brightness2`, `alpha2`, each written only when different from the default. Channels are 0..255 (hue/sat/brightness from `Color.RGBtoHSB * 255`, alpha 0..255) |
| RandomValue (range) | no `value`; keys `minimum`, `maximum`, each written only when different from the default |
| LimitValue (item list) | `value`: array of `{"item-id": "b64:<base64 utf8 of name[:meta]>", "total-stacks": int, "enabled": bool}` |
| OptionalLimitValue (string list) | `value`: array of `{"item-id": "b64:<base64 utf8 of text>", "enabled": bool}` |

Item-list matching (`ItemLimitData.matches`): entry must be enabled; name `slotN` matches the stack held in hotbar slot N (1-based);
otherwise the lower-cased name is looked up in the item helper's alias table (`blocks`, `swords`, ...), then compared with the
item's numeric id or display name; an optional `:meta` suffix must equal the damage value (ignore on 26.x, no metadata).
An empty list matches everything (`LimitValue.matches`). String-list matching (`OptionalLimitValue.matches(value, defaultWhenEmpty)`):
empty list returns `defaultWhenEmpty`, otherwise any enabled entry equal to the value ignoring case.

## 2. Entity render context (`RenderEntityContext`)

One cached record per entity id, refreshed lazily; every getter below is computed at most once per refresh and the cache is
dropped on world change. Fields used by the render modules:

| name | meaning |
| --- | --- |
| `name` | plain player name (`getName`) |
| `typeName` | the formatted display name string including section-sign codes and team prefix (`getDisplayName().getFormattedText()`, original `Q()`) |
| `distance` | float distance viewer -> entity (`getDistanceToEntity`, entity centre to viewer position, not eye) |
| `height` | entity bounding box height (`Entity.getBbHeight`) |
| `health`, `maxHealth` | entity health, max health. `health` here is most likely the ABSORPTION amount (original `p()`, mapping not verified); `effectiveHealth` is real health for non-players and `AttackStrengthTracker.getEstimatedHealth(player)` for players |
| `sneaking`, `invisible` | pose crouching, `isInvisible()` |
| `canViewerSee` | `viewer.canEntityBeSeen(entity)` line-of-sight test |
| `isSynthetic` | entity id is in `ClientSettings` reserved ids (Freecam's fake player, other fake entities). Never rendered |
| `isBot` | `AntiBot.isBot(entity)` (module `blatant/AntiBot`, spec'd elsewhere). False when AntiBot is absent/disabled |
| `isInvisibleWithoutEquipment` | `RotationUtil.k`: invisible and holds nothing; for players also no armor in any slot |
| `isFriend` / `isEnemy` | `FriendManager.isFriend(name)` / `EnemyManager.isEnemy(name)`; false for non-players |
| `isAttackable` | `ClientSettings.isTeammate(viewer, entity)` for players (AntiBot team detection), false otherwise |
| `teamColor(outline)` | `ClientSettings.resolveTeamColor` -> `AntiBot.resolveEntityTeamColor`: null unless AntiBot's visual recolor is on (when `includeSelf/allowDisabled` is true the checks are skipped). On 26.x >= 1.21.11 it is the scoreboard team colour of the player (`entityCache.getTeamColor`), null if the player has no team |

Entity categories (used by Tracers, NameTags): player = remote or local `Player` (viewer always excluded); mob (`RotationUtil.W`) = living
entity implementing `Enemy` (monsters); animal (`RotationUtil.m`) = living, not a player, not a mob.
(Tracers uses a slightly different mob test, see Tracers.md.)

### Visual colour for a player (`ClientSettings.resolveEntityColor`)

```
if friend && FriendManager.recolorVisuals:  FriendManager.friendColor
elif enemy && EnemyManager.useColor:        EnemyManager.enemyColor
else:                                       teamColor (null if AntiBot recolor off)
```
Callers fall back to the module's own colour. These manager values belong to other specs.

## 3. Interpolation and camera-relative coordinates

`partial` = render partial tick. For any entity: `pos = prev + (cur - prev) * partial` per axis (`prev` = `xOld/yOld/zOld`,
original `M()/W()/m...`). The original draws in camera-relative space: subtract `RenderManager.getInterpolatedRenderPos{X,Y,Z}`
(interpolated camera position) from every world coordinate. With Horizon's `WorldDrawContext`, pass camera-relative or world
coordinates according to what the context expects (unconfirmed); never both.

## 4. World-space billboard label (`RenderUtil.U`, NameTags, ItemESP)

Used for NameTags, ItemESP and SpawnerFinder. Drawn at an anchor point in camera-relative coordinates:

```
scaleMul = max(2.0, dist / 5.0)                        // only when Auto Scale / always for SpawnerFinder
tagScale = 0.016666667 * scaleMul * userScale          // world units per text pixel
         (Auto Scale off: 0.03333335 * userScale)
```
The label faces the camera (rotate by the camera yaw/pitch; `FreeLook` module overrides yaw/pitch when active). Text is laid out
in text pixels with the origin at the anchor, x centred (`-width/2`), y growing downward, drawn with `scale(-s, -s, s)`.
Depth test and depth write are off, blend on (`SRC_ALPHA, ONE_MINUS_SRC_ALPHA`). Background rectangle: x from `-w/2 - 2` to
`w/2 + 2`, y from `-(fontHeight - 1)` to `+2`, filled with the background colour, border width given per module. Text is drawn at
`y = top + 2`, no shadow.
Because Horizon has no billboard primitive, the recommended port is to `ClientHost::project` the anchor and draw 2D on a HUD
layer with pixel size `tagScale * pixelsPerWorldUnit(depth)` (unconfirmed which of the two paths is better).
Third person (`perspective != 0`): anchor is shifted by `interpolatedRenderPos - camera.pos` so the label stays on the entity
instead of following the camera; with a buffered (modern) renderer that shift is 0.

## 5. Box and line primitives

All in camera-relative double precision, depth test OFF (draw through walls), blend on, antialiased lines.

- `drawBoxOutline(min, max, colour)` (`RenderUtil.u` with fill null): the 12 edges of the axis-aligned box. Default line width 1.5.
  `RenderUtil.u(..., outline, fill, ...)` also supports `fill` (translucent faces, 6 quads) but no module here passes a fill.
- Block box (`RenderUtil.q`, from `L(HSBData)`): a unit cube `[x, x+1] x [y, y+1] x [z, z+1]`, 12 quads (both windings, so visible
  from inside) filled with `fill` colour including its alpha; when `lidOpenness > 0.1` its 12 edges are drawn with
  line width 3.0 in `outline` colour = `(255-r, 255-g, 255-b, a)` of the fill.
- `drawLine3D(a, b, width, colour)`: one line segment.
- Wire block (`RenderUtil.m`, Search): `drawBoxOutline` of the unit cube at the block position, line width 1.5.

## 6. Screen projection (`RenderUtil.W`)

`project(world x, y, z) -> [sx, sy, depth]`: model-view-projection transform, `ndc*0.5+0.5`, `sx*=windowWidth`, `sy*=windowHeight`
(origin bottom-left, y up), `depth` in 0..1 (0..1 only in front of the camera). Returns `[0,0,0]` when `w == 0`.
Horizon: `ClientHost::project` (unconfirmed whether it returns GUI pixels or framebuffer pixels, and whether y is flipped).
The original divides by 2 (`coordinateScale`) and by the render-resolution multiplier to reach GUI units, and flips y with
`top = displayHeight - maxY`. Replace by whatever `project` returns.

## 7. Original names

| original | meaning |
| --- | --- |
| `RenderUtil.u` | draw box outline (and optional fill) |
| `RenderUtil.q` / `L` | draw block box with lid-openness outline |
| `RenderUtil.U` | world billboard label |
| `RenderUtil.W` | world to screen projection |
| `RenderUtil.d()` / `Y()` | push / pop GL matrix state |
| `GuiRenderPrimitives.d()` | "buffered renderer in use" = version >= 1.17 |
| `MappedClasses.zm` | `LivingEntity`; `Yl` = `Player`; `lG` = remote player class; `z5` = `LocalPlayer`; `Y3` = `Enemy`; `zW` = `ItemEntity` |
| `EventRender3D` | world render stage after entities |

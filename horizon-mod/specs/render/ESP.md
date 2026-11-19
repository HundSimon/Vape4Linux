# ESP

Java: `module/render/ESP.java`, `module/render/esp/` (`ESP3D`, `ESP2D`, `ESPSkeleton`, `ESPOutline`)
Category: render
Wave: 1 (3D box needs `render_level_stage` lines; 2D needs `project` and a HUD layer)

Shared helpers (ids, entity context, projection, box primitives): [_shared.md](_shared.md).

## Values

Ids follow the parent-prefix rule in `_shared.md` (all dependent values end up under `Mode-`).

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Player Color` | none | color | rgb(36,191,100) alpha 255 (`0xFF24BF64`) | | always |
| `Mode` | none | mode | `3D` | `3D`, `2D` (26.x). `Skeleton`, `Outline` are dropped, see below | always |
| `Mode-Hitbox` | none | bool | false | | Mode = 3D |
| `Mode-Show Normal` | none | bool | false | | Mode = 3D and Hitbox on |
| `Mode-Bounding Box` | none | bool | true | | Mode = 2D |
| `Mode-Priority Only` | none | bool | false | | Mode = 2D and Bounding Box on |
| `Mode-Health Bar` | none | bool | false | | Mode = 2D |
| `Mode-Name` | none | bool | false | | Mode = 2D |
| `Mode-Use Displayname` | none | bool | false | | Mode = 2D and Name on |
| `Mode-Show Background` | none | bool | false | | Mode = 2D and Name on |
| `Invisibles` | none | bool | false | | always |
| `Hide Bots` | none | bool | false | | always |

Registration order (UI order): Player Color, Mode, Hitbox, Show Normal, Bounding Box, Priority Only, Health Bar, Name,
Use Displayname, Show Background, Invisibles, Hide Bots.
`Enemy Only` and `Enemies List Only` exist as fields but are never registered; they are always false. Ignore them
(they only matter in the dropped Outline mode).
Labels shown in the UI: Hitbox, Show Normal, Bounding Box, Priority Only, Health Bar, Name, Use Displayname ("Shows the tab list
display name."), Show Background, Invisibles, Hide Bots.

## Behaviour

### Which entities (`ESP.resolveEntityColor(viewer, entity)`)

Returns a colour or "skip". Skip when: rendering offscreen (Vape's own offscreen passes; not applicable in Horizon); entity is not a
living entity; entity is the viewer; entity is not a remote player; context `isSynthetic`; `Hide Bots` and `isBot`;
not `Invisibles` and `isInvisibleWithoutEquipment`. Otherwise colour = `ClientSettings.resolveEntityColor(ctx)` (friend > enemy >
team, see `_shared.md` section 2) falling back to `Player Color`. The colour keeps its alpha.

### 3D mode (`ESP3D.onRender3D`, every frame in the world stage)

State: depth test off, depth write off, blend on, line width 1.5, no texture, antialiased lines.
For every entity in the client level's entity list with a non-null colour:

```
pos      = lerp(prevPos, pos, partial)                              // _shared.md section 3
e        = entity.pickRadius                                         // original b(); 0.0 for players on 26.x
extra    = Hitbox ? HitBoxes.expansionAmount : 0.0                   // combat/HitBoxes module value, 0 when that module is off
box      = entity.boundingBox.inflate(e + extra)                     // same amount on x, y, z
// recentre on the interpolated position:
cx, cz   = pos.x, pos.z
width    = box.maxX - box.minX ; depth = box.maxZ - box.minZ ; height = box.maxY - box.minY
minX     = cx - width / 2 ; minZ = cz - depth / 2
minY     = pos.y + (box.minY - entity.y)
drawBoxOutline([minX, minY, minZ], [minX + width, minY + height, minZ + depth], colour)
```
Second box when `Hitbox && Show Normal && HitBoxes.expansionAmount > 0`: same construction with `extra = 0` and
colour `(255-r, 255-g, 255-b, 70)`; the original computes its minY as `pos.y - (box.minY - entity.y)` (sign typo, identical for
normal entities where `box.minY == entity.y`); use the plus form.
Only outlines are drawn, no fill. The list used (`world.z()`) is all loaded entities, not only players, but only players pass the
colour filter.

### 2D mode (`ESP2D`)

Collection (every entity pass of the frame, original `EventPreRenderLiving`): for each entity with a non-null colour:

```
rel   = entity.boundingBox.inflate(entity.pickRadius) translated by (-entity.x, -entity.y, -entity.z)
base  = interpolated camera-relative render position of the entity       // original event.x/y/z
corners = the 8 corners of rel, each + base; project each (section 6 of _shared.md)
onScreen = all 8 corners have depth in [0, 1)
if onScreen: pending.add(minX, maxX, minY, maxY of the 8 projected x/y, entity, ctx, colour)
if Name is on and onScreen: cancel the vanilla name tag for this entity
```
Entities with any corner behind the camera or beyond depth 1 are skipped entirely (no clipping). Drawing happens later in the 2D
pass (original `EventRender2D`), then the pending list is cleared.

Coordinates for drawing (GUI units, y down). The original: `left = minX/2/res`, `right = maxX/2/res`,
`top = (H - maxY/res)/2`, `bottom = (H - minY/res)/2` with `res` = render resolution multiplier, `H` = display height.
With `project` returning GUI pixels y-up, use `top = H - maxY`, `bottom = H - minY`.

Per pending entry:

1. Priority target = `ctx.isEnemy || ctx.isFriend`. Alpha `a = colour.alpha / 255`.
2. Bounding Box (and, when `Priority Only`, only if priority target): three nested 1 px rectangle outlines.
   - R0 = (left, top, right, bottom): black `(0,0,0, 0.4*a)`, 1 px stroke inside the rectangle.
   - R1 = R0 shrunk by 1 on each side: same black.
   - R2 = R1 grown by 0.5 on each side (i.e. R0 shrunk by 0.5): the entity colour, 1 px stroke.
   After this the variables `left, top` have grown by 0.5 and `right, bottom` shrunk by 0.5; the health bar and name below use these
   adjusted values when the box was drawn, and the unadjusted R0 values when it was not.
3. Health Bar (only when `effectiveHealth >= 0 && maxHealth >= 0`): `f = min(1, effectiveHealth / maxHealth)`.
   - Background quad: x from `left-4` to `left-2`, y from `top+0.5` to `bottom-0.5`, colour `(0,0,0,0.4)`.
   - Fill quad: x from `left-3.5` to `left-2.5`, y from `top+1.0` to `top + (bottom - top - 1) * f`. The bar is anchored at the
     top and shrinks upward from the bottom edge. Reproduce as written.
   - Fill colour (alpha 1): `f>=0.9` rgb(0,255,0); `>=0.75` (229,255,0) [0.9,1,0]; `>=0.5` (255,255,0); `>=0.25` (255,127,0) [1,0.5,0];
     else (255,0,0).
4. Name (living entities only): text =
   `(Use Displayname off || priority) ? ctx.name : ctx.typeName`. When `Use Displayname` is on, strip characters matching
   `[^§\x00-\x7F]` (keeps section sign and ASCII). If the entity is a friend with a configured friend entry
   (`FriendManager.findTargetedFriend(name)`), replace the text by the friend's display name.
   Font: Vape smooth font at scale 0.9 (use vanilla text scaled 0.9 until the custom font exists).
   Text x = centre of the box, y = `top - 8`; colour white when priority target else the entity colour.
   If `Show Background`: rectangle x from `cx - textW/2 - 1.5` to `cx + textW/2 + 1.5`, y from `top - 10` to `top - 1`; fill = entity
   colour when priority else `(0,0,0,95)`; border width and colour: sneaking entity -> 1.5 px `(255,0,0,200)`, else 0.5 px `(0,0,0,102)`.
5. Line state resets after each entry (no effect in Horizon).

### Dropped modes and version branches

- `Skeleton` (`ESPSkeleton`) and `Outline` (`ESPOutline`) are not offered on 26.x: the `Mode` value is built with only `3D, 2D` when
  `MC_1_17.d()`. Skeleton existed for 1.12.2 <= v < 1.17; Outline (stencil + polygon-mode silhouette, forced back to 3D when "fast
  render" is on) for < 1.12.2. Do not port.
- `ESP.isOutlineModeActive()` is therefore always false; Chams reads it, ignore.
- 1.7.10 / 1.8.9 / 1.12.2 draw paths (immediate-mode GL) are not relevant.

## Effects on the game

Draws only. In 2D mode with `Name` on, cancels the vanilla name tag of entities it draws. No packets, keys or rotations.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` (3D boxes) | `render_level_stage` with `WorldDrawContext::lines` | unconfirmed |
| `EventPreRenderLiving` (collect 2D bounds, hide name tag) | `render_living_pre`; name tag via `render_name_tag` | unconfirmed |
| `EventRender2D` (2D boxes) | `register_gui_layers` + `gui_layer_draw` using `DrawContext::fill` / `quad` / `text` | unconfirmed |
| `RenderUtil.W` projection | `ClientHost::project` | unconfirmed |
| entity list, interpolation, bounding boxes | host entity iteration + entity state accessors | unconfirmed |
| partial tick | argument of the render hook | unconfirmed |

Alternative for 2D: skip `render_living_pre` and project all players from the HUD layer (the bounds only need positions).

## Native route

None expected.

## Original names

`resolveEntityColor` and `isOutlineModeActive` keep their names in the Java. `entity.b()` = pick radius
(`getCollisionBorderSize` / `getPickRadius`), `entity.R$...AxisAlignedBB` = bounding box, `entity.M()/W()/m$..D$fwnne5` = previous x/y/z,
`entity.z()/N()/h()` = x/y/z, `HitBoxes.getExpansionAmount` = combat module expansion, `ctx.isSneaking` = `entity.P()`.

# ItemESP

Java: `module/render/ItemESP.java`, `module/render/item/ItemESPGroup.java`
Category: render
Wave: 1

Shared helpers: [_shared.md](_shared.md) section 4 (billboard label), section 1 (item list value).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Distance` | none | bool | false | "Shows the distance of the item." | always |
| `Group Items` | none | bool | false | "Groups items into easier to read tags." | always |
| `Auto Scale` | none | bool | true | "Automatically scales up tags the further the distance." | always |
| `Scale` | none | number | 1.0 | 0.1..1.5 step 0.1, format `#.#` | always |
| `Whitelist Only` | none | bool | false | "Only renders whitelisted items." | always |
| `Whitelist Only-itemesp-alloweditems` | none | item list | empty | display name "Allowed Items"; JSON array described in `_shared.md` | Whitelist Only on |

The item list is created as `LimitValue.create(this, "itemesp-alloweditems", "Allowed Items", ALLOW_LIST_COLOR, [])`; the constructor's first
string is used as the value name, so its JSON id is `Whitelist Only-itemesp-alloweditems` after parenting (confirm with a real profile; if the
`ListValue` super constructor treats it as a display name instead, the id is `Whitelist Only-Allowed Items`).
Registration order: Distance, Group Items, Auto Scale, Scale, Whitelist Only, Allowed Items.

## Behaviour

### Collection (every client tick, `EventPostTick`)

Clear groups and return when there is no local player or world.

Ungrouped (`Group Items` off): rebuild from scratch every tick:
```
groups = []
for each loaded entity that is an item entity:
    if Whitelist Only and !allowedItems.matches(entity.itemStack): continue
    groups.add(ItemESPGroup(entity))       // one entity per group; previous == current position, so no interpolation between ticks
```
Grouped:
```
for g in groups: g.update(entities, viewer); remove g if empty
mergeNearbyGroups(viewer)
grouped = union of all g.entities
for each item entity not in grouped (and passing the whitelist):
    radius = max(1.5, viewer.distanceTo(entity) / 5)
    first group whose centre is within radius of the entity: g.addItem(entity)
    else: new ItemESPGroup(entity)
```
`ItemESPGroup`:
- centre = mean of member positions, `previous*` = centre at the previous update (used for per-frame interpolation).
- `update`: `previous = current`; `maxRadius = max(1.5, viewer.distanceTo(representative) / 5)` where representative = first member;
  drop members no longer in the world, and members farther than `maxRadius` from the centre; recompute centre as the mean of the rest; rebuild stacks.
- `addItem`: first member sets centre and previous = that entity's current/previous positions; later members update the centre as a running mean
  `(c*n + p)/(n+1)`.
- `merge(other)`: union of members, centre = mean of all members, rebuild stacks.
- `rebuildStacks`: grouped mode: copy each member's stack, merging stacks that are the same item (`isItemEqual`: item + damage/components) by adding counts;
  ungrouped mode: one copy per member, no merging.
`mergeNearbyGroups`: for each pair i<j: `avg = (dist(viewer, rep_i) + dist(viewer, rep_j)) / 2`, `radius = max(1.5, avg / 5)`; if the 3D distance of the two
centres `<= radius` merge j into i and remove j.
Opening a screen of type `u5`, `D6`, `F_` (three screen classes, identity not verified; presumably the survival inventory, the creative inventory and another container screen: clear the groups when any container-like screen opens) clears the groups.
Changing `Group Items` clears the groups.

### Rendering (`EventRender3D`, every frame)

No-op without a world. Depth off, depth write off, blend on. For every non-empty group:
```
pos = lerp(previous, current, partial) - cameraPos
lines = per stack: stack.displayName
        + (Distance and index == 0 ? "§a[§f" + (int)viewer.distanceTo(rep) + "§a]§r " prefix : "")
        + (stack.count > 1 ? "§r x" + count : "")
maxHalfWidth = max(fontWidth(line) / 2)
```
Draw as a billboard label (`_shared.md` section 4) anchored at `pos + (0, 0.75, 0)` (third person adds the camera shift):
- scale: `0.03333335 * Scale`, or with `Auto Scale`: `0.016666668 * max(2.0, dist/5) * Scale`, `dist` = viewer to representative entity.
- background rectangle: x `-maxHalfWidth - 2` .. `maxHalfWidth + 2`, y `top` .. `2` with `top = -(fontHeight * lineCount - 1)`, fill `(20,20,20,64)`, border width 0 (no visible border).
- lines: white (`0xFFFFFFFF`), no shadow, each centred (`-fontWidth/2`), first line at `y = top + 2`, then `+ fontHeight` per line.

### Dropped branches

Version paths < 1.16.5 (fixed-function text, `perspective == 2` mirrored pitch) and 1.8.9 stack name `x()` differences.

## Effects on the game

Draws only. No packets.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPostTick` (grouping) | `client_tick_post` | unconfirmed |
| `EventRender3D` (labels) | `render_level_stage`, or project and draw in `gui_layer_draw` | unconfirmed |
| `EventGuiOpen` (clear) | `screen_opening` | unconfirmed |
| `EventWorldChange` (implied by null world) | `client_level_unload` | unconfirmed |
| entity iteration filtered to item entities, item stack accessors | host entity accessors | unconfirmed |
| text / rect | `DrawContext::text`, `fill` after `ClientHost::project` | unconfirmed |

## Native route

None.

## Original names

`MappedClasses.zW` = `ItemEntity`; `ItemStack.x()` = display name, `P()` = max stack size, `t()` = count, `e(other)` = `isItemEqual`, `S(item)` = new stack of an item;
`EntityItem` = item entity wrapper; `ItemESPGroup.getRepresentativeHandle` = first member; `RenderUtils.M(...)` = bordered rect; `FreeLookHudModule` = FreeLook override of view angles.

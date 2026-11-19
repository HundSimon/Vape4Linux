# Armor Status

Java: `module/render/hud/ArmorStatusHudModule.java`, frame `ui/click/frame/impl/hud/ArmorStatusHudFrame.java`, `ArmorStatusItemComponent.java`
Category: render (HUD group)
Wave: 1

Common HUD rules (background, alpha, fonts, `Render background`): see [_shared.md](_shared.md).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Compact` | none | boolean | `false` | | always |
| `Render background` | none | boolean | `true` | | always (shared) |

Module name `Armor Status`. Description: "Shows your currently equipped armor, and its durability".

## Behaviour

Frame id `ArmorStatusFrame`. Four rows, top to bottom: helmet, chestplate, leggings, boots. Row source is the player
inventory-container slots 5, 6, 7, 8 (`getSlot(slotIndex)` of the player container). Preview items for the editor:
diamond-tier armour pieces (item ids 970..973 on 1.21.10 and later; use `diamond_helmet`..`diamond_boots`).

Frame size:

```
item_height = compact ? 22 : 20
width       = compact ? 26 : 54
visible     = rows currently visible
ih          = item_height + (compact ? 2 : 0)        // 20 or 24
height      = 0 if visible == 0
              else (visible == 1 ? ih + 4 : visible * ih + 4) - (compact ? 2 : 0)
```

Layout, every frame (only when a player exists):

```
y = frame.y + 2
for row in [helmet, chestplate, leggings, boots]:
    if row.visible:
        row.x = frame.x + 2
        row.y = y
        y += item_height + (compact ? 2 : 0)
        row.last_visible = false; last = row
last.last_visible = true
preview = (!gui_input_enabled && no armour equipped)    // shows the diamond preview rows
```

A row is made visible when its slot holds an item; hidden when the slot is empty and the row is not in the "broken"
state. In preview mode all four rows are visible using preview items.

Per-row state (`H()` each frame):

```
item = preview ? preview_item : slot.stack
if item present or preview:
    broken_timer.reset(); broken = false
    low_tracked = durability_percent(item) <= 2
elif low_tracked:                 // the stack vanished while at <= 2 %
    broken = true; low_tracked = false
if broken && broken_timer.elapsed(4000 ms): hide row
if item absent && !broken: hide row
draw compact or detailed
```

`durability_percent(item)`: `max = item.max_damage` (component on 1.20.5+), `damage = item.damage`; if `max <= 0`
return -1 (no bar); `remaining = max - damage`; `remaining == 0` returns 1; `remaining < 0` returns 100;
else `ceil(remaining / max * 100)`.

Low-durability warning (both styles): `ratio = percent / 100`; if `ratio < 0.1`: `strength = (0.1 - ratio) / 0.1`,
`alpha = (int)(30 + 30 * strength)`, fill rect `(row.x - 2, row.y, frame.width, item_height)` with
`(250, 50, 57, alpha)` through the alpha rule.

Detailed row (width 54, height 20):

- item icon 16x16 at `(row.x + 2, row.y + 2)`, drawn with editor opacity;
- thin divider rect `(row.x + 20, row.y + 4, 12 x 2)` colour white alpha 51;
- text `"<percent>%"` at `(row.x + 26, row.y + 5)`, font scale 0.85 (bold), foreground colour;
- bar track: rounded rect `(row.x + 26, row.y + 13, 20 x 1.5)` colour `(0,0,0,153)`;
- bar fill: `(row.x + 26, row.y + 13, 20 * ratio x 1.5)` colour `RenderUtils.q(ratio, true)` (see shared gradient), with
  a soft shadow `(0,0,0,75)` radius 4.
- when `percent == -1` (no durability item) only the icon and divider are drawn.

Compact row (width 26, height 22):

- icon 16x16 at `(row.x + 3, row.y)`;
- track `(row.x + 1, row.y + 17, 20 x 1.5)` `(0,0,0,153)`, fill `20 * ratio` as above;
- unless it is the last visible row: separator `(row.x + 7, row.y + 23, 8 x 2)` white alpha 51.

Broken state (item vanished at <= 2 %, shown for 4 s): red box `(row.x - 2, row.y, frame.width, item_height)`
colour `(250, 50, 57, 120)`; sprite `armor` scale 0.45 in red `J.d` at `(row.x + 2 (detailed) or +4 (compact), row.y + 3)`;
detailed also draws sprite `bar-1` scale 0.2 at `(row.x + 23, row.y + 11)`, a 12x2 red bar at `(row.x + 20, row.y + 4)` and text `0%`
at `(row.x + 26, row.y + 5)`; compact draws `bar-1` scale 0.15 at `(row.x + 1, row.y + 15)`.
Sprites `armor` and `bar-1` are in `src/main/resources/resources/textures`.

Version branches dropped: item-id tables for 1.16.5, 1.17, 1.20.6, 1.21.0 (use item names); 1.20.6 vs earlier max-damage
accessor (`item.a()` vs `stack.y()`): on 26.x use the stack's `max_damage` component.

## Effects on the game

None. Read only.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| Frame draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| Equipped armour stacks | local player armour slots via `ClientHost` (inventory container slots 5..8) | unconfirmed |
| Item icon | `DrawContext::item_stack` | unconfirmed |

## Native route

None.

## Original names

`ArmorStatusHudFrame.getItemHeight` (20/22), `ArmorStatusItemComponent.lowDurabilityTracked`/`broken` (recovered names
as in source); `RenderUtils.q` = durability gradient; `GuiRenderPrimitives.C/d/e/I/a` = fill rect, rect, rounded track,
rounded filled bar with shadow, 1-px line; `ItemIconRenderer.renderItemStack` = draw item.

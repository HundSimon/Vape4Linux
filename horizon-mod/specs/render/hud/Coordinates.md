# Coords

Java: `module/render/hud/CoordinatesHudModule.java`, frame `CoordinatesHudFrame.java`
Category: render (HUD group)
Wave: 1

Common rules: [_shared.md](_shared.md).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Display Type` | none | mode | `Horizontal` | `Horizontal`, `Vertical` | always |
| `Render background` | none | boolean | `true` | | shared |

Module name `Coords`; frame id `CoordinateFrame`; description "Shows your current XYZ coordinates".

## Behaviour

`x,y,z = round(player.pos)` (nearest integer). `heading` as in Compass. Direction flags: `+X = heading in (0,180)`
exclusive; `+Z = heading in (90,270)` exclusive (arrow up/green = positive, down/red = negative).
Biome name: biome at `floor(x), floor(z)` of the player's block column (`biome.n()`, the biome's name string; resource-style name, display as given).

Text helper `drawText`: x is truncated to int; with background: colour via alpha rule; without background: colour plus shadow (0,0,0,128).

Arrow `drawDirectionArrow(cx, cy, positive)`: 8x8 box at `(cx-4, cy-4)` colour `J.i` alpha 145; triangle (points relative to box origin):
positive `(1.8,4.5) (4.0,2.5) (5.7,4.5)` colour `B` (5,134,105); negative `(1.8,3.0) (5.7,3.0) (4.0,5.0)` colour `d` (250,50,56).

Vertical: `70 x 90`, rows `rh = 22.5`, left pad 8, label font 0.7, value font 1.1.
```
X: label at (x+8, y + rh/2); value at (x+8 + w("X") + 2.5, y + rh/2 - 2.5); arrow at (x + 70 - 12, y + rh/2 + 1.5, +X)
Y: label at y + rh*1.5, value same pattern, no arrow
Z: label at y + rh*2.5, arrow at (x+58, y + rh*2.5, +Z)
dividers: for r in 1..3: rect (x+8, y + rh*r + 1.5, 55 x 1) white alpha 51
"BIOME:" label at (x+8, y + rh*3.5 - 2.5); biome name at (x+8 + w("BIOME:") + 4, same y) colour J.Y (255,160,84)
```
Horizontal: height 35, width `= content_width + 12` (content_width from the previous frame), label font 0.75, value font 1.2, `hh = L/2`.
```
off = 10
for axis in [X, Y, Z]:
    label at (x+off, y + hh/2 + 2.5); off += w(axis) + 2.5
    value at (x+off, y + hh/2);       off += max(22, 5 + w("0") * len(value_text))
    if axis == X: arrow at (x+off, y + hh/2 + 4, +X); off += 10; divider rect (int(x+off), int(y+hh/2), 8 x 1.2) white alpha 51; off += 10
    if axis == Y: divider rect same; off += 10
    if axis == Z: arrow at (x+off, y + hh/2 + 4, +Z)
content_width = off
"BIOME:" label at (x+10, y + hh*1.5 - 2.5); biome at x + 10 + w("BIOME: ") in J.Y
```
Draw nothing if there is no player.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| player position/yaw, biome at pos | `ClientHost` player + level queries | unconfirmed |

## Native route

None.

## Original names

`player.z()/N()/h()` = x/y/z; `player.J()` = yaw; `chunk.J(x,z,..).n()` / `world.Y(pos).n()` = biome name.

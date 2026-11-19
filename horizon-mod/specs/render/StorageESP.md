# StorageESP

Java: `module/render/StorageESP.java` (no sibling package)
Category: render
Wave: 1 (needs block entity iteration; if Horizon only exposes entities, move to wave 2)

Shared helpers: [_shared.md](_shared.md) section 5 (block box).

## Values

Dependent colour values take their toggle's id as prefix. The two chest colour values have the same constructor name `Chest Color`
but different parents, so their ids differ.

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Outline open` | none | bool | true | "Outlines open chests by contrasting color" | always |
| `Render Chests` | none | bool | true | | always |
| `Render Chests-Chest Color` | none | color | rgba(1,255,146,100) | | Render Chests on |
| `Render Trapped Chests` | none | bool | true | | always |
| `Render Trapped Chests-Chest Color` | none | color | rgba(255,0,0,100) | | Render Trapped Chests on |
| `Render Enderchests` | none | bool | false | | always |
| `Render Enderchests-Ender Chest Color` | none | color | rgba(126,21,156,100) | | Render Enderchests on |
| `Render Hopper` | none | bool | false | | always |
| `Render Hopper-Hopper Color` | none | color | rgba(138,138,138,255) | | Render Hopper on |
| `Render Furnace` | none | bool | false | | always |
| `Render Furnace-Furnace Color` | none | color | rgba(90,90,90,255) | | Render Furnace on |
| `Render Dispenser` | none | bool | false | | always |
| `Render Dispenser-Dispenser Color` | none | color | rgba(1,20,200,100) | | Render Dispenser on |
| `Render Dropper` | none | bool | false | | always |
| `Render Dropper-Dropper Color` | none | color | rgba(70,200,200,100) | | Render Dropper on |
| `Render Shulker` | none | bool | false | version constraint >= 1.12.2 (present on 26.x) | always |
| `Render Shulker-Shulker Color` | none | color | rgba(255,255,255,100) | | Render Shulker on |

Registration order as listed. Alpha channel of each colour is the fill alpha.

## Behaviour

Each frame (`EventRender3D`), iterate the client level's loaded block entities (`tickable/loaded tile entity list`). For each, pick colour and "openness":

```
if (Render Chests || Render Trapped Chests) and be is a ChestBlockEntity (includes trapped chests, double chests are two entities):
    trapped = be is a TrappedChestBlockEntity
    if Render Chests and !trapped:         colour = Chest Color
    if Render Trapped Chests and trapped:  colour = Trapped Chest Color
    openness = Outline open ? be.getOpenness(0.0) : 0.0           // lid angle fraction with partial = 0
elif Render Enderchests and be is EnderChestBlockEntity:
    colour = Ender Chest Color ; openness = be.getOpenness(0.0)    // always, ignores Outline open
elif Render Hopper and be is HopperBlockEntity:      colour = Hopper Color
elif Render Furnace and be is the furnace block entity class (original `li`; whether blast furnace and smoker count is unverified):  colour = Furnace Color
elif Render Dropper and be.getClass() is exactly DropperBlockEntity:       colour = Dropper Color      // exact class: Dropper extends Dispenser
elif Render Dispenser and be.getClass() is exactly DispenserBlockEntity:   colour = Dispenser Color
elif Render Shulker and be is ShulkerBoxBlockEntity: colour = Shulker Color
else skip
```
If the colour is picked, draw a block box (`_shared.md` section 5) at the block entity's block position `(x, y, z)` (integer block coordinates):
fill = unit cube `[x,x+1]x[y,y+1]x[z,z+1]` in the colour with its alpha, depth test off; when `openness > 0.1` also draw the 12 edges, line width 3.0,
in `(255-r, 255-g, 255-b, a)`. Opaque colours (hopper, furnace) hide what is behind but depth is off anyway.
A double chest therefore shows two adjacent cubes. Chests use the full unit cube, not the chest's real model bounds.

Note: a regular chest whose neighbouring chest is trapped is two different entity classes; each half is coloured separately.
The `Render Chests` check `numPlayersUsing == 0` of old versions is replaced on 26.x (>= 1.16.5) by the trapped-chest class test above.

### Dropped branches

The `blend already on` / `blend off` duplicate code paths do the same thing. Pre-1.12.2 has no shulker boxes. Pre-1.16.5 trapped-chest detection by open count.

## Effects on the game

Draw only.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` | `render_level_stage`, `WorldDrawContext::quads` for faces and `lines` for the open outline | unconfirmed |
| loaded block entity list, class tests, chest openness | host block entity iteration | unconfirmed (no hook or call known) |

## Native route

None expected; if Horizon has no block entity enumeration, a native mixin reading `ClientLevel.blockEntityTickers` is the fallback.

## Original names

`MappedClasses.DZ` = `ChestBlockEntity`, `qH` = `TrappedChestBlockEntity`, `u0` = `EnderChestBlockEntity`, `Dx` = `HopperBlockEntity`, `li` = furnace block entity class,
`YI` = `DropperBlockEntity`, `lI` = `DispenserBlockEntity`, `Dh` = `ShulkerBoxBlockEntity`. `TileEntityOpenedChest.Y()` / `TileEntityChest.getLidOpenness` = `getOpenness(0.0f)`.
`HSBData` / `HSBAData` = block position + colour (+ openness) record; `RenderUtil.L` draws it.

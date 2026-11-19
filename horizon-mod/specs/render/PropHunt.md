# PropHunt

Java: `module/render/PropHunt.java`
Category: world (registered in the `render` package; `Category.WORLD`)
Wave: 1

## Values

None. Module name `PropHunt`, colour `15962879` = `0x00F392FF` (243,146,255), description "Renders where all the hidden props are."

## Behaviour

State: `tracked: map<BlockPos, age_ticks>` (concurrent).

- `EventPacketReceive`: on a block-change packet with a position inside `x,z in [-30,000,000, 30,000,000)` and `y in [0, 256)`, add it to `tracked` with age 0 if not present and `tracked.size < 1024`.
  Block-change packets are what a disguised player causes while moving (Hypixel Prop Hunt props are blocks placed at the player). Only `ClientboundBlockUpdate` (single block) counts; section/multi updates are ignored.
- `EventPreTick`: each tracked position gets `age + 1`; at age `>= 200` (10 s) it is removed.
- `EventRender3D`: with depth test off, depth write off, line width 1.5, blend on, draw through walls:
  - for every entity of mapped class `F2` (the prop entity type, presumably a disguise/falling-block entity): a box centred on the entity's interpolated position using its bounding-box size expanded by its collision border, outline white, fill `0x23FFFFFF` (white alpha 35), edge thickness 0.1 (outline box of line width as `RenderUtil.u`);
  - for every tracked block position: a 1x1x1 box at the block corner, outline red, fill `603914752` = `0x23FF0200` (alpha 35), thickness 0.1.
  Box helper `RenderUtil.u(x, y, z, w, h, d, thickness, outline, fill, camX, camY, camZ)`: filled box plus 12 edge lines. Entity boxes subtract the position the entity is rendered at, i.e. box size is the (expanded) hitbox.

## Effects on the game

None. Renders only.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPacketReceive` | `client_packet` | unconfirmed |
| `EventPreTick` | `client_tick_pre` | unconfirmed |
| `EventRender3D` | `render_level_stage` + `WorldDrawContext` | unconfirmed |

## Native route

None expected. Open question: `MappedClasses.F2` identity; check with a grep in `mapping/`. Depth test cannot be turned off with `WorldDrawContext` unless it exposes a "through walls" flag; check.

## Original names

`SPacketBlockChange` = block update packet; `trackedBlockAges` = tracked positions.

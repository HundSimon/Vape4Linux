# Block Overlay

Java: `module/render/hud/BlockOverlayHudModule.java`
Category: render (Game group)
Wave: 1

Shared notes: [_shared.md](_shared.md) (colour value encoding).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Overlay Color` | none | colour | (255, 0, 0, 95) | RGBA, no rainbow use | always |
| `Outline Color` | none | colour | (255, 0, 0, 200) | RGBA | always |

Module name `Block Overlay`; description "Highlights the block you're hovering by the specified color". Value order in the GUI: overlay, outline.

## Behaviour

Each 3D render (`EventRender3D`):

```
target = RotationManager.normalReachRayTrace          // crosshair target, includes silent rotation
if target is none or target.type != BLOCK or block is air: return
box = collision/selection shape of the block at floor(target.pos)   // block-local AABB(s)
if box none: return
world_box = box offset by block pos, expanded by 0.002 on each axis, minus camera position
state: blend on, depth test ON (box hides behind terrain), line smooth on, line width 2, texture off, depth write off
draw filled box (6 faces) colour overlay.rgba
draw 12 edges width 2 colour outline.rgba
restore state
```

Shape: on 26.x use the block state's outline shape (`getShape(blockReader, pos)`); if the shape is empty draw nothing;
for multi-box shapes Vape uses `shape.n()` = the bounding box of the whole shape (a single box).

Version branches dropped: 1.7.10 (`block.M`), 1.8-1.12 (`getSelectedBoundingBox`), 1.14-1.16 camera paths, pre-1.21.6 blend
state reset.

Faces are quads (min/max corners) wound as in the Java: -Z, +Z, +Y, -Y, -X, +X; edges are the 12 box edges.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` | `render_level_stage` + `WorldDrawContext::quads` / `::lines` | unconfirmed |
| crosshair block target | `ClientHost` hit result | unconfirmed |
| block shape | `ClientHost` block shape query | unconfirmed |

## Native route

None expected. Open question: lines have a width of 2 px; check `WorldLine` for a width field.

## Original names

`RotationManager.getNormalReachRayTrace` = crosshair ray trace using the silent-aim rotation if any;
`BufferedRenderPrimitives.drawLine3D/fillQuad` = line and quad batch; `GuiRenderPrimitives.d()` = "buffered renderer
available" (true on 26.x).

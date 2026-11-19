# BedPlates

Java: `module/render/BedPlates.java`, `module/render/bedplates/*.java`
Category: render
Wave: 1

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Show distance` | none | boolean | `true` | | always |

Module name `BedPlates`, colour `Color(245,0,37).getRGB()` = `0xFFF50025`, description "Shows block types around beds".

## Behaviour

State: `bed_positions` (list of beds, one position per bed: the **head** half, the foot half is skipped), `count_states: map<pos, layers>`, `last_world`, `update_timer`.

Bed detection (`BlockUtil.f`): block id 26 on legacy, or a block whose translation key matches `block.minecraft.(.+_bed)`. Use the `#minecraft:beds` tag on 26.x.

Finding beds (26.x path, run on the module's scheduled thread, started with `this.v(10, true)` = a loop with 10 ms period; the scan itself takes much longer than that):
```
if world changed: clear bed_positions and count_states; last_world = world
for dx in -100..100, dz in -100..100, for dir in [+1, -1], dy in 0..20:
    block at (px + dx, py + dir*dy, pz + dz); if bed and !is_foot and not already listed: add
```
That is up to about 1.6 million block reads per pass. The Rust port should instead walk loaded chunk sections once per 20 ticks (`loadedChunkScanTicks`, the 1.8.9 path in the Java does exactly this with a section scan limited to chunks within 100 blocks of the player), find bed blocks, skip foot halves, and add new heads; limit to distance 100.

`EventRender3D` each frame:
1. If the world differs from `last_world`: clear lists and return.
2. Drop a bed (and its counts) when its block is no longer a bed or its horizontal distance to the player is `> 100` (comparison in the Java uses `MathUtil.Z(...) <= 100` as "keep").
3. Every 500 ms `updateCountStates`:
   ```
   for each bed head position P:
       facing = bed direction (index 2 north, 3 south, 4 west, 5 east; the horizontal direction the head faces away from the foot)
       counts cleared
       for r in 1..=3:
           (minX,maxX,minZ,maxZ) = (-r, r, -r, r)
           (bx, bz) = (0, 0)                                    // offset to the other half
           facing 2: maxZ += 1; bz = +1;  3: minZ -= 1; bz = -1;  4: maxX += 1; bx = +1;  5: minX -= 1; bx = -1
           for dy in 0..=r, dx in minX..=maxX, dz in minZ..=maxZ:
               skip interior cells (dx not at min/max AND dz not at min/max AND dy != r)       // only the shell: ring of the rectangle, plus the top face
               d_head = hypot(dx, dz) + dy                       // horizontal distance from P plus height
               d_foot = hypot(dx - bx, dz - bz) + dy             // from the other half
               outer = d_head > r && d_foot > r
               layer = outer ? r + 1 : r
               if layer >= 4: continue
               block at (P.x+dx, P.y+dy, P.z+dz): item = block's pick-item (26.x: block -> item id; air gives none)
               count[layer][item] += 1                           // key = item id only on 1.16.5+, (id, metadata) before
       for each layer: sort items by count descending (stable w.r.t. the hash-map order; ties unordered; sort with a stable sort over item id to be deterministic)
   ```
4. Draw one plate per bed (billboard):
   ```
   plate_pos = (P.x + 0.5, P.y, P.z + 0.5) - camera;  distance = |plate_pos - player_render_pos|
   scale = 0.016666668 * (distance / 5 * 0.3 * 3)          // grows with distance so the size is roughly constant on screen
   translate (plate_pos.x, plate_pos.y + 1, plate_pos.z); rotate to face the camera (yaw -viewYaw about Y, pitch about X; sign flips in third-person front view); scale (-s, -s, s)
   use Freelook camera angles if Freelook is active (FreeLookHudModule.getRenderYaw/Pitch)
   visible_items = for layers 1..3 in order: items of that layer's sorted list that are not null items, de-duplicated across layers; stop after the first layer with zero non-null items
   panel: item count n = max(len(visible_items), 1)
       height = 22; width = n * 18 + 6
       if Show distance: width = max(width, text_width("<int d>m") + 10); y_top = -height - 8; height += 8   (font scale 1.2 bold)
       x_left = -width / 2;  y = -height (before the +8 shift above)
   background: composite rounded rect (outer radius 12, corner radius 6), fill (0,0,0,150), border (45,45,45); when empty draws a dimmed (0,0,0,170) state at 0.8 opacity; distance cap radius 4 with colour (51,51,51)
   items: each 16 x 16 icon at x = x_left + 4 + 18*i, y = y_top + height - 20
   distance text "<int d>m" white centred at x = 0, y = y_top + 2
   state: depth test off, depth write off (so the plate is drawn through walls), blend on
   ```
   The plate shows the most common block types per layer in order of layers; layer 1 is the ring of blocks touching the bed, layers 2 and 3 are further out (outer layers only include blocks not already counted as closer, see `outer`).

Version branches dropped: 1.8.9 chunk scan, all GL state juggling and the legacy shader path; on 26.2 depth test and depth write are disabled explicitly then restored.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` plate | `ClientHost::project` + `gui_layer_draw` (2D plate at the projected point, scaled by distance) or `render_level_stage` | unconfirmed |
| chunk/section scan, block at pos | `ClientHost` block queries | unconfirmed |
| item icons | `DrawContext::item_stack` | unconfirmed |

Prefer projecting to the screen and drawing a 2D plate with scale `~ 1/distance` instead of a true billboard.

## Native route

None.

## Original names

`BedTargetRenderPosition` = block pos record; `BedPlateCountState` = counts per layer plus sorted lists; `BedPlateBlockStateKey(itemId, metadata)` = key, `nullItem` when the id is 0 or has no item; `onScheduledAction` = background scan; `Mod.v(10L, true)` = start a delayed repeating task (10 ms); `RotationUtil.r` = 2D distance, `RotationUtil.y` = 3D distance.

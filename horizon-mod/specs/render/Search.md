# Search

Java: `module/render/Search.java`, `module/render/search/` (`SearchBlockChunkScanner`, `SearchBlockRenderEntry`; both are 1.8.9-only), plus
`utils/processors/SearchProcessor.java`, `utils/datas/SearchResultData.java`, `ui/unmap/SearchBlock.java`, `manager/SearchManager.java`
Category: render
Wave: 2 (needs bulk block reads; rendering itself is wave 1)

Shared helpers: [_shared.md](_shared.md) section 5 (wire block, lines).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Range` | none | number | 50 | 1..100 step 1, format `#` | always |
| `Only caves` | none | bool | false | "Only looks for ores exposed to air" | always |
| `Use tracers` | none | bool | false | "Add tracers to search blocks" | always |

A fourth number `-` (5..5) is the fixed range of the second scanner and is not registered.

### Search block list (not a module value)

The block list the user edits in the Search frame lives in the profile's top-level `"search"` array (`SearchManager.toJson`), one object per block:

| key | meaning |
| --- | --- |
| `blockname` | `"b64:" + base64(utf8 name)`; plain string also accepted on load. Name of the block, optional `:meta` suffix (numeric, 1.8 only), or an item-helper alias with a character rule (e.g. `ores`) |
| `color2` | integer ARGB colour (`MutableColor.l()` / `Color.getRGB()`); legacy key `color` also accepted, `color2` wins |
| `enabled` | bool, default true |
| `tracersEnabled` | bool, default false |

New blocks added in the GUI get `ColorUtil.createRandomReadableColor()` = HSB(random 0..1, 0.9, 0.9). Block matching (`SearchBlock.b`): disabled entries
never match; an entry matches when its rule matches the block, or `blockId == entryId && (entryMeta == -1 || entryMeta == meta || meta == -1)`. On 26.x
(`MC_1_16_5.d()`) metadata is always -1, so match by block identity (registry id such as `minecraft:diamond_ore`, resolved from the typed name via `BlockUtil.r`).
Deepslate and other variants are separate blocks; the list entry has to name them.

## Behaviour

### Enable / disable

`onEnable` (version != 1.8.9, true on 26.x): create two `SearchProcessor` worker threads, `primary` with scan radius `Range` and `secondary` with fixed radius 5,
copy `Only caves` to both, start both. `onDisable`: stop both, clear results, release the render batch.

### Scanner loop (`SearchProcessor.run`, per thread, never on the render thread)

```
while running:
    sleep 50 ms
    skip iteration if no world or no player
    player, world = snapshot
    n = (int) radius                                  // Range value
    for dx in [-n, n):  for dz in [-n, n):  for dy in [-n, n):         // asymmetric: -n inclusive, +n exclusive
        abort loop if the world or the player object changed (clear results and restart)
        x = (int) player.x + dx ; y = (int) player.y + dy ; z = (int) player.z + dz           // (int) truncates toward zero
        block = world.getBlock(x, y, z); skip if the block has no id
        existing = results.find(x, y, z)
        if existing == null:
            sb = searchBlocks.first(matches(block))
            if sb == null: continue
            if Only caves and no neighbour of (x, y, z) in 6 directions is air/water/lava/cobweb: continue     // legacy ids 0, 8, 9, 30
            results.add(SearchResultData(x, y, z, blockId, sb, sb.enabledFlag, 0))
        else if existing.blockId != block.id or distance(player, x, y, z) > 200:
            results.remove(existing)
```
`results` is a copy-on-write list shared by both threads and the render thread. A result that is not re-validated stays until the block changes or the player moves 200+ blocks away,
so blocks outside the current radius persist (the secondary 5-block scanner keeps nearby results fresh within the 50 ms cycle).
Cost note: the loop is `(2n)^3` block reads per cycle (1,000,000 for `Range` 50, 8,000,000 for 100); a Rust port should scan section-wise
instead (iterate loaded chunk sections within `Range`, compare palette entries first) and keep the same observable result.
The `Only caves` neighbour test on 26.x must use the modern equivalent of the legacy id list: air (all three air blocks), water, lava, cobweb... keep the original set:
`air, water, lava, cobweb` (legacy ids 0, 8/9, 30). Open question below.
The legacy-only `SearchBlockChunkScanner` path (1.8.9, every 1000 ms, chunk section char arrays) is not used on 26.x.

### Per-frame render (`EventRender3D`)

```
if resultRefreshTimer >= 50 ms: updateSearchResults() (no-op on 26.x, 1.8.9 only); reset
state: depth off, depth write off, blend on, line width 1.5
// vertical origin is the camera's y (renderY + (camera.y - renderY)), x and z use the interpolated render position
for r in results:
    if !r.enabledFlag (block entry disabled) or r.blockId == 0: skip
    drawBoxOutline(unit cube [r.x - cam.x, r.y - cam.y, r.z - cam.z] + 1, colour = r.searchBlock.color)
```
Colour is the search block's ARGB colour (alpha honoured). The instanced renderer (`RenderBatchState`, up to 4096 instances, doubling capacity) draws the same 12 edges per
instance; it is used when the buffered renderer is on and not (1.21.11 with Fabric). Output is identical: wire cube per result.
Use as many `lines` as the host allows per frame; there is no per-frame cap in the original except the instance buffer growth.

### Tracers (`EventRenderTracers3D`, only when `Use tracers`)

For every result with `enabledFlag`, `blockId != 0` and its search block's `tracersEnabled`: `drawLine3D(start, blockCentre - cameraPos, width 2.0, searchBlock.color)`
with `blockCentre = (x + 0.5, y + 0.5, z + 0.5)` and `start` computed exactly as in Tracers (camera look direction, minus eye height).
See [Tracers.md](Tracers.md) section 3.

### `removeSearchBlock` / add

Removing a block entry from the list clears all results immediately. Adding one only starts matching on the next scanner cycle.

### Dropped branches

1.8.9 chunk-array scanner (`SearchBlockChunkScanner`, 1 s cycle, legacy block id/meta nibbles, `markAirBlocks`), single-threaded `searchResults` `ArrayList`, 1.7.10 eye-height start offset,
1.21.11 + Fabric non-instanced fallback (same output).

## Effects on the game

Draws only. Spawns two background threads (a port should use one async scan task, not per-block host calls from another thread).

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| scan loop thread | `client_tick_pre`/`post` slices, or a worker with a snapshot of chunk data | unconfirmed |
| block read at a position | host block-state accessor (bulk section access preferred) | unconfirmed |
| `EventRender3D` | `render_level_stage`, `WorldDrawContext::lines` | unconfirmed |
| `EventRenderTracers3D` | `render_level_stage`, `WorldDrawContext::lines` | unconfirmed |
| `block_render_visibility` | unrelated (that is XRay) | n/a |

## Native route

None expected for drawing. If the host has no cheap bulk block read, a native accessor over `LevelChunkSection` palettes is needed for `Range` > 20.

## Original names

`SearchProcessor` = block scanner thread (`X(bool)` = set only-caves, `n()` start, `w()` stop, `h` = has adjacent air, `X(x,y,z)` find result, `S` = find block entry);
`SearchBlock` = block list entry (`b` = matches, `M()` id, `i()` meta, `W()` tracers on, `T()` enabled, `B()` colour); `SearchResultData` (extends `HSBData`: `F/O/D` = x/y/z, `N` = block id, `Q` = enabled flag);
`RenderBatchState` = instanced cube renderer. `Mod.v(50L, true)` registers the scheduled action (`onScheduledAction`).

## Open questions

- Which block set means "air" for `Only caves` on 26.x (original numeric ids are meaningless on 26.x): assume air, cave air, void air, water, lava, cobweb.

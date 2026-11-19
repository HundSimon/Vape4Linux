# Xray

Java: `module/world/XRay.java`
Category: world (blatant)
Wave: 3

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Opacity` | none | number | 60 | 0..255, step 1, format `#` | always |
| `Cave Mode` | none | boolean | `false` | "Only shows ores that are exposed to air." | always |
| `xray-blocks` (display "Xray Blocks") | none | list (optional-limit) of block names, allow-list style | `Gold Ore`, `Iron Ore`, `Diamond Ore`, `Emerald Ore`, `Lapis Lazuli Ore`, `Gold Block`, `Iron Block`, `Diamond Block`, `Emerald Block`, all enabled | any block name | always |

Module name `Xray`, colour `(int)-2807609302372515841` = `0x0000FFFF` (0,255,255), description "Renders whitelisted blocks through walls." Blatant mod flag set (`isBlatantMod`).

## Behaviour

Target set: every client tick rebuild `block_ids` from the enabled entries of `xray-blocks`: name lower-cased with spaces replaced by `_` is looked up as a block id (`Block.t(name)`); unknown names are ignored. (`lapis_lazuli_ore` is not a modern block id; the modern name is `lapis_ore`. Accept both names. Deepslate variants are not included in the default list.)

On enable (player present): remember `gamma = options.gamma`, set gamma to `10.0` (fullbright), mark `needs_reload`, then `refreshWorldForOpacity`.
On the next `EventPreRenderTick` with `needs_reload`: reload the world renderer (`loadRenderers`) once.
On disable: reload renderers on the next render-world-pass drain, restore gamma.
Changing `Opacity` while enabled: if the new value differs from `last_opacity`, mark the block range `[px - 4000, 0, pz - 4000]..[px + 4000, 300, pz + 4000]` for render update and store `last_opacity`.

Rendering rules while enabled (all are renderer-level decisions):
- chunk render rebuild events are cancelled (chunks are not rebuilt with vanilla faces while the module is on; the reload at enable produces the replacement geometry);
- block model and fluid rendering are cancelled for blocks (`EventBlockModelRender`, `EventBlockFluidRender`) so non-target blocks and all fluids are not drawn;
- layer decision (`EventBlockLayerOverride`): cancelled for every block; if the block is a target, `should_render = true` (it is drawn, in the translucent layer);
- layer render (`EventBlockLayerRender`): target block: cancelled; renders only in the translucent layer (`should_render = true` there, false in others);
- block colour opacity (`EventBlockRenderColorOpacity`): alpha = `int(Opacity)` (0..255) for all rendered blocks;
- face culling (`EventBlockShouldRender`): for target blocks the side check is cancelled (all six faces render) when `Cave Mode` is off; with `Cave Mode` on vanilla culling applies, so only faces next to air/transparent blocks draw (exposed ore);
- ambient occlusion (`EventBlockRenderBounds`): target blocks render all faces (`setRenderAllFaces(true)`), non-target false.

Handlers for these events are not annotated in Java; they are called from native hooks (one event class each in `event/impl`).

## Effects on the game

Changes `gamma`, reloads the world renderer on enable/disable, and marks a large area dirty when opacity changes. No packets.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| XRay block events | `block_render_visibility`, then `ClientHost::refresh_render_visibility` | unconfirmed (guide says verify) |
| gamma | `ClientHost` option setter | unconfirmed |
| `EventPreTick` / `EventPreRenderTick` | `client_tick_pre` / render-start | unconfirmed |
| opacity, translucent layer, all-faces | no hook in the guide table | unconfirmed |

## Native route

Likely for opacity and translucent layer; `block_render_visibility` can decide visibility per block but not alpha. Targets: block render layer selection and the block alpha used in the chunk mesh. Open question: whether `block_render_visibility` also gets a face/side argument for Cave Mode.

## Original names

`MODULE_ID_KEY` = module colour; `EventBlockLayerOverride` / `EventBlockLayerRender` / `EventBlockShouldRender` / `EventBlockRenderBounds` / `EventBlockRenderColorOpacity` / `EventBlockModelRender` / `EventBlockFluidRender` / `EventChunkRenderRebuild` = renderer hooks; `Minecraft.O().loadRenderers()` = reload all chunks; `gameSettings.b()/y()` = gamma get/set.

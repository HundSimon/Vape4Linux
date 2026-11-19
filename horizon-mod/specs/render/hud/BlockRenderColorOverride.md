# Hit Color

Java: `module/render/hud/BlockRenderColorOverrideHudModule.java`
Category: render (Game group)
Wave: 3

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Color` | none | colour | (255, 0, 0, 127) | RGBA | always |

Module name `Hit Color`; description "Changes the color of damaged entities". Class name is a misnomer; it recolours the red hurt tint.

## Behaviour

On `EventBlockRenderColorOverride` (fired while a living entity is drawn with the hurt overlay): set the overlay colour to
`(r/255, g/255, b/255, a/255)` of the value (`EventBlockRenderColorOverride.setColor`). Vanilla hurt tint is red with
alpha about 0.3 (`OverlayTexture`), so this replaces that colour for all entities hurt this frame.

## Effects on the game

Only changes the render colour; no input.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventBlockRenderColorOverride` | `render_living_pre` / `render_player_pre` may expose a colour; otherwise none | unconfirmed |

## Native route

Probably needed: the hurt overlay colour is baked into the entity render's overlay-coords argument. Target: the function that
builds `OverlayTexture.pack` for living entities; the mixin substitutes the hurt-tint colour. Open question: check if
`render_living_pre` can set an overlay colour.

## Original names

`EventBlockRenderColorOverride` = hurt/overlay colour event, name is a leftover from block-render days.

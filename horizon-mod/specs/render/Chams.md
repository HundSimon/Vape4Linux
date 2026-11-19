# Chams

Java: `module/render/Chams.java` (no sibling package)
Category: render
Wave: 3 until Horizon is shown to expose a depth override for a player model (see Native route); wave 1 for the flat-colour variant if `render_player_pre` can re-submit the model

Shared helpers: [_shared.md](_shared.md).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Hide Bots` | none | bool | false | "Doesn't apply chams on bots." | always |
| `Colored` | none | bool | false | "Colors entities." | always |
| `Colored-Visible Color` | none | color | rgb(255,0,0) alpha 255 | | Colored on |
| `Colored-Color Behind Walls` | none | bool | true | "Renders a different color when players are behind walls." | Colored on |
| `Colored-Color Behind Walls-Invisible Color` | none | color | rgb(255,255,0) alpha 255 | name is "Invisible Color" but it is the occluded colour | Colored on and Color Behind Walls on |

Registration order: Hide Bots, Colored, Visible Color, Color Behind Walls, Invisible Color.

## Behaviour

Applies to every player model except the local player (`LocalPlayer` class `z5`), reserved/synthetic entities
(`ClientSettings.isReservedEntity`), and bots when `Hide Bots` is on. Does nothing while ESP is enabled in Outline mode (never on 26.x).

### Colored off (see-through)

Around every player model draw:
- `render_player_pre`: enable polygon offset fill and set `glPolygonOffset(1.0, -2500000.0)`. The model is drawn with a huge negative depth bias, so it
  passes the depth test against anything behind it and is drawn over walls (textures, lighting unchanged).
- `render_player_post`: disable polygon offset fill, `glPolygonOffset(1.0, 2500000.0)` (reset bias).
Effect: players render through blocks with their normal skin.

### Colored on (flat colour, two passes)

In `render_player_pre` for a non-local player (the vanilla draw of that model is replaced; the vanilla model is later
hidden by marking the entity invisible for the rest of that call, see below):

```
renderingChamsPass = true
setup: depth test OFF, texture OFF (flat colour), lighting OFF
pass OCCLUDED (renderPass = 1):
    colour = Color Behind Walls ? Invisible Color : Visible Color
    re-render the same model at the same position with that flat colour (all layers/armor suppressed)
setup: depth test ON
pass VISIBLE (renderPass = 2):
    colour = Visible Color; texture OFF
    re-render the model again
renderingChamsPass = false; renderPass = -1
restore: depth on, texture on, lighting on, colour white
if the player is not invisible: set invisible = true (stored in temporarilyInvisiblePlayer) so vanilla's own draw after this event is skipped
```
`render_player_post`: if `Colored` and a player was made invisible, set `invisible = false` again and clear the field.
Interpolated yaw passed to the inner render: `prevYaw + (yaw - prevYaw) * partial`.
While `renderingChamsPass` is true:
- `EventPreRenderLiving` for every non-viewer entity is cancelled (the inner pass must not trigger nested living renders such as passengers);
- `EventPreRenderPlayerSpec` (the spectator-style render) is cancelled for non-local players;
- `EventSetArmorModel` is cancelled with result 0 (no armor layer);
- `EventPreRenderEntity` for a non-local player applies the flat colour (occluded pass: Invisible Color if Color Behind Walls else Visible Color; visible pass: Visible Color).

On 26.x the colour is the `ColorValue` including its alpha (the alpha is used as the model tint alpha).

### Dropped branches

1.7.10 (`PASS_LEGACY` third pass, layer-renderer list save/restore), polygon-offset path is valid in 1.8-1.20 GL pipelines. On 26.x the render
pipeline is the GPU abstraction (Blaze3D); a raw `glPolygonOffset` has no effect, so the see-through variant needs a render pipeline with
depth bias or `depthFunc = ALWAYS` (see Native route).

## Effects on the game

Draws only. Temporarily toggles the player's invisible flag on the client entity during render.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRenderPlayerPre`, `EventPreRenderLiving`, `EventPreRenderPlayerSpec` | `render_player_pre`, `render_living_pre` | unconfirmed |
| `EventRenderPlayerPost` | `render_player_post` | unconfirmed |
| `EventSetArmorModel`, `EventPreRenderEntity` | no direct hook known | unconfirmed |
| depth override / flat tint of a player model | `register_render_pipelines` (custom pipeline with depth func ALWAYS) | unconfirmed |
| `Entity.setInvisible` | host entity write | unconfirmed |

## Native route

Probably needed. The see-through effect needs the player model drawn with depth testing disabled or a depth bias, which a mixin
on the player's `submit`/render call (or a custom render pipeline plus a hook that lets the mod re-submit the model with it) provides.
Check `cargo horizon-mod hooks render_player` for a way to replace the render type; if absent, move to wave 3 and mixin the player
model submit to swap its render pipeline for a no-depth one, run it twice (occluded colour, then visible colour with normal depth).

## Original names

`PASS_OCCLUDED = 1`, `PASS_VISIBLE = 2`, `PASS_LEGACY = 3` (1.7.10 only), `PASS_NONE = -1`. `RenderUtils.w(color)` = set GL colour.
`player.q(bool)` = `setInvisible`; `player.j()/J()` = previous/current yaw. `occludedColor` field = value `Invisible Color`. `event.getRenderer().doRender` = vanilla player renderer draw.

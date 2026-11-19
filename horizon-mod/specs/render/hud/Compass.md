# Compass

Java: `module/render/hud/CompassHudModule.java`, frame `CompassHudFrame.java`, `CompassStripComponent.java`
Category: render (HUD group)
Wave: 1

Common rules: [_shared.md](_shared.md).

## Values

Only `Render background` (shared). Module name `Compass`; description "Shows a compass indicating your direction". Frame id `CompassFrame`, size `308 x 30`.

## Behaviour

```
heading = wrap(player.yaw % 360 into [-180,180]) + 180        // 0..360; yaw 0 (south) -> 180
```
Each frame (player must exist):

1. Clip region `(x, y - 10, 308, 40)` (`RenderUtils.m`; pop at end).
2. Strip: `start = heading - 70`, `end = heading + 70`; `spacing = (308 + 4) / 1400 * guiScaleFactor`; `tx = x * guiScaleFactor`.
   ```
   h = start
   while h < end:
       a = trunc(h*10)/10
       tx += spacing; tick(tx, a)
       tx += spacing; tick(tx, a + 0.1)
       h += 0.2
   ```
   so 140 degrees are laid over about 308 px with ticks every 0.1 degree; only whole multiples of 5 draw.
3. `tick(tx, a)`: normalise `a<0 -> 360 + a`, `a>359 -> 360 - a`, `a = abs(a)`; `ty = y*scale + L*scale/2`.
   - `a % 45 == 0`: sprite `compassbigpoint` 7x10 at `(tx, ty - 6)` white (alpha rule); when background is off draw a black (0,0,0,100) copy first as shadow.
   - else `a % 5 == 0`: sprite `compasssmallpoint` 7x8 at the same spot, shadow (0,0,0,50).
   - label: if `a % 45 == 0` cardinal text `N NE E SE S SW W NW` for 0,45,...,315, centred on `tx` at `ty`, font 0.7 bold, white;
     else if `a % 15 == 0` the degree number, font 0.7 regular, colour `J.Z` (163,163,163). Without background all labels use (230,230,230) bold with shadow (0,0,0,150).
4. Centre arrow: sprite `compassarrow` scale 0.5, at `(x - 5 + 2.3 + 154, y - 2.5)`, foreground colour.
5. Heading number `int(heading)` font 0.8 bold, centred at `x + 154 + 2.3`, y `y - 8`, colour (230,230,230) with shadow (0,0,0,180).

Open question: tick x uses `x * guiScaleFactor` while the clip uses unscaled GUI px; verify scale handling in game.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| `player.yaw` | local player rotation via `ClientHost` | unconfirmed |
| sprites `compassbigpoint`, `compasssmallpoint`, `compassarrow` | `DrawContext::sprite` from `assets/` | unconfirmed |

## Native route

None.

## Original names

`player.J()` = yaw; `ImageRenderer.drawRes` = sprite draw; `CompassStripComponent.J.Z` = theme grey.

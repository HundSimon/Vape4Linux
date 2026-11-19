# FPS

Java: `module/render/hud/FpsDisplayHudModule.java`, frame `FpsDisplayHudFrame.java`
Category: render (HUD group)
Wave: 1

Common rules: [_shared.md](_shared.md).

## Values

Only `Render background` (shared). Module name `FPS`, frame id `FpsFrame`, size `50 x 20`. Description "Shows your current frames per second".

## Behaviour

Text `"<fps> FPS"` (`Minecraft.l()` = game FPS counter), font scale 1.2 bold, centred in the frame:
`x = (int)(fx + 25 - w/2)`, `y = (int)(fy + 10 - h/2)`. With background: plain foreground colour; without: foreground plus shadow (0,0,0,128) through the alpha rule.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| `Minecraft.l()` FPS | `ClientHost` fps accessor | unconfirmed |

## Native route

None.

## Original names

`Minecraft.l()` = `getFps` (mapped `U.L()`).

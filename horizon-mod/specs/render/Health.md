# Health

Java: `module/render/Health.java`; list drawn by `ui/click/frame/impl/hud/ActiveModuleStackFrame.java` (frame name `CenterScreenManager`)
Category: render
Wave: 1

## Values

None. Module name `Health`, description "Displays your health in the center of your screen." Module colour int `-21075` = `0xFFFFADAD`. No default key.

## Behaviour

While enabled the module is registered in the centre-screen stack (`ActiveModuleStackFrame.addModule` on enable, `removeModule` on disable).
Every frame the stack asks `getModuleDisplayInfo()`:

```
if no player: null (skipped)
hearts = player.health / 2.0
if player.absorption > 0: colour_code = "§6", hearts += player.absorption / 2.0
else colour_code = "§c"
text_health = format("#.#", floor((hearts + 0.25) / 0.5) * 0.5).replace(".0", "")     // rounds to nearest half heart (+0.25 bias), up to 1 decimal
label   = text_health + " " + colour_code + "❤"
colour  = hearts >= 7 -> (2,190,58) ; hearts > 4 -> (255,249,18) ; else (255,20,20)
info = {label, colour, description: text_health, suffix: none}
```
The label colour applies to the whole line; the heart glyph has its own `§` code.

Stack drawing (`renderStack`, runs every frame; the frame is visible only if the stack is non-empty and (Vape GUI input is on or the main GUI stack is active... in practice always during play)): 
```
centre_x = gui_width / 2,  y = gui_height / 2 + 10          (26.x: framebuffer/4 divided by guiScaleFactor, + 10)
show_module_name = entries.count > 1
for each entry in registration order:
    text = info.label
    width_text = info.description ?? text
    x = centre_x - ceil(width(width_text) / 2)
    if show_module_name: text += info.suffix ?? " §7(" + module.name + ")"
    draw text at (x + 1, y) with shadow in info.colour
    y += font_height(text) + 4
```
Font on 26.x: Vape smooth font scale 1.0 (`FontManager.p(1.0)`); vanilla font is an acceptable first version.
(The stack is shared with every module that shows a centre-screen readout; other specs reuse it.)

Version branches dropped: pre-26.1 vanilla font path (`drawStringWithShadow`).

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| centre-screen stack draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| local player health, absorption | `ClientHost` player queries | unconfirmed |

## Native route

None.

## Original names

`player.w$src$F` = health, `player.p()` = absorption amount; `ModuleDisplayInfo(label, colour, description, suffix)`.

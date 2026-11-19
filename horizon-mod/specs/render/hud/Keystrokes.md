# Keystrokes

Java: `module/render/hud/KeystrokesHudModule.java`, frame `ui/click/frame/impl/hud/KeystrokesHudFrame.java`, `KeystrokesKeyComponent.java`, `KeystrokesCpsCounterComponent.java`
Category: render (HUD group)
Wave: 1

Common rules: [_shared.md](_shared.md).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Key Style` | none | mode | `Keyboard` | `Keyboard`, `Arrow` | always |
| `Mouse Style` | none | mode | `Button` | `Button`, `Icon` | always |
| `Show Spacebar` | none | boolean | `true` | | always |
| `Show CPS Only` | none | boolean | `false` | | always |
| `Render background` | none | boolean | `true` | | hidden while `Show CPS Only` is on |

Module name `Keystrokes`, frame id `KeystrokesFrame`. Description "Shows when your movement keys or mouse buttons are pressed / As well as mouse clicks per second".

## Behaviour

Keys shown: forward, left, backward, right (the player's movement key bindings), left and right mouse (attack / use bindings) and the jump binding as the spacebar bar.

Key state machine per key: `pressed` (bool), `released` (bool, starts true). On a transition to pressed: start the fade-in (`press()`),
`released = false`. On a transition to released: `release()` (fade out), `released = true`. Colours fade linearly over 50 ms:
background `(20,20,20,180)` to `(255,255,255,255)`; text `(255,255,255)` to `(20,20,20)`.

Inputs:
- `EventKeyPress(key, down)`: match against each binding's key code (translate legacy codes only below 1.16.5; on 26.x codes are already GLFW).
- `EventMouseButton(button, state)`: match bindings by mouse button (GLFW codes, binding value + 100 on legacy; on 26.x compare directly).
- Synthetic attacks (`SyntheticAttackRequestEvent`, highest priority, ignored if cancelled or a screen is open): press left-mouse key for 25 ms, record a left click for the CPS counter.
- When Vape GUI input is enabled, all keys are released; when it is disabled again, key states are re-read from the physical keys.
- A mouse press with no screen open adds a click to the CPS counter (`recordClick`).

CPS counter: two queues of expiry times; click at `t` stores `t + 1000 ms`; `cps(button)` drops entries `< now` and returns the size. Buttons 0 (left) and 1 (right).

Layout (frame `x, y`):
```
size: CPS only: 75 x 20
      otherwise width = 54 (+48 if Mouse Style = Icon), height = (Icon ? 40 : 72) + (Show Spacebar ? 14 : 0)
keys_y = (Icon ? y + 4 : y + 2)
keys (all 17 x 17): forward (x+19, keys_y-2); left (x, keys_y+19); backward (x+19, keys_y+19); right (x+38, keys_y+19)
spacebar: (x, keys_y + 39.5) size 55.25 x 11; extra indicator bar 30 x 1.5 centred at y+2 of the key, text colour alpha 10 %
mouse origin: Button style -> (x, keys_y + 40);  Icon style -> (x + 61, keys_y - 6);  both +14 y when the spacebar shows
Button style: left (mx, my) 26.35 x 16; right (mx + 28.35, my) 26.35 x 16, labels "LMB"/"RMB"
Icon style: sprites lmb at (mx - 2, my), rmb at (mx + 18, my), mmb at (mx - 2 + 21.5, my + 7) scale 0.216, scale 0.75 for lmb/rmb
CPS counter at (mx, my + (Icon ? 22 : 17)), width 55 (40 in Icon style), height 10
```
Key cell: rounded rect `(x, y - 0.5, w, h + 0.5)` radius 3, colour = background animation through the alpha rule, drop shadow `J.u` shown while pressed. Label: key name font 0.9 bold centred at `x + w/2.5`, `y + 3`, colour = text animation. In `Arrow` style the four movement cells draw sprites `up`, `left`, `down`, `right` 4.4 x 4.4 at `(x + w/2.5 - 4, y + 2)` instead of a letter.

CPS counter drawing, normal: when `Render background` is false draw a rounded rect `(x, y + 2, width, 12)` colour (20,20,20,180) radius 3; divider rect at `(x + width/2, y + 4, 1 x 9)`; left count at `(x + 5, y + 3)`, right count right-aligned at `x + width - 5`; font 1.0 regular, colour `J.A` (209,209,209). CPS only mode: box `(x, y, 10 + w("CPS") + 1.5 + 8, 12)` (0,0,0,100) when background on; number right-aligned to `x + 11`, text `CPS` at `x + 12.5`, `y + 2`; without background the text has a shadow.

## Effects on the game

None. Read only.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventKeyPress` | `input_key` / `key_mapping_pre` | unconfirmed |
| `EventMouseButton` | `mouse_button_pre`, `mouse_button_post` | unconfirmed |
| `SyntheticAttackRequestEvent` | internal action queue event | unconfirmed |
| frame draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |

## Native route

None.

## Original names

`KeystrokesMouseButtonComponent` = key cell subclass used for mouse and spacebar; `ColorAnimation(duration_s, start, end)`;
`gameSettings.Y/s/x/g/F/b/O` = forward, back, left, right, attack, use, jump bindings.

# Potion Status

Java: `module/render/hud/PotionEffectsHudModule.java`, frame `ui/click/frame/impl/hud/PotionEffectsHudFrame.java`
Category: render (HUD group)
Wave: 1

Common rules: [_shared.md](_shared.md).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Show Positive Effects` | none | boolean | `true` | | always |
| `Show Negative Effects` | none | boolean | `true` | | always |
| `Render background` | none | boolean | `true` | | shared |

Module name `Potion Status`, frame id `PotionStatusFrame`. Description "Shows your currently active potion effects".

## Behaviour

State: `max_duration[effect_id]` map (initial duration seen, ticks), `max_text_width`.

Each frame (player must exist):
```
effects = player active effects; if empty and !gui_input_enabled: preview = [speed 6500, slowness 5000, fire resistance 1000] ticks
   with max_duration preset to 10000 each
if effects empty: clear max_duration; return
y = frame.y; row_height = 30; max_text_width = 0; font 0.85 bold (Noto if unicode language)
for e in effects:
    hidden = (!negative && !ShowPositive) || (negative && !ShowNegative)      // negative = effect category is harmful
    max_duration[e] = max(max_duration[e] or 0, e.duration)                   // re-seen longer => new max
    drop max_duration entries for effects no longer active (and for hidden ones)
    if hidden: continue                                                        // takes no row
    pct = e.duration / max_duration[e] * 100
    time_colour = pct > 50 -> B green (5,134,105); 25 < pct <= 50 -> I orange (236,129,44); pct <= 25 -> d red (250,50,56)
    ring at (x + 6, y + 6): ring_colour same thresholds; dark track circle radius ~10.6 colour (0,0,0,200);
        full (pct 100): complete ring radius 11 thickness 2.5; else arc radius 11 thickness 2, from 270 deg, sweeping -(360 * pct/100) deg
    divider rect (x + 30, y + 10, 11.5 x 2) white alpha 51
    name = localized effect name at (x + 35, y + 9) foreground
    duration text "mm:ss" (ticks/20; minutes and seconds zero padded) at (x + 35, y + 17) colour time_colour, shadow (50,50,50,150)
    effect icon 14 x 14 at (x + 9, y + 10), editor opacity
    max_text_width = max(max_text_width, w(name), w(duration text))
    y += 30
```
Frame size: `A = 40 + max_text_width`, `L = effectCount * 30 + 2` where effectCount = size of `max_duration` map; with an empty map `L = 0` in play and `20` in the editor (gui input enabled is read as "not preview": `inputEnabled ? 0 : 20`).

Version branches dropped: 1.8-1.16 potion id lookups; 26.x uses the effect registry holder, category harmful = negative, name = translated effect name.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| active effects (id, duration ticks, harmful) | local player effects via `ClientHost` | unconfirmed |
| effect icon | `DrawContext::sprite` using the vanilla mob-effect sprite | unconfirmed |

## Native route

None.

## Original names

`PotionEffect.k()` = duration, `.C()` = id; `GuiRenderPrimitives.m` = full ring, `.p` = arc; `Potion.n()` = isBadEffect.

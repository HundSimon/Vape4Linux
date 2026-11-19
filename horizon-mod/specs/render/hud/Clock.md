# Clock

Java: `module/render/hud/ClockHudModule.java`, frame `ui/click/frame/impl/hud/ClockHudFrame.java`
Category: render (HUD group)
Wave: 1

Common rules: [_shared.md](_shared.md).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Clock Type` | none | mode | `Analog` | `Analog`, `Digital` | always |
| `Show date` | none | boolean | `true` | | `Clock Type` = Digital |
| `24 Hour Time` | none | boolean | `false` | | always |
| `Render background` | none | boolean | `true` | | always (shared) |

Module name `Clock`. Description "Draws a clock with the current real-world time". Frame id `ClockFrame`.

## Behaviour

Uses local wall-clock time (`LocalTime.now()`). Helpers:

```
hour_text   = hour (24h) or, if !24h: hour>12 -> hour-12, hour==0 -> 12; zero-padded to 2 digits
minute_text = minute zero-padded to 2
meridiem    = hour >= 12 ? "pm" : "am"      (real hour, 0..23)
weekday     = short day name, lower case ("mon")
date(spaces) = pattern "MM / dd" if the system zone id contains "America" else "dd / MM"; without spaces: "MM/dd" or "dd/MM"
```

Digital: size `A = 70 (+24 if Show date) (+12 if !24h)`, `L = 32`. Fonts: time scale 3.0, detail scale 1.0.
```
hour_text   at (x - w(hour_text) + 30, y + 2)
colon: small rect at (x + 34, y + 15) size 2 wide
minute_text at (x + 39, y + 2)
if !24h: meridiem at (x + 39 + w(minute_text), y + 18)
if Show date:
    d = date(spaces)  at x_d = x + A - w(d) - 6,   y + 7
    weekday           at x_d + w(d) - w(weekday), y + 15
```

Analog: size `70 x 65`. Fonts: time 2.8, detail 0.85. Centre `(cx, cy) = (x + A/2, y + L/2)`.
```
ticks: for t in 0..24, skipping t in {8,9,10,14,15,16,20,21,22}:
    angle = t*15 deg - 90 deg; p = (cos*25 + cx, sin*25 + cy); draw rect at (p.x - 1, p.y) size 0.5 x 1  (foreground)
hand angle = int(hour_text)*30 + int(minute_text)/2   (degrees clockwise from 12)  // uses the displayed hour
hand end = (cos(a - 90deg)*26 + cx, sin(a - 90deg)*26 + cy); line width 1.8 from centre, colour J.O (6,161,126) via alpha rule
hour_text   at (x - w + 28, y + 5)           (time font)
minute_text at (right - w - 5, bottom - h - 8)
weekday     at (x + 10, bottom - h - 16)     (detail font)
date(no spaces) at (x + 10, bottom - h - 8)
if !24h: meridiem at (right - w - 5, y + 5)
```
All text uses the foreground colour. Updates every frame.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| wall clock | `std::time` / chrono local time (mod side) | n/a |

## Native route

None.

## Original names

`ClockHudFrame.drawClockTicks`, `getMeridiem`; `GuiRenderPrimitives.V` = small rect, `u` = line.

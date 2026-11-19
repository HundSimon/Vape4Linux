# Scoreboard

Java: `module/render/hud/ScoreboardHudModule.java`, `ScoreboardVisibleScorePredicate.java`, frame `ScoreboardHudFrame.java`, events `event/impl/EventScoreboardObjectiveRender.java`, `EventScoreboardScores.java`
Category: render (HUD group)
Wave: 3 (replaces vanilla sidebar drawing)

Common rules: [_shared.md](_shared.md).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Show score numbers` | none | boolean | `false` | | always |
| `Replace scoreboard text` | none | string map (keys "Find text", values "Replace with"), base64 encoded | empty | | always |
| `Render background` | none | boolean | `true` | | shared; the frame itself never draws the generic background (`shouldRenderHudBackground` is false), the value is passed to the sidebar renderer instead |

Module name `Scoreboard`, frame id `Scoreboard`. Description "Allows you to edit the Minecraft scoreboard".

## Behaviour

On enable: lock scores (`EventScoreboardScores.setLocked(true)`); on disable unlock. While locked, the vanilla sidebar draws no scores (the score-list event is answered with an empty list) and the module draws its own.

Vanilla's sidebar draw call hands over the objective: `updateObjective(obj)` stores it and resets a 10 s timer; the event is cancelled when the module is enabled so vanilla draws nothing.

`renderScoreboard(x, y, drawBackground)` (called by the frame every frame; returns `(width, height)`; the frame sets `A = width + 2`, `L = height`):
```
if objective == null: return (0,0)
if game paused or 10 s without updateObjective: objective = null; return (0,0)
scores = objective scores with owner not null and not starting with "#" (read with the lock briefly lifted)
if more than 15: keep the last 15 (skip count - 15)
text(score) = teamFormatted(owner)      (team prefix + name + suffix)
width = max( font.width(objective title), max over scores of width(text + ":" + (ShowNumbers ? " §c" + score : "")) )
n = scores.count; rowH = font height (9)
bottom = int(y + n*rowH) + 8; left = int(x) + 1
for i in 1..=n, in the order returned (iteration order):
    row_y = bottom - i*rowH
    name = text; for each (find, repl) in map: name = replace_text(find, name, repl)
    if drawBackground: rect (left - 2, row_y, left + width - (left - 2), rowH) colour 0x50000000
    draw name at (left, row_y) white
    if ShowNumbers: draw "§c<score>" right-aligned at (left + width - w, row_y), colour 3648127 (0x37AA7F); see note
    if i == n:  title = objective title with replacements
        if drawBackground: rect (left - 2, row_y - rowH - 1, width + 2, rowH) 0x60000000 and rect (left - 2, row_y - 1, width + 2, 1) 0x50000000
        draw title centred: x = left + width/2 - w(title)/2, y = row_y - rowH, white
height = n * rowH + 5
```
Colour constant `3648127` = `0x37AA7F`; but the number text is prefixed with `§c` (red) in the string, so the colour code wins on 1.8; on 26.x the component text is drawn with `-1`. Draw numbers red.

`replace_text(search, formatted, replacement)`: case-insensitive match of `search` against the text with `§x` codes and any char `> 1000` stripped; if it matches, locate start and end indices in the *formatted* string by walking it, matching chars one by one and skipping `§` plus the following char once a match started; the span `[start, end]` is replaced by `replacement` (once, first match). If `end <= start` or no match the text is unchanged. Empty search never matches; keep the Java quirk that a one-char match (`end == start`) is not replaced.

Version branches dropped: 1.8 string drawing with shadow (`drawString`); on 26.x the lines are drawn from the team component (`fontRenderer.J(matrix, TextComponent(team, owner), ...)`, colour -1) and the title from the objective's display-name component, so replacements are only applied to the legacy string path. Open question: on 26.x replacements are computed but the component is drawn unchanged; decide whether the Rust port should apply them to the rendered text (recommended).

## Effects on the game

Cancels the vanilla sidebar draw; empties the score list while enabled.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventScoreboardObjectiveRender` (cancel) | no hook in the guide table; look for a sidebar/gui layer hook (`register_gui_layers` can hide a vanilla layer?) | unconfirmed |
| `EventScoreboardScores` | none | unconfirmed |
| frame draw | `gui_layer_draw` | unconfirmed |
| objective, scores, team formatting | `ClientHost` scoreboard queries | unconfirmed |

## Native route

Probably needed unless Horizon exposes the sidebar as a hideable GUI layer: mixin on the vanilla sidebar render (cancel at head). Check `hooks scoreboard`.

## Original names

`ScoreboardVisibleScorePredicate` = filters `#`-prefixed owners; `EventScoreboardScores.setLocked`; `boolean_r()` on the module = "is enabled".

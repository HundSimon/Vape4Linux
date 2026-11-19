# Text GUI (array list)

Java: `module/none/TextGuiSettings.java`, `TextGuiSettingsFrame.java`, `module/none/textgui/TextGuiModuleWidthComparator.java`; drawing in `ui/click/frame/impl/TextGuiOverlayComponent.java`, `TextGuiModuleComparator.java`, `TextGuiModuleRenderState.java`
Category: none (settings module, `ConfigSettingsModule`)
Wave: 1

Common HUD rules (alpha rule, fonts, accent colour): [../render/hud/_shared.md](../render/hud/_shared.md).

## Values

Module name `Text GUI`. Not toggled as a module: it is a settings holder whose frame (`Text GUI`) is the array list. The list is on when the
frame is visible (HUD editor / quick-action toggle `QuickActionsFrame`). Value order as added:

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Sort` | none | mode | `Length` | `Length`, `Alphabetical` | always |
| `Color Mode` | none | mode | `Module color` | `Module color`, `Match GUI color`, `Custom color` | always |
| `Text GUI color` | none | colour | (206, 7, 7) | RGB | `Color Mode` = `Custom color` |
| `Suffix mode` | none | mode | `Basic` | `Basic`, `Extended`, `None` | always |
| `Click disable` | none | boolean | `false` | tooltip "Click modules in text gui to toggle them" | always |
| `Shadow` | none | boolean | `true` | | always |
| `Animations` | none | boolean | `true` | | always |
| `Watermark` | none | boolean | `false` | | always |
| `Render background` | none | boolean | `true` | | always |
| `Hide modules` | none | boolean | `false` | | always |
| `module-show-blacklist` (display "Hidden Modules") | none | list (optional-limit), entries `{value, enabled}` | `ESP`, `NameTags`, `StorageESP` | module names, compared case-insensitively | `Hide modules` on |
| `Rescale` | none | boolean | `true` | | always (no effect found in the draw code; kept for profiles) |
| `Scale` | none | number | 1.0 | 0.1..2.0 step 0.1, format `#.#` | always |
| `Add custom text` | none | boolean | `false` | | always |
| `Custom text` | none | string, base64 encoded in JSON | empty | `&` is turned into `§` | `Add custom text` on |
| `Set custom text color` | none | boolean | `false` | | `Add custom text` on |
| `Color of custom text` | none | colour | (206, 7, 7) | RGB | `Set custom text color` on |
| `Smooth font` | none | boolean | `true` | registered after the others; not in the GUI order | always |

## Behaviour

### Which modules are listed

```
entries = all modules m where m.enabled && m.guiColor != 0 && m.category != NONE && !m.is_utility
          && !(Hide modules && Hidden Modules.matches(m.name))
```
`guiColor` is the colour int passed to the `Mod` constructor (0 hides). All HUD modules in `render/hud` and settings modules use 0 or category NONE, so
they never show. Entry text: `name` then optional suffix, `suffix = m.getSuffixForMode(index)` with index 0 Basic, 1 Extended, 2 None; mode 0 uses the
module's simple suffix (module-specific, for example the active mode name), mode 1 the detailed suffix falling back to the simple one, mode 2 empty. Default
suffixes are empty strings, modules override them.

### Sorting (every frame)

```
Alphabetical: ascending by name, Java String.compareTo (case-sensitive, UTF-16 order)
Length:       descending by width = w_main(name) + w_small(suffix.is_empty ? "" : suffix + " ")      (stable sort)
```
`w_main` is the main font at `(int)(16 * s)` px, `w_small` the suffix font at `(int)(14 * s)` px (16 with smooth font off), `s = Scale * guiScaleFactor`. List is drawn top to bottom in sorted order.
Equal widths keep the order of `collectMods()` (module registration order, stable). Open question: registration order of modules.
(`TextGuiSettings.getEnabledModuleNames` builds a comma list with the same two sorts; it uses `TextGuiModuleWidthComparator`: descending `w(name + suffix)` with the default font; only used for text export.)

### Enter/leave animation

Per module a render state: `progress` in 0..1, `entering` bool, `done` bool.
```
each frame: diff the current entries against the previous frame's list R
    newly present:  state = {entering: true,  progress: 0, done: false}
    newly absent:   state = {entering: false, progress: 1, done: false}
step (at most once per 10 ms when Animations is on; every frame otherwise):
    for each state not done:
        if !Animations: progress = entering ? 1 : 0; done = true
        elif entering: progress += 0.08; if progress >= 1: progress = 1; done = true
        else:          progress -= 0.08; if progress <= 0: progress = 0; done = true
leaving modules (not entering, not done, progress > 0) are appended to the list and take part in the sort
```
So an animation lasts 13 steps of 10 ms minimum (about 130 ms, longer at low frame rates since a step needs a frame).
While animating (`!done`): right-anchored: background start `x` is shifted right by `width * (1 - progress)` (slide in from the edge); left-anchored: the background width is multiplied by `progress` (grows from the left edge) and the accent bar stays at the left. Text x is shifted by `text_width * (1 - progress)`, text alpha = `255 * progress`. Row height is not animated (rows pop in).
Rows keep their space until the leave animation ends.

Click disable: when `Click disable` is on and no Vape GUI input is active, a left click on a row toggles the module. A module turned off this way stays listed with suffix `§7| Disabled`, row colour (20,20,20,100) and text (175,175,175) (hover (200,200,200)) until it is clicked again or Click disable is turned off / the GUI opens (set cleared); turning it on again plays the enter animation. Hover brightens the row colour (blend towards (255,255,255) by 0.2, or toward (100,100,100,100) by 0.1 if perceived brightness > 200).

### Geometry

Let `s = Scale * guiScaleFactor`, `fh = font_main.height("A")`, `row_h = (int)(fh + 2) + (int)(1*s)` (the code adds `(int)(1*s)` after int-casting; the tracked row height `n11` is `(int)(fh+2)` for the pad calculation and `+ 1*s` for advance).

Frame (`Text GUI` frame, position `fx, fy`; width `A()` = `G + 7*Scale + 2` where `G` = widest line from the last frame, min 10). Anchor: right-anchored when `fx + A/2 >= (windowWidth/4) / guiScaleFactor` (`Minecraft.J()` = framebuffer width; the threshold is the middle of the screen in GUI units, `/4` assumes the 2x GUI scale of Vape; open question: confirm in game), else left-anchored. Right-anchored keeps the right edge fixed as the width changes.

Line width `lw(m) = w_main(name) + w_small(suffix)`; if suffix non-empty: `+ w_main(" ")`, `- 1*s` when smooth font is off, `+ 1.0` when right-anchored.
`G = max(10, max lw, watermark ? 60 : 0, custom text width)`; in the editor with an empty list three dummy lines `Example 1..3` are used.

Header (top of frame, `top = fy + 4` in game, `fy` inside the click GUI):
1. Watermark (if on): images `vapelogo` at `x_logo`, `v4` at `x_logo + 40*s`, both `12*s` square, y = top; right-anchored `x_logo = right - 58*s` where `right = fx + A`... (as coded: `d6 + d3 - 58*s`, `d6 = fx + A - G`); left-anchored `x_logo = fx`. Logo colour = accent colour via alpha rule, `v4` white. `top += 15*s`.
2. Custom text (if `Add custom text` and non-empty): font Proxima bold at `(int)(22*s)` px, drawn at `x = right - 4 - width` (right-anchored) or `fx + 2`; colour = `Color of custom text` if `Set custom text color` and not rainbow, else accent colour; shadow if `Shadow`. `top += text_height + 4*s`.
3. Total height `C()` = watermark `15*s` + custom text `h + 4*s` + (n > 0 ? `1*s + row_h * n` : 0), n counts enabled+leaving entries, 3 in the editor when empty.

Row `i` (0-based) of `n` (top first):
```
if i == 0: top += 1*s
row_top  = (int)(top - 1*s)            // later rows reuse previous row bottom (prev_top + prev_h)
h        = (int)(fh + 2) ;  advance = (int)(h + 1*s)  (stored as row height n11 + 1*s)
w        = lw + 7*s
x_bg     = right-anchored: text_x - 1.5 ; left-anchored: fx + 0.5          text_x = right - 4 - lw  |  fx + 2
corner radius r = smooth_font ? 2*s : 0
corner mask: bit1 TOP_LEFT-ish (first row), bit2 first, bit4 last, bit8 .. (see below)
```
Row corners: the background is a rounded rect; rounding is applied only where the row sticks out relative to the neighbour. For rows `i` and `i-1`: `top_edge_round` if row `i` is wider than row `i-1` (or `i == 0`); `bottom_edge_round` if wider than row `i+1` (or last). If neighbouring widths differ by less than `r`, the narrower is snapped to the wider width (so no tiny steps): `w = w_next` and x moves by the delta. If widths are equal the top edge is square. First row also rounds its top (flag 2), last row its bottom (flag 4). Open question: the exact flag-to-corner mapping of `GuiRenderPrimitives.p(...)`; any reasonable per-corner rounding with these rules is acceptable.

Per row draw:
1. clip rect `(x_bg, row_top - 1, w, h + 2)` (bleeds one pixel for the slide animation).
2. If `Render background`: fill rounded rect `(x_bg, row_top, w, h)` colour (20,20,20,160) through the alpha rule; a 1-px darker separator `(30,30,30,40)` at the bottom unless the row is animating. Then, on the side next to the screen edge, a coloured **accent bar**: width `1.5*s`, height `h` (+`1*s`), colour = row colour; right-anchored bar at the right end `x_bg + w - 1.5*s`, left-anchored at `x_bg` (mirror). 
3. Text. Row colour `c`:
   - `Module color`: `Color(m.guiColor)`;
   - `Match GUI color`: accent colour (`J.z()`);
   - `Custom color`: `Text GUI color`;
   - if the global GUI colour is rainbow: ignore all of these. `hue` starts at the accent colour's hue and decreases by `0.025` for every row (wrap `<= 0` to 1), colour = `createReadableHsbColor(hue, sat, bri, 4)`.
   Text y: `(row_top + h/2) - (fh + (smooth ? 0 : 2*s))/2`. Name drawn at `text_x (+ 2*s if background drawn)` with shadow `(0,0,0, background ? 80 : 170)` when `Shadow`, plain otherwise; colour `c` (pure black becomes (1,1,1)). Suffix drawn after the name at `text_x + w_main(name) + w_main(" ")`, y offset `fh_main - fh_small`, colour (150,150,150) (with shadow if `Shadow` and no background).
4. `top += advance`.

The left-anchored variant draws identical rows from `x = fx + 2` and puts the accent bar on the left; watermark and custom text start at `fx`/`fx + 2`.

## Effects on the game

None. `Click disable` toggles modules on click while the HUD is shown without a Vape GUI.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw (`TextGuiOverlayComponent.H/I`) | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| `Click disable` mouse click | `mouse_button_pre` with layer hit test | unconfirmed |
| module list, enabled state, colour, suffix | mod registry (own crate) | n/a |
| watermark images `vapelogo`, `v4` | `DrawContext::sprite` from `assets/` | unconfirmed |

## Native route

None.

## Original names

`TextGuiOverlayComponent`: `O` = state map (`TextGuiModuleRenderState`), `R` = previous list, `I` = clicked-off set, `a` = last row widths, `G` = widest line, `o` = last total height;
`TextGuiModuleRenderState`: `T` = progress, `W` = done, `B` = entering; `q$src$Z$emgut()` = "smooth font off"; `J.z()` = accent colour; `TextGuiSettings.alphabeticalSort/sortByLength` = sort options.

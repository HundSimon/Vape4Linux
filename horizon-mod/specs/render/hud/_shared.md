# HUD shared behaviour

Shared by every spec in `specs/render/hud/` and by `specs/none/TextGui.md`. Java: `module/render/hud/HudModule.java`,
`ui/click/frame/impl/hud/HudModuleConfigFrameBase.java`, `HudModuleFrameBase.java`, `ui/theme/ThemeColors.java`.
Skipped: the HUD editor (drag, snap, settings popup, close button), which is click-GUI code.

## Module / frame split

Each HUD module is a `Mod` (values, events) plus a *frame* class (`<Name>HudFrame`) that draws it. Almost all the
drawing in the HUD specs lives in the frame, not in the module class; the specs below describe the frame as part of
the module. The frame is created at startup, is a HUD layer (drawn every frame while the module is enabled and no
click GUI is in front) and has its own position `(x, y)` plus, for some modules, a size.

| Java | Meaning |
| --- | --- |
| `HudModule(name, group, key, frameClass)` | `name` is the JSON `name`. `key` is an icon/asset key, not user visible. `group` is `HUD` or `Game` (click GUI tab only). |
| `Frame.x()/n()` (`G$src$D$1b2f02a`, `n`) | frame left, top in GUI pixels |
| `A()`, `L()` | frame width, height in GUI pixels (each frame overrides them; given in each spec) |
| `renderHudContent()` | per-frame draw |
| `getName()` | frame id used when saving the position (for example `"ArmorStatusFrame"`) |

Position persistence is in the profile's frame section (`Frame.t(JsonObject)`; `HudModuleFrameBase` also reads
`width`/`height`). Where a profile stores frame positions, and the `framePositionsPerProfile` switch
(`PublicProfileSettings`, "Frame positions per profile"), is not covered here. Open question for the profile loader.

Default positions are not set in the HUD classes (set by layout code in `ClientSettings`/frame manager). Open question:
default positions of each HUD frame; read them from `ui/click/frame/impl/main/` or from a real profile.

## Value added to every HudModuleConfigFrameBase module

`HudModuleConfigFrameBase` constructor adds `BooleanValue "Render background"` (default true) to its module via
`Mod.P(value)`. So every HUD module that has a frame has this value in addition to the table in its spec:

| id | aliases | type | default | range | shown when |
| --- | --- | --- | --- | --- | --- |
| `Render background` | none | boolean | `true` | | always, except Keystrokes while `Show CPS Only` is on (`setHidden`) |

`shouldRenderHudBackground()` = `Render background` && frame height `L() > 0`. Frames that override it say so.

## Background and foreground colours

```
background (when shouldRenderHudBackground):
    blur the region (frame rect), blur radius 6, passes 4  (BlurRegionRenderer, may be skipped)
    fill rect (x, y, A(), L()) with colour (26, 25, 26, 102) after alpha rule
foreground = white (255,255,255) after alpha rule
```

`(26,25,26)` is theme colour `J.i` (`ThemeColors`). Other theme constants used by the specs:
`J.O` = (6,161,126), `B` = (5,134,105) (green), `d` = (250,50,56) (red), `I` = (236,129,44) (orange),
`Y` = (255,160,84), `A` = `f` = (209,209,209), `Z` = (163,163,163), `l` = (54,53,54,128), `u` = shadow colour for
rounded rect (unresolved; treat as black alpha 80).

### Alpha rule (`applyEditorAlpha(color, percent)`)

`applyDefaultEditorAlpha(c)` = `applyEditorAlpha(c, 40)`:

```
a = c.alpha
if !hud_editor_context && !gui_input_enabled:      // normal gameplay
    a = a * (frame_is_frontmost_overlay ? 0.75 : 0.40)
return c.with_alpha(a)
```

`gui_input_enabled` is `ClientSettings.INSTANCE.inputEnabled` (true while a Vape GUI screen takes input).
Taken literally this draws HUD frames at 40 % alpha during gameplay and at full alpha in the editor. Open question:
confirm in game; the recovered code may have the branch inverted. Implement it literally and expose the 40 as a
constant. `getEditorOpacity()` (used for item and potion icons) is the same factor as a float.

## Fonts

Vape draws HUD text with `SmoothFontRenderer` from `FontManager`: accessors `K(scale, bool)`, `W(scale, bool)`,
`Y(scale)`, `p(scale)`, `a(px)` and `n(family, px, bool)`. Pixel size = `(int)(16 * scale) * guiScaleFactor`
(`GUI Scale` option, below), families Poppins and Proxima (`proxima.ttf`, `proximabd.ttf` for bold). Calls named
`d(text, x, y, color)` draw, `T(text, x, y, color, shadowColor)` draw with a one-pixel shadow, `N(text)` is width,
`d(text)` is height. Port with vanilla text at `scale * 16 / 9` first (vanilla line height 9) and keep the call sites
as `font(scale)` so the atlas can come later (guide: Rendering). Unicode languages switch some HUDs to Noto.

`GUI Scale` (`config/ClientSettings.guiScale`, id `GUI Scale`): modes `Auto` (default), `Tiny`, `Small`, `Normal`,
`Large`, `Huge`; factor = `GUI_SCALE_FACTORS[index-1]` or an automatic value from the window. Factor values not
recovered; HUD coordinates are in "Vape GUI pixels" and the draw code multiplies by the factor only for font size and
for the compass tick strip. Open question: `GUI_SCALE_FACTORS` array.

## Accent colour and rainbow

`ClientSettings.INSTANCE.getAccentColor()` (`J.z()`): if `guiColor.isRainbowEnabled()` then
`rainbowHue -= 0.03` per call, wrap `<= 0` to `1 - -hue`, colour = `createReadableHsbColor(hue, 0.9, 1.0)`
(HSB then adjust HSL so contrast against (45,45,45) is at least 4); else `guiColor.getMutableColor()`.
`guiColor` is `ColorValue "Gui Color"`, default (5,134,105); see `specs/none/ClientSettings.md`.

## Value encodings used by these specs

- `ColorValue` default `Color(r,g,b,a)` is stored as HSB scaled to 0..255: `hue*255`, `brightness*255`,
  `saturation*255`, alpha as given (0..255). JSON keys for non-default parts: `hue2`, `saturation2`,
  `brightness2`, `alpha2`, `rainbow`. `getMutableColor()` = `HSBtoRGB(h/255, s/255, b/255)` with alpha applied
  (rainbow ignored here).
- `ModeValue` JSON: `value` = the selected option's serialized name (the option's display name, for example `Hold`).
- `StringMapValue` JSON: `data` object whose keys and values are `"b64:" + base64(utf8)`.
- `ForgeVersion.X.d()` means "version >= X", `L()` "== X", `A()` "!= X", `B()` "<= X", `v()` "< X", `Y()` "> X".
  Branches below keep only the 26.x outcome.

## Durability / progress gradient (`RenderUtils.q(ratio, true)`)

`t = clamp(ratio, 0, 1)`. Stops at 0.0 red (255,0,0), 0.5 yellow (255,255,0), 1.0 green (5,134,105). Linear RGB blend
between the two neighbouring stops.

## Timers

`TimerUtil.hasTimeElapsed(ms)`: true when `now - last_reset >= ms`; `reset()` stores now.

## Horizon mapping (common)

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw (`renderHudContent`) | `register_gui_layers` + `gui_layer_draw` (one layer per HUD module) | unconfirmed |
| `Minecraft.thePlayer()` reads, `Minecraft.l()` FPS, `Minecraft.theWorld()` | `ClientHost` accessors for local player, FPS, level | unconfirmed |
| `ItemIconRenderer.renderItemStack`, `PotionEffectIconRenderer` | `DrawContext::item_stack`, effect sprite via `sprite` | unconfirmed |
| Rounded rect, arcs, triangles (`GuiRenderPrimitives.*`) | `quad` built in `render/gui.rs` | unconfirmed |

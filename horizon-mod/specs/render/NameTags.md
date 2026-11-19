# NameTags

Java: `module/render/NameTags.java`, `module/render/nametags/` (`NameTagsRenderStateTracker`, `NameTagsNameState`, `NameTagsFramebufferState`)
Category: render
Wave: 1 (text + background), equipment icons need `DrawContext::item_stack` (wave 1 if it works on a projected HUD layer)

Shared helpers: [_shared.md](_shared.md) sections 2 (context), 4 (billboard label), 6 (projection).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Ignore Invisibles` | none | bool | false | "Determines if we draw a nametag for invisible entities" | always |
| `Auto Scale` | none | bool | true | "Automatically scales up nametags the further the distance." | always |
| `Scale` | none | number | 1.0 | 0.1..1.5 step 0.1, format `#.#` | always |
| `Hide bots` | none | bool | true | "Hides bots if you're using antibot" | always |
| `Render Players` | none | bool | true | | always |
| `Render Players-Health` | none | bool | false | | Render Players on |
| `Render Players-Distance` | none | bool | false | | Render Players on |
| `Render Players-Effects` | none | bool | false | | Render Players on |
| `Render Players-Max Distance` | none | number | 0 | 0..250 step 1, unit `m`, 0 = unlimited | Render Players on |
| `Render Players-Equipment` | none | bool | false | | Render Players on |
| `Render Players-Strength Indicator` | none | bool | false | label legend below | Render Players on |
| `Render Players-Strength Indicator-Calculate Effects` | none | bool | false | | Strength Indicator on |
| `Render Animals` | none | bool | false | | always |
| `Render Animals-Health` | none | bool | false | | Render Animals on |
| `Render Animals-Distance` | none | bool | false | | Render Animals on |
| `Render Animals-Effects` | none | bool | false | | Render Animals on |
| `Render Animals-Max Distance` | none | number | 0 | 0..250 step 1, unit `m` | Render Animals on |
| `Render Mobs` | none | bool | false | | always |
| `Render Mobs-Health` | none | bool | false | | Render Mobs on |
| `Render Mobs-Distance` | none | bool | false | | Render Mobs on |
| `Render Mobs-Effects` | none | bool | false | | Render Mobs on |
| `Render Mobs-Max Distance` | none | number | 0 | 0..250 step 1, unit `m` | Render Mobs on |

Registration order: Ignore Invisibles, Auto Scale, Scale, Hide bots, then the three groups in the order players, animals, mobs.
An `Opacity` number (0..1, default 1.0) exists in code but is never registered; behave as `opacity = 1.0` always. Strength Indicator
legend: `+` (green) enemy deals less damage than you, `=` (yellow) equal, `-` (red) more.

## Behaviour

### Hiding the vanilla name tag

For every entity that passes `shouldRender` (below), cancel the vanilla name tag render (original: `EventPreRenderLiving` with
`skipCanceled`, and on 26.x also `EventEntityRenderState` sets the render state's name to null). Entities that do not pass keep the vanilla tag.

### `shouldRender(entity, viewer)`

False when any of: not a living entity; entity is the viewer; entity not in the client level's entity list; `ctx.isSynthetic`;
`Hide bots` and `ctx.isBot`; `Ignore Invisibles` and `ctx.invisible`. Then by category (a player is never an animal/mob):

```
player: false if !Render Players; false if playersMaxDistance != 0 && ctx.distance > playersMaxDistance
animal (RotationUtil.m): false if !Render Animals; same distance rule with animalsMaxDistance
mob (RotationUtil.W):    false if !Render Mobs;    same rule with mobsMaxDistance
other living entity: true
```
(Entities for which the player/animal/mob test passes but whose category switch is off return false; the final fall-through returns true.)

### Frame loop (`EventRender3D`)

```
viewerPos = lerp(viewer.prev, viewer.pos, partial) - cameraPos
list = [(entity, ctx) for every loaded entity with shouldRender]
sort descending by ctx.distance        // far first, near drawn last on top
for each (entity, ctx):
    pos  = lerp(entity.prev, entity.pos, partial) - cameraPos
    dist = |pos - viewerPos|                       // f3 below, 3D distance in blocks (camera-relative both)
    if entity is Player and Render Players:   draw(health=Players Health, distance=Players Distance, equipment=Equipment,
                                                   strength=Strength Indicator, effects=Players Effects)
    elif animal and Render Animals:           draw(Animals Health, Animals Distance, equipment=false, strength=false, Animals Effects)
    elif mob and Render Mobs:                 draw(Mobs Health, Mobs Distance, false, false, Mobs Effects)
```
Exceptions inside a draw are swallowed. Camera yaw/pitch come from the camera (FreeLook overrides while active).

### Name string (`buildNameString`) - cached per entity id for one client tick (cleared in `EventPreTick`)

```
text = "§a§r" + ctx.typeName
if player:
    friend = FriendManager.findTargetedFriend(ctx.name)
    if friend != null:
        text = friend.displayName
        if !FriendManager.recolorVisuals:           // keep the team colour in front of the friend alias
            find the last '§' before the index of text inside typeName and prefix "§<code>" to text
    if Distance:  text = "§a[§f" + (int)ctx.distance + "§a]§r " + text
    if model.isCreativeMode: text = "§a[C] §r" + text          // player model's creative flag
    // health
    if Health:
        h  = entity.health / 2 ; m = entity.maxHealth / 2 ; pct = 100*h/m
        colour = pct>75 ? "2" : pct>50 ? "e" : pct>25 ? "6" : "4"
        text += " §" + colour + fmt(floor((h + 0.25) / 0.5) * 0.5)            // hearts, nearest half, fmt = 1 decimal
    if Effects:                       // the "Effects" toggle also appends the value of entity.p() (believed to be absorption, unverified)
        a = ctx.health
        if a > 0: text += " §6" + fmt(floor((a + 0.25) / 0.5) * 0.5)         // a is NOT halved, see note
    if Strength Indicator: text += " " + strengthLabel(...)
else (animals, mobs): same as player but without friend, creative and strength parts; Distance, Health, Effects apply identically.
```
Note: the absorption number formats `ctx.health` without dividing by 2 as the original does; keep as written.
`fmt` = `NumberFormat(1)`: 1 decimal place, trailing zero dropped (`5` not `5.0`, `4.5`).

### Strength label (`NameTags.Q`, called through `ctx.getNameTag()`)

```
theirs = ItemStackScore.damage(ctx.bestWeapon)                 // bestWeapon = held item if it is a sword or axe-like weapon, else none
if theirs has weapon and they have Strength with duration > 0:  theirs *= 1.375 * effect.amplifierLevel      // original L()
theirs += sum(ItemStackScore.armor(stack) for stack in their armor stacks)
mine    = ItemStackScore.damage(viewer's held weapon)
if Calculate Effects and viewer has Strength with duration > 0: mine *= 1.375 * effect.amplifierLevel
mine   += sum(armor scores of viewer's armor)
label  = mine > theirs ? "§a+" : mine < theirs ? "§c-" : "§e="
```
`ItemStackScoreUtil.I/L/O` are scoring helpers owned by combat specs (weapon damage incl. sharpness, armor points). Strength multiplier
uses the effect's level field as written; whether that field is 0-based must be checked when implementing (if 0-based the multiplier
would be 0 for Strength I, which looks like a bug; proposal: use `(amplifier + 1)` when the original behaviour is clearly broken, and note it).

### Colours (`computeNameColor`)

```
textColour = 0xFFFFFF
bgFill     = sneaking ? (115,0,4,128) : (20,20,20,128)
bgBorder   = copy of bgFill
if FriendManager.recolorVisuals:
    if ctx.isAttackable || friend: textColour = 0xFF4286F4; bgBorder = (36,255,255, 64)
    if enemy:                      textColour = 0xFF4286F4; bgBorder = (255,29,29, 128)
    if friend:                     textColour = FriendManager.friendColor; bgBorder = friendColor
if MurderFinder.isMurderer(entity): textColour = 0xFFFF1616
if ctx.invisible:                   textColour = 0x0000FFFA (treated as opaque)
```
Alpha of all colours is multiplied by `opacity` (1.0 always).

### Layout and scale

```
scale = 0.03333335 * Scale
if Auto Scale: scale = 0.016666668 * max(2.0, dist / 5.0) * Scale            // dist in blocks, f3
textW = fontWidth(text) / 2                                                  // half width in text pixels
top   = -(fontHeight - 1)
```
Anchor (camera-relative): `pos + (0, ctx.height + 0.2, 0)` in first person, `+0.4` in third person (perspective != 0, and then
`interpolatedRenderPos - camera.pos` is added unless the buffered renderer is in use, which on 26.x makes it 0). Billboard facing as in
`_shared.md` section 4; depth test off.

Drawing in text pixels (origin at the anchor, y down):
1. Background rectangle: x `-textW - 2` .. `textW + 2`, y `top` .. `2`, border width 1.0, fill `bgFill`, border `bgBorder`.
2. Text at `(-textW, top + 2)`, colour `textColour`, no shadow.
3. Effects icons (if `Effects` for that category): for each active potion effect with duration > 0 (list order):
   `x = -(count * 10) - 5` initially, in half-scale pixels (`scale(0.5)`): draw the effect icon 18x18 at `(x + 6, top - 30)`, then the
   roman numeral of `amplifier + 1` at the same position in white, `x += 20`. The row is lifted accordingly (the equipment row is shifted by `-8` when any effect icon was drawn).
4. Equipment row (players only, `Equipment`), after a further scale of 1.1:
   - items in order: main-hand stack, armor from helmet to boots (the inventory armor array is iterated from the last index to 0), then off-hand;
     skip empty slots; for mobs wearing armor (non-player living with equipment list) the list is not drawn (only players).
   - icon size 16x16, x pitch 16, row centred: first x = `-8 * count`, y = `-26`.
   - for every stack: enchant letters (`drawItemOverlay`): for each enchantment in this list, in the stack's enchantment order, if
     it is one of protection, unbreaking, sharpness, fire aspect, efficiency, feather falling, power, flame, punch, fortune, infinity,
     thorns, knockback: first letter of its translated name lower-cased + level (`99+` if level > 99), drawn at 0.7 scale at
     `(x, y - 2 + 6*n)` n = running count, white, with shadow.
   - durability bar when max damage > 0 and the stack is damaged: `used = damage / maxDamage`: black 13x2 at `(x+2, y+13)`; dark
     back 12x1 colour `((255-round(255-used*255))/4, 64, 0)`; fill 1 px high, width `13*(1-used)`, colour = hue gradient from red (broken)
     to green (full) (`RenderUtils.S(1 - used)`).
   - stack count (`x<count>`) in white at `(x + 8, y + 8)` for main hand and off-hand only when stack size > 1.
   Items are drawn with `DrawContext::item_stack` (unconfirmed it works in a projected HUD layer).

Version branches: `MC_1_21_10.v()` is false on 26.x, so equipment is drawn directly from the live stacks each frame. The framebuffer cache
(`NameTagsRenderStateTracker`, `NameTagsNameState`, `NameTagsFramebufferState`) is for versions < 1.21.10; do not port.
`MC_1_12_2` off-hand branch is taken (>= 1.12.2). Third-person offsets, `perspective == 2` mirrored pitch, and 1.7/1.8/1.12 text paths are dropped.

## Effects on the game

Replaces vanilla name tags of the entities it draws. Reads `FriendManager`, `EnemyManager`, `MurderFinder` (module `utility` or `world`, spec'd elsewhere).

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` (place labels) | `render_level_stage`, or project and draw in `gui_layer_draw` | unconfirmed |
| `EventPreRenderLiving` / `EventEntityRenderState` (hide vanilla tag) | `render_name_tag` (cancel) | unconfirmed |
| `EventNameFormat` (not used by this module) | `player_name_format` | unconfirmed |
| `EventPreTick` (clear name cache) | `client_tick_pre` | unconfirmed |
| text, rect, item icons, potion icons | `DrawContext::text`, `fill`, `item_stack`, `sprite` | unconfirmed |
| `project` | `ClientHost::project` | unconfirmed |

## Native route

None expected.

## Original names

`NameTags.Q` = `strengthLabel`; `buildNameString`, `computeNameColor`, `shouldRender`, `renderEquipment`, `drawItemOverlay` are named in the Java.
`RenderUtils.M(x1, y1, x2, y2, border, fill, borderColour)` = rounded-less bordered rectangle. `OnlineRadarPreviewState` = generic pair (entity, context)
(misnamed). `FreeLookHudModule.getRenderPitch/Yaw` = FreeLook override. `ClientSettings.FORMAT_CODE` = `§`.

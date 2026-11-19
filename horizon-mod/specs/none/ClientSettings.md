# GUI settings (ClientSettings)

Java: `module/none/ClientSettings.java` (module `GUI`), plus the values it fronts in `config/PublicProfileSettings.java` and `config/ClientSettings.java`
Category: none
Wave: 1 (values and profile shape); the click GUI itself is out of scope

Backend/account parts (cloud save, Altening key, alts, selected profile, friends) are skipped.

## Values

Module name `GUI`, default key 161 (Vape key code; it is Windows VK_RSHIFT = GLFW 344), tooltip "Shift click any module button to bind it to a key. ... Hold TAB to view modules binds."
Values on the module (`addValue` order):

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Blur background` | none | boolean | `true` | "Blur the background of the GUI" | always |
| `Enable Multi-Keybinding` | none | boolean | `false` | allow several keys held together to toggle modules | always |
| `GUI bind indicator` | none | boolean | `true` | show "Press <key> to open GUI" on inject | always |
| `Show tooltips` | none | boolean | `true` | | always |
| `Rainbow speed` | none | number | 1.0 | 0.1..10, step 0.1, format `#.#` | always |
| `Search bar style` | none | mode | `Floating` | `Integrated`, `None`, `Floating` | always |

Not added to the module list (exist, not saved by the module): `Smooth Font` (boolean, default `true`, `ClientSettingsBooleanValue`), `Language` (mode, not resettable), `Show legit mode` (true), `Show enabled count` (true).
`Language` options come from `FontSelector` (five fonts/languages; not recovered here).

Global values saved in profile settings (`PublicProfileSettings`), user facing:

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `GUI Bind` | none | bind | key 161 (RSHIFT) | any key | always |
| `GUI style` | none | mode | `Frames` | `Frames`, `Central` | always |
| `Notifications` | none | boolean | `true` | master switch | always |
| `Toggle alert` | none | boolean | `false` | notify when a module is enabled/disabled | `Notifications` on |
| `Profile switch` | none | boolean | `false` | notify on profile switch | `Notifications` on |
| `Friend notifications` | none | boolean | `true` | | `Notifications` on |
| `Auto-load module states` | none | boolean | `true` | enable saved module states when loading a profile | always |
| `Auto save` | none | boolean | `false` | | always |
| `Frame positions per profile` | none | boolean | `false` | | always |
| `Volume` | none | number | 50 | 0..100, format `#`, unit `%` | always |
| `Muted` | none | boolean | `false` | | always |
| `selectedprofile_uuid` | `selectedprofile` | string base64 | empty | selected profile id | internal |

Theme / colour (in `config/ClientSettings`, saved with the profile settings):

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Gui Color` | none | colour with rainbow flag | (5, 134, 105) | | always |
| `GUI Scale` | none | mode | `Auto` | `Auto`, `Tiny`, `Small`, `Normal`, `Large`, `Huge` | always |

## Behaviour

- Opening the GUI: pressing `GUI Bind` toggles the click GUI (frames or central style); on inject, if `GUI bind indicator`, show the message above once.
- `Blur background`: when the click GUI is open draw a blur behind it; when closed, call `disableBlurShader()` (turn the blur off).
- `Gui Color` is the accent colour (`ClientSettings.getAccentColor`). With rainbow on, the accent changes by `-0.03` of hue per call, wrap at 0, colour `createReadableHsbColor(hue, 0.9, 1.0)`. `Rainbow speed` scales the rainbow in the GUI code (not in the array list; the array list uses fixed `0.025` hue steps per row).
- Notifications: shown through `NotificationManager` with a type (INFO, WARNING) and a duration in ms (module in-development warning: 10 000 ms). `Toggle alert` posts a notification whenever a module toggles; the others are per event. Notification layout is click-GUI code and is not specified.
- Standalone/"public profile" mode: `applyStandaloneMode` hides backend values; ignore.

## Effects on the game

None besides opening a screen when the bind is pressed.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| GUI bind | `input_key` | unconfirmed |
| Setting persistence | Horizon settings for GUI key and active profile, profile JSON for the rest (guide: Values and profiles) | n/a |
| Blur | vanilla menu blur or render pipeline | unconfirmed |

Key code mapping: Vape stores Windows virtual-key codes (`GlfwToVirtualKeyCodeMap`: GLFW 344 -> 161). Port the table from `input/GlfwToVirtualKeyCodeMap.java` (the map is obfuscated in static data; the readable assignments follow it, for example `[344] = 161`); `input/KeyboardCodeUtil.legacyToVirtualKeyMap` covers the legacy LWJGL2 codes (54 -> 161).

## Native route

None.

## Original names

`ClientSettings` (module/none) = module `GUI`; `config.ClientSettings` = global behaviour settings (silent-aim, health prediction, `Gui Color`, `GUI Scale`); `PublicProfileSettings` = profile-level user settings; `ClientSettingsGuiBindBendable` = GUI bind widget; `INSTANCE.inputEnabled` = a Vape GUI screen is capturing input.

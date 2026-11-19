# Core framework

Java: `module/Mod.java`, `module/SubModule.java`, `module/Category.java`, `value/*`, `input/Bind*`, `unmap/Bendable.java`,
`unmap/ModBendable.java`, `config/Profile*.java`, `manager/client/ProfilesManager.java`, `module/control/*`,
`rotation/*`, `click/*`, `friend/*`, `manager/client/{Friend,Enemy}Manager.java`, `notification/*`, `event/*`.
Wave: 0. Rust: `core/{registry,value,bind,profile,control,rotation,clicks,targets,notify}.rs`.

Recovered names are partly obfuscated. Original names are in parentheses. Java `Mod.U(Mod)` etc. are given by function.
Everything below was read from the Java; items I could not resolve are listed in "Open points" at the end.

## 1. Module base

### Fields (Mod)

| field | type, default | notes |
| --- | --- | --- |
| `name` | string | JSON `name`, matched case-insensitively |
| `category` | `Category` | |
| `default_keybind` | int, 0 | encoding in section 3. 0 = unbound |
| `gui_color` | int, 0 | colour for GUI/HUD. 0 marks "not a normal module" (see below) |
| `tooltip` | string? | description text (`setSuffix` writes this field, the name is misleading) |
| `enabled` | bool, false | |
| `visible` / `default_visible` | bool, true | |
| `favorited` | bool | managed through the favourites list, see section 4 |
| `requires_bind` | bool, false | never set to true in the recovered base. Keep the field |
| `display_scope` | `ModuleDisplayScope`, ALL | `ALL`, `STANDALONE_ONLY`, `FRAMES_ONLY`. GUI placement hint only |
| `values` | list | values shown in the GUI |
| `all_values` | list | every value; the only list used for JSON. Superset of `values` |
| `sub_modules` | list | |
| `bind` | `ModBendable` | key list plus activation mode, section 3 |
| `value_display_descriptors` | list | GUI summary text, skip |
| flags | `LEGACY_FLAG` (`Q()`, "in development"), `NEW_BADGE` (`L()`), `BETA_BADGE` (`t()`) | GUI badges |

Constructors: `Mod(name)`, `Mod(name, default_keybind)`, `Mod(name, gui_color, category)`,
`Mod(name, gui_color, category, tooltip)`, and the full `Mod(name, default_keybind, gui_color, category, tooltip)`.
In the 2- and 3-argument forms, the int is a keybind only in the 2-argument form `(name, int)`; with a `Category` it is `gui_color`.
Constructor adds `default_keybind` to the bind list when non-zero.

Value registration: `addValue(v...)` appends to `all_values` and `values`. `U(value, constraints...)` is the same, but a value whose
`MinecraftVersionConstraint` list is non-empty after filtering is left out of `values` and kept in `all_values`. Horizon
targets one MC version, so Rust has no constraint type. When porting a module, read its Java call site (`X(constraint, values...)`) and drop values
that do not apply to 1.21/26.x. `P(value)` inserts at index 0 of both lists.
`getValue(name)` finds a value whose id or name equals the argument ignoring case.

### Lifecycle

`setEnabled(enabled, bypass_visibility_check)` (the one-argument form uses `bypass=false`), in this exact order:

1. `state_changed = self.enabled != enabled`.
2. If `!bypass && !visible && category != NONE && enabled`: show a WARNING notification ("Hidden Module",
   "Attempted to toggle <name>!", 2500 ms) and return. Nothing else happens.
3. If `enabled && is_blatant()`: Java calls a native/mapping check (`primaryMappingTaskSet.f()`). Drop it.
4. If `!enabled`: `on_before_disable()`. It runs on every disable call, also when the module was already off.
5. `self.enabled = enabled`.
6. Enabling: register the module as an event listener with the filter below, fire `ModStateChange(module, true)`, then `on_enable()`.
   No `state_changed` guard: calling `set_enabled(true)` twice calls `on_enable` twice (registration itself is idempotent).
   Disabling: fire `ModStateChange(module, false)`, then `on_disable()`, then unregister the listener if the module is still off.
7. `sync_sub_modules(enabled, bypass)`.
8. If `state_changed && (category != NONE || is_hud_module)`: mark the config dirty (`saveAndStop`: sets the active profile dirty and schedules a save).

Listener filter (`w()`): `module.enabled`. For `SubModule`: `enabled && is_selected()`.
So disabled modules get no events at all except key/mouse binds, which are dispatched to every module (section 3).

`toggle()`: if `requires_bind && bind has own storage && bound inputs empty` then return, else `set_enabled(!enabled)`.
`on_bind_activated()` = `toggle()`.
Hooks with empty defaults: `on_enable`, `on_disable`, `on_before_disable`, `on_finish_module_initialization` (called once after the module and its values are constructed and registered), `on_scheduled_action`, `on_other_module_state_changed(other)` (`U(Mod)`; `ModManager.onModuleStateChanged` calls it on every module for every state change), `is_blatant()` (false).

`Mod.v(delay_ms, repeat)` (scheduled action): cancels any previous task of this module (`running=false`), then starts a thread that sleeps
`delay_ms` and, if the module is enabled, calls `on_scheduled_action()`. With `repeat` it loops until cancelled (the Java loop condition
also tests a global `!Vape.enabled`, read it as "client not shut down"). Call sites: `v(10, true)` in Strafe/BedPlates `on_enable`, `v(50, true)` in Search/BedBreaker,
`v(51 or 0, false)` in AutoHeal. In Rust run it from the client tick (granularity 50 ms) or a worker that only pushes actions; it must not touch the host directly.
Cancel it in `on_disable`.

### Sub-modules

`SubModule<P>` is a `Mod` (category NONE, so no hidden-module check and no dirty marking) with `parent` and a `SubModuleValue`
selection entry (`getSelectionValue`). `is_selected()` = the parent's `ModeValue` currently equals that entry.
Sub-module values have their ids prefixed with `<sub-module name>-` (see `Value.getId`, section 2).
The recovered `SubModule.isParentEnabled()` returns the sub-module's own `Mod.enabled` field (the name is misleading).
`is_sub_module_enabled()` returns the unused constructor flag `enabled` (default true). Ignore it.

`sync_sub_modules(enabled, bypass)` runs on the parent after every `set_enabled`:
- for each sub-module that is selected: if its enabled state differs from `enabled`, `sub.set_enabled(enabled, bypass)`;
- for each non-selected one that is currently enabled: `sub.set_enabled(false, bypass)`.

Switching the selection while the parent is enabled (`ModeValue.setValue` with two `SubModuleValue`s, owner non-null, and persistence not suppressed)
calls `parent.p(prev, next)`: if the parent is enabled, disable `prev` when it is on, then enable `next` when it is off.
While loading a profile, persistence is suppressed, so no switching happens; `Profile.loadData` instead calls
`sync_sub_modules(true, true)` on every enabled module after loading.
The `ModeValue` constructor, when its owner is a `Mod`, adds every value of each `SubModuleValue` mode's module to the owner (`owner.addValue`)
and registers it as active only for that mode. The owner therefore lists them in `all_values` and serialises them.

### Display and suffix

`get_module_display_info()` returns `ModuleDisplayInfo{label, color, description, suffix}` or null (default). `get_simple_suffix()` and `get_detailed_suffix()`
default to `""`. `get_suffix_for_mode(0)` = simple; `(1)` = detailed if non-empty, else simple. Mode 0/1 is the HUD setting "suffix style". Used by the module list HUD.

### Visibility, favourites, notifications

- `visible` is written to JSON only when `visible != default_visible`. `set_default_visibility(b)` sets both.
- `ModManager.disableHiddenModules()` (after a profile load): every enabled module with `!visible`, not the `ClientSettings` module and with `gui_color != 0` is toggled off;
  if any, show WARNING "Hidden Disabled", "<n> module(s) have been disabled!", 2500 ms.
- Favourites: `Mod.K(bool)` adds/removes the module in the profile favourites list (section 4); `favorited` mirrors membership.
- Toggle notification (`ModManager.onModuleStateChanged`): shown when the GUI is closed (`inputEnabled`), the module has `category != NONE`, is not a `UtilityMod`
  (`q()`), setting `Toggle alert` is on (default off) and the manager is not suppressing (profile apply and `disableNonHudModules` suppress).
  Content: INFO notification, one reusable instance per module, title `"§f" + name`, message `"§2Enabled"` or `"§cDisabled"`, duration 1500 ms.
- "Module in development" (`j()`): once per module, if the `LEGACY_FLAG` property is set, WARNING, 10000 ms,
  `"<name> is in development\n\nUse with caution and report issues to support"`. Called from the GUI toggle path.
- `ModManager.getTopLevelModules()` = all modules that are not `SubModule`. Only these are serialised and loaded (`ModManager.toJson/loadJson`).

### Category

Class with `name, icon_key, description, color`. Declared constants and ARGB colours:

| const | name | description | colour |
| --- | --- | --- | --- |
| NONE | None | "" | 0xFFD3881F |
| COMBAT | Combat | "Combat advantage modules" | 0xFFD61B06 |
| UTILITY | Utility | "" | 0xFF1B9144 |
| RENDER | Render | "All kinds of visual goodies" | 0xFF870EA5 |
| WORLD | World | "" | 0xFF464910 |
| INVENTORY | Inventory | "" | 0xFF464910 |
| NETWORK | Network | "" | 0xFF2070A0 |
| OTHER | Other | "" | 0xFFDB1585 |
| FAVORITES | Favorites | "" | 0 |
| HIDDEN | Hidden | "" | 0xFFDB1585 |

`Category.values()` (GUI order): FAVORITES, COMBAT, RENDER, UTILITY, WORLD, INVENTORY, OTHER, NONE. NETWORK and HIDDEN exist as constants but are not in that list.
Module counts per category in the Java: Combat 15, Render 18, Utility 21, World 16, Inventory 11, Other 18, Hidden 3, None 13 (grep of `Category.X` uses).
Category NONE modules (ClientSettings, HUD config, Search, macros) are internal: they skip the hidden check, do not mark the config dirty and are never in the "enabled" maps.

`VisibleModuleList<T>`: set with per-entry timestamp. `add(t)` stamps now, `remove(t)`, `contains(t)` and `len()` drop entries older than `expiry_ms` first.
Used by Clutch as a "recently seen" set. Rust: `HashMap<T, Instant>` plus a cleanup step.

## 2. Values

### Common base (`Value<K, T>`)

Fields: `owner`, `name`, `default_value`, `current_value`, `aliases: Vec<String>`, `parent: Option<ValueRef>`, `description`, `hidden` (false),
`serializable` (true), `resettable` (true), `suppress_persistence` (false), `encode_base64` (false), `conditions`, `change_listeners`, `validators`.

- **Id** (`getId`, dynamic, never stored): `id = name`; if `owner` is a `SubModule`: `id = sub_module.name + "-" + id`;
  then if `parent` is set: `id = parent.id() + "-" + id`. `parent` is set by `addDependentValues` (below). Example: a value `Range` added as a dependent of `ModeValue "Mode"`
  has id `Mode-Range`; a sub-module's value is `Mode-<SubName>-<name>`. `ModeValue`, `ListValue` and friends use the constructor `name` for the id even when `getName()` returns a display name.
  A value with several conditions gets `parent` from the last entry iterated in a `HashMap`, which is not stable. Check the id of such values against a real profile.
- **Match** (`matchesJsonId(obj)`): `obj.id` equals the value's id or any alias, case-insensitive. A missing `id` never matches.
- **Set**: `set_value(v)` goes through the accessor to `set_direct_value`, which stores and calls `notify_changed()`.
  `notify_changed()` marks the config dirty (unless `suppress_persistence`) and runs the change listeners.
  `parse` + `loadJson` end with `notify_change_listeners()` (listeners only).
- `reset()`: if `resettable` and default not null, `set_value(default)`.
- **Base JSON** (`toJson()` without arg): `{"id": id}`. Default `toJson(bool)` adds `"value": value.toString()` when the value is non-null, with `"b64:" + base64(utf8)` when `encode_base64`.
  Default `loadJson`: if matches, `s = obj.value or ""`, strip `b64:` and decode when `encode_base64`, call `parse(s)`, notify listeners, return true.
- **Persistence rule** (`Mod.toJson`, `ValueManager.toJson`): a value is written only if `serializable && !is_default()` and its JSON object has more than one key. Objects that carry only `id` are dropped.
- **`is_default()`**: both null: true; default non-null and current null: false; `ListValue`: same length and equal per-entry text (`toString()`; for `OptionalLimitEntry` that is the value only,
  so the `enabled` flag is ignored); `double[]`: element-wise `==`; otherwise `default.equals(current)`.
- **Validators** (`ValueChangeValidator.isValidChange(value, old, new)`): checked only by `is_change_valid(new)`, which the GUI and `BooleanValue.toggle_if_valid` call. `set_value` itself never consults them.
- **Listeners** (`ValueChangeListener.onValueChanged(value)`): run on every `notify_changed` and after `loadJson`. A listener may set other values; `EntityTargetFilterValue` guards its own re-entry with a flag.
- **Aliases**: `add_alias(s)` (chainable). Only `matchesJsonId` reads them.
- **Hidden**: only `BooleanValue.get_effective_value()` reads it (returns false when hidden). `set_hidden` has one caller (HUD config frame).

### Conditions

`ConditionalValue` is the base of `BooleanValue` and `ModeValue` only. It keeps `dependent_values`.
- `add_dependent_values(vs...)`: for each `v`: `v.parent = self`, `v.conditions[self] = None`; append to `dependent_values`. This changes `v.id()`.
- `add_mode_dependent_values(mode_option, vs...)` (ModeValue): `add_dependent_values(vs)` then records `mode_option` as an active mode for each `v`.
- `ValueCondition`: map `ConditionalValue -> predicate(Object)`. Builders: `require_true`, `require_false`, `require_equal(v, x)`, `require_not_equal`, `require`(custom), `and(other)`;
  `ConditionalValue.when_equal_to(x)` / `when_not_equal_to(x)`, `BooleanValue.get_enabled_condition()` / `get_disabled_condition()`.
  `apply_to(vs...)`: for each predicate entry: `entry_value.add_dependent_values(vs)` and for each `v`: `v.conditions[entry_value] = this condition` (this overwrites the `None`).
  `is_satisfied()`: every predicate holds on its value's current `getValue()`.
- `are_conditions_met()` (the only visibility test): for each `(cond_value, condition)` of the value: with a `ValueCondition`, it must be satisfied (evaluated once per distinct condition);
  with `None`, `cond_value.is_dependent_value_active(self)` must hold. For `BooleanValue` that is `is_enabled()`; for `ModeValue` it is "the current mode is in this value's active-mode list"
  (false for a value that was never registered with a mode). All entries are ANDed. The test looks one level up only: a grandchild's visibility does not include its grandparent's.
- Visibility affects the click GUI only. Module logic reads values whether or not they are visible, except `BooleanValue.get_effective_value()` for hidden ones.

### Types

All rows: JSON object is `{"id": ..., ...}`. "Writes when" means non-default. "Reads" lists exactly which keys `loadJson` consults.

**BooleanValue** (`Value<bool>`): default as constructed. Ctor `(owner, name, [display_name,] default)`; helper `create(owner, name, default[, description])`.
`get_effective_value()` = false if `hidden` else value. `toggle()`, `toggle_if_valid()` (validator-checked).
JSON `{"id","value":"true"|"false"}`. Parse: empty string ignored, else `Boolean.parseBoolean` (case-insensitive "true", anything else is false).

**NumberValue** (`Value<f64>`): `(owner, name, format_pattern, unit_suffix, min, default, max[, increment[, description]])`.
`increment` default 0.01, `absolute_clamp_limit` 999999. `get_value()` falls back to the default when the stored value is null.
`set_value(x)`: null becomes default; clamp to ±absolute limit (NOT to min/max); round `round(x / inc) * inc` (`MathUtil.roundToIncrement`, `Math.round` = floor(x+0.5)); notify.
The GUI is what enforces `min..max`. `parse(s)` uses `set_raw_value`: parse f64, store as is (no round, no clamp), notify; empty string ignored.
JSON `{"id","value":"<Double.toString>"}`; Rust may write the shortest round-trip form, readers accept any f64 text.
`format_pattern` is a Java `DecimalFormat` pattern for display (e.g. `#.##`, `#`), default `#.##`. Display only.

**ModeValue** (`ConditionalValue<ModeSelection>`): `create(owner, name, [display_name,] [description,] default_mode, modes...)`.
`ModeSelection(name)` has `getSerializedName() = name with '§' removed`; subclasses `ModeOption`, `SubModuleValue`. `set_value` ignores a set to the current mode.
`selected_index` (first equal mode, else 0). JSON `{"id","value":"<serialised name>"}`. Parse: find a mode of this value whose serialised name equals the text, ignoring case; no match leaves the value unchanged.
Mode comparison is by identity, so two modes with the same name in one `ModeValue` cannot be told apart by JSON.

**ListValue<C>** (abstract `Value<List<C>>`): holds a mutable list; `default_value` is an immutable copy. Subclasses: `LimitValue`, `OptionalLimitValue`. Display "None" / first / "first +n". `copy_value()` clones the list.

**LimitValue** (`ListValue<ItemLimitData>`): item allow/block list. `ItemLimitData{name, metadata=-1, total_stacks, enabled=true}`.
Constructor of an entry parses `name:meta` (split on `:`, metadata int when parseable). `LimitValue.create(owner, id, name, accent_colour, entries...)` (default total stacks `-1`: `add_entry` forces `total_stacks=-1`).
JSON `{"id","value":[{"item-id":"b64:"+base64("<name>[:<meta>]"),"total-stacks":int,"enabled":bool}]}`. It is always written when `!is_default()`; `is_default` compares lists by element identity,
so any loaded list counts as non-default. Rust: compare by content, which only avoids writing an unchanged list.
Reads `value` (array); if it is an array, existing entries are removed and each element is parsed with: `item-id` (strip `b64:`, base64 decode, re-parse `:meta`), `total-stacks`, `enabled`. Bad elements are skipped. A matching id with a non-array `value` still returns true and leaves the list as it was.
Queries: `matches(stack)` = `is_valid(stack, false)` = list empty OR any enabled entry matches; `is_valid(stack, require_entry_when_empty)`; `does_not_match(stack)`; `find_entry(name)` (lowercase compare);
`matches_enabled_name_or_has_no_enabled_entries(name)`; `matches_held_item(include_offhand)` (main hand; off-hand only on the 1.12.2 branch, drop). `ItemLimitData.matches(stack)`: false if disabled;
name `slotN` matches the Nth hotbar slot (1-based); otherwise registry alias lookup via `ItemHelper.matchesItem(lowercase name, stack)` (alias to item class or predicate table in `unmap/ItemHelper.java`, belongs to the inventory spec), then numeric item id or display-name equality (lowercase) and, if `metadata != -1`, equal damage value.
Defaults are the lists `ItemLimitData.DEFAULT_BLOCK_BLACKLIST` and `INTERACTIVE_BLOCKS` (static lists of display names in `unmap/ItemLimitData.java`).
Accent colours: allow 0,170,0; neutral 170,170,170; block 170,0,0 (GUI only).

**OptionalLimitValue** (`ListValue<OptionalLimitEntry>`): string list with per-entry enable flag; `OptionalLimitEntry{value, enabled=true}`.
JSON `{"id","value":[{"item-id":"b64:"+base64(value),"enabled":bool}]}`. Read: same flow as LimitValue (`item-id` with optional `b64:` prefix, `enabled`).
`matches(s, default_when_empty)`: empty list returns `default_when_empty`, else any enabled entry equal to `s` ignoring case. `get_enabled_values()`. `is_default` is the base list rule (value text only, so toggling `enabled` alone does not persist).
`create(owner, id, name, accent, values...)` sets `default_value` to the initial entries, description "List of Names/Strings".

**StringValue**: `create(owner, name, default)`. JSON `{"id","value":s}`; parse stores the text as is. `set_base64_encoded(true)` wraps the value as `"b64:"+base64`.

**ColorValue** (`Value<[f64;4], bool>` composite): five child values created with owner = the ColorValue (children are not registered anywhere):
`"<name> hue"`, `"<name> brightness"`, `"<name> saturation"`, `"<name> alpha"` (NumberValues, min 0, max 255, default from the colour) and `"<name> rainbow"` (BooleanValue, false).
`create(owner, name, rgb_colour)` converts with `RGBtoHSB`: hue = h*255, saturation = s*255, brightness = b*255, alpha = colour alpha (0..255); `create_with_alpha` overrides alpha.
`to_rgb()` = `Color.HSBtoRGB(hue/255, sat/255, bri/255)`; `get_mutable_color()` clamps each channel to 0..255, converts, then sets alpha to `trunc(alpha)`.
JSON has no `value` key: `{"id", "hue2"?, "saturation2"?, "brightness2"?, "alpha2"?, "rainbow"?}`, each written only if that child is non-default (numbers, not strings; `rainbow` a JSON bool).
`is_default` = all five children default. Read: legacy keys `hue`, `saturation`, `brightness`, `alpha` are numbers on a 0..96 scale (`v/96*255`), the `*2` keys are 0..255 and applied after, then `rainbow` (bool).
Applied only if `matchesJsonId`. Rainbow tick (`advanceRainbowHue`): `hue += ClientSettings.rainbowSpeed`; if `hue > max || hue < min` then `hue = min`.

**BindValue** (`Value<BindSet>`): a configurable key list for a module setting. `create_with_key(owner, name, key)`, `create_empty`. `BindSet` = list of ints, `default_keys`, optional activation mode.
JSON `{"id","binds":[int,...],"value":null}`. Read: requires `binds` (array, else the call fails with an exception and the value is skipped); loads with VK/mouse encoding, section 3.
`is_default`: same set size and every default key present. Escape (27) and 0 are filtered out on load and on `setBoundInputs`.

**RandomValue** (`Value<[f64;2]>`): range with randomised draw. `create(owner, name, fmt, suffix, allowed_min, default_min, default_max, allowed_max[, increment[, description]])`. Increment default 0.01, absolute clamp 999999.
`get_random_value()` = `min + (max-min)*U[0,1)`. `min_int/max_int` truncate toward zero.
JSON `{"id", "minimum"?: number, "maximum"?: number}`, each key only if different from the default endpoint. Read: both absent returns false (value untouched); one absent uses the default for that end.
`set_range` stores the array, clamps both ends to ±999999 in place, then re-sets each end rounded to the increment (so no min<=max or allowed-range check on load).
GUI setters: `set_clamped_minimum(x)`: `x>max -> max`, else `x>allowed_max -> allowed_max`, else `x<allowed_min -> allowed_min`, then round; `set_clamped_maximum(x)`: `x<min -> min`, else `x>allowed_max`, else `x<allowed_min`.
`is_default` is the `double[]` rule.

**RandomClickDelayValue** (extends RandomValue): used only by KillAura and SilentAura (`attackRate`). Algorithm in section 7.

**EntityTargetFilterValue** (`Value<[bool;7]>`): `create_for_module(m)` names it `"Target Settings " + m.name`. Seven `BooleanValue` children (owner = this, ids are `"<label>" + this.id`, unregistered), in this order with defaults:
`Players` true, `Mobs` false, `Peaceful` false, `Neutral` false, `Ignore naked` false, `Ignore invisible` false, `Ignore behind walls` false.
JSON `{"id","value":"1000000"}`: seven chars `'1'`/`'0'` in that order. Read: sets child `i` to `s[i]=='1'` for `i < min(len, 7)`. `is_default` = all children default. `reset` also resets children. Any child change re-syncs the composite array (guarded against recursion).
Check order: section 8.

**StringMapValue** (`Value<LinkedHashMap<String,String>>`): `(owner, name, key_placeholder, value_placeholder)`. Default and initial: empty.
JSON `{"id","data":{"b64:"+base64(key):"b64:"+base64(value),...}}` (no `value` key; written when the map differs from empty). Read: needs `data` (an object, else returns false); clears the map; for each entry, if the key starts with `b64:` both key and value are decoded (`split(":")[1]`), else both are used raw.

**ItemLimitDataGroupValue** (`Value<List<ItemLimitDataGroup>>`): stub in the recovered Java: empty default list, empty `parse`, no custom JSON, no users. `ItemLimitDataGroup{entries, expanded = entries.len() > 4}`. Port only if a module needs it (none does); it serialises as `{"id"}` only and is therefore never written.

**SubModuleValue<T>** (`ModeOption` subclass): a mode entry whose name is the sub-module's name, holding the `SubModule` instance. `is_selected()` = owning ModeValue's value is this entry. See section 1.

JSON for values nested in a sub-module or a ModeValue use the dynamic id above. Mod `values` array element order = `all_values` order (registration order).

Value ids owned by non-`Mod` objects (FriendManager, EnemyManager, ClientSettings and the other global setting holders) register in `ValueManager` and are saved in each profile's `data.values` array
(`ValueManager.toJson`: skip owners of class Mod, UtilityMod, Macro, skip default and id-only objects). `ValueManager.loadJson` matches each element by id against registered values (first loaded wins per value).

## 3. Binds

Encoding of every int in `keybinds_2`, `BindValue.binds`, `Profile.data.keybinds` (all new-style):
- `> 0`: **Windows virtual-key code** (VK_*). Letters and digits are their ASCII codes (A=65, 0=48), F1=112..F12=123, F13..F24=124..135, Left/Right Shift 160/161, Left/Right Ctrl 162/163,
  Left/Right Alt 164/165, Space 32, Enter 13, Tab 9, Backspace 8, Caps 20, Esc 27, arrows 37..40, Insert/Delete 45/46, Home/End 36/35, PageUp/Down 33/34,
  numpad 0..9 = 96..105, `*` 106, `+` 107, `-` 109, `.` 110, `/` 111, NumLock 144, ScrollLock 145, `;` 186, `=` 187, `,` 188, `-` 189, `.` 190, `/` 191, `` ` `` 192, `[` 219, `\` 220, `]` 221, `'` 222.
  Default GUI bind is 161 (Right Shift).
- `< 0`: mouse button `b` stored as `b - 100` (`-100` left, `-99` right, `-98` middle, `-97` button 4, `-96` button 5). Display name `"M" + (code+100)`.
- `0`: unbound; dropped on load. `27` (Escape) is dropped on load and by `setBoundInputs`.

Legacy `keybinds` (module objects only, `loadBoundInputs(arr, convert=true)`): positive entries are **LWJGL2 DirectInput scancodes** and are converted by
`KeyboardCodeUtil.convertLegacyKeyCode` (array of 10000, unmapped = 0, dropped; index above 9999 gives 0). Negative entries are kept as is. Table:
1→27; 2..10→49..57; 11→48; 12→189; 13→187; 14→8; 15→9; Q W E R T Y U I O P (16..25)→81 87 69 82 84 89 85 73 79 80; 26→219; 27→221; 28→13; 29→162;
A S D F G H J K L (30..38)→65 83 68 70 71 72 74 75 76; 39→186; 40→222; 41→192; 42→160; 43→220; Z X C V B N M (44..50)→90 88 67 86 66 78 77; 51→188; 52→190; 53→191; 54→161; 55→106;
56→164; 57→32; 58→20; 59..68→112..121; 69→144; 70→145; 71..73→103 104 105; 74→109; 75..77→100 101 102; 78→107; 79..81→97 98 99; 82→96; 83→110; 87→122; 88→123;
100..105→124..129; 112→21; 113→130; 121→28; 123→29; 141→146; 146→186; 156→13; 157→163; 179→188; 184→165; 197→19; 199→36; 200→38; 201→33; 203→37; 205→39; 207→35; 208→40; 209→34; 210→45; 211→46; 218→12.
(`Profile` JSON `data.keybinds` is read with `convert=false`, so it is always VK-style.)

GLFW to VK (needed by Horizon's input hooks, Vape's `GlfwToVirtualKeyCodeMap` + `ClientSettings.getPlatformKeyCode`): `vk = table[glfw]` when non-zero, otherwise `glfw` itself (so letters and digits pass through).
Table: 32→32, 39→222, 44→188, 45→189, 46→190, 47→191, 59→186, 61→187, 91→219, 92→220, 93→221, 96→192, 256→27, 257→13, 258→9, 259→8, 260→45, 261→46, 262→39, 263→37, 264→40, 265→38, 266→33, 267→34, 268→36, 269→35,
280→20, 281→145, 282→144, 283→44, 284→19, 290..313 (F1..F24)→112..135, 320..329 (KP0..KP9)→96..105, 330→110, 331→111, 332→106, 333→109, 334→107, 335 (KP Enter)→13, 340→160, 341→162, 342→164, 344→161, 345→163, 346→165.
Left Super (343), Right Super (347), Menu (348) and KP_EQUAL (336) have no entry and would stay as raw GLFW codes: a latent collision with VK numbers; choose to ignore those keys in binds.
Mouse: GLFW button `b` maps to bind code `b - 100` (0 left, 1 right, 2 middle, 3 and 4 side buttons). Profile binds reject codes whose `code + 100 <= 1` (left and right mouse).

Event flow: keyboard goes `EventKeyPress.fire`: when a screen is closed (`currentScreen == null`), `key > 0` and `down`, every profile gets `activate_if_matched(key)`; then every module gets `Mod.u(event)`.
`Mod.u` returns early when `key <= 0`, the bind list is empty, or a screen is open. Otherwise `bind.handle_input(key, down)`; if it returns true the key event is cancelled (the game never sees the key).
Mouse: `EventMouseButton.fire` computes `code = button - 100`; on press, profiles first (first profile that matches wins and the event returns); then every module with a non-empty bind gets `handle_input(code, down)` (no screen check, return value ignored); the click is not cancelled.

`Bendable.handle_input(code, pressed)` (TOGGLE and the base): ignore releases; `activate_if_matched(code)`:
- empty list: no. One entry: fires if equal to `code`.
- several entries (chord): count entries that are equal to `code`, or are negative with that mouse button currently down, or are positive with that key currently down; fires when the count equals the size.
  This also fires for an unrelated key pressed while the whole chord is held, because `code` need not be a member. Recommended deviation: require `code ∈ binds`.
- Fire = `on_bind_activated()` (module: `toggle()`; profile: switch profile) then notify bind-change listeners. Return value = fired.

HELD (`ModBendable.handle_input`, mode `"HELD"`): ignore codes not in the list. On press: if all other bound inputs are down (`ClientSettings.isInputDown`: negative = mouse, positive = key), enable the module if it is off, return true; else false.
On release of any bound input: if the module is on, disable it and return true.
Mode is stored per module as `bind_mode`: `"TOGGLE"` or `"HELD"`; an unknown string resets to TOGGLE. All modules support the mode (`supports_activation_mode` true for `ModBendable`); `BindSet` and `Profile` do not (TOGGLE only).

## 4. Profiles and settings

The recovered Java does not contain the on-disk layer: standalone config is read through `NativeBridge.gp("all")` (a native call returning base64 of one JSON document; the recovered stub returns a default), and with a server account profiles come from the backend.
So the original file names and directory (`~/.vapeclient/`, see `ClientLifecycleLogWriter`) cannot be taken from Java. The layout below is **ours**, built on Vape's JSON shapes, as the guide asks.

Disk (Horizon): `Host::data_files()` root `horizon-mod-data/openvape/`:
- `profiles/<name>.json`: one profile object, exact shape of one value of Vape's `profiles` map. File name is the profile name with path characters replaced; the `name` field inside is authoritative.
- `global.json`: `{"friends": [...], "otherdata": [...], "active_profile": "<profile name>"}`. `friends` and `otherdata` are Vape's; `active_profile` is our addition.
- `import/`: a player drops a full Vape config (root `{"friends","profiles":{uuid:profile},"otherdata"|"otherData"}`) here; split it into the files above. Accept both `otherdata` and `otherData`.

Profile object (`Profile.toJson`):
```json
{ "uuid": "<local uuid>", "profileId": "<online uuid, optional>", "name": "<max 47 chars written>",
  "version": "4.21",            // "vapeVersion" in the remote form; read either
  "data": { "modules": [], "favorites": {"modules": ["LeftClicker"]}, "values": [], "macros": [], "search": [],
            "frames": [], "keybinds": [], "sortOrder": 0, "enabled": {"<Module>": true}, "legit_enabled": {"<HudModule>": true} },
  "is_public": false, "updated": 1700000000000, "original_uuid": "<optional>", "metadata": "<optional, drop>" }
```
- `name`: written truncated to 47 chars when longer than 48; read: a `b64:` prefix means base64.
- `data.modules`: array of `Mod.toJson` objects of top-level modules (section 1/2): `{"name","keybinds_2"?,"bind_mode"?,"values"?:[...],"visible"?}`; modules whose object has only `name` are omitted.
  `keybinds_2` is written only when (`default_keybind == 0 && count != 0`) or (`count == 1 && key != default`). A module whose default is non-zero and which got cleared or given two keys is therefore not saved; it reloads with the default. Keep this quirk or fix it deliberately.
  On load, a module object that has neither `keybinds_2` nor `keybinds` resets the bind to `[default_keybind]` (when non-zero) and mode to TOGGLE.
- `data.favorites`: `{"modules":[names]}`. Default favourites: LeftClicker, AimAssist, Reach, Velocity. Built-in profiles first clear the list and then select their own.
- `data.values`: global (non-module) values, `ValueManager.toJson`. `data.macros`, `data.search`, `data.frames`: macros, search history and GUI frame positions (frames only applied when setting `Frame positions per profile` is on). Out of scope for core.
- `data.keybinds`: the profile's own switch bind (VK encoding, no left/right mouse). `data.sortOrder`: index in the profile list (written from the current list order; read to sort ascending).
- `data.enabled`: `{moduleName: true}` for every enabled non-HUD module. `data.legit_enabled`: `{name: bool}` for every HUD module (all of them, true and false).
  Apply (`applyProfileModuleStates`, only when `Auto-load module states` is on, default true): suppress toggle notifications; for each module that is not HUD and not category NONE:
  if listed and visible and not already enabled: enable it; if not listed and enabled (and not the ClientSettings module, `gui_color != 0`): toggle it off. When applying a profile the manager first runs `disableNonHudModules`.
- Load order inside `Profile.loadData`: `values`, `modules`, `favorites`, `macros`, `search`, then module states, then `sync_sub_modules(true,true)` on enabled modules, `disableHiddenModules`, then frames.
- Save (`captureCurrentState`): serialise the live state into `data` (modules with `includeDefaults=false`), refresh `enabled`/`legit_enabled`, set `version` to `"4.21"`, `updated` = now ms.

`setActiveProfile(p)` (`ProfilesManager`): no-op if already active; `resetAllSettings()` (every module: bind to `[default_keybind]`, `visible = default`, every value `reset()`; every global value reset), then `p.apply()`, mark dirty, post `ProfileChange(prev, p)`.
`switchProfile(p)`: first `captureCurrentState()` of the active profile, then `setActiveProfile`.

Choosing the active profile: Vape has no "active" key of its own; after load, `getActiveProfile()` returns the first profile of the list (sorted by `sortOrder`) when none is set.
A local-settings value `selectedprofile_uuid` (alias `selectedprofile`, base64-encoded, in `otherdata`) selects one: on load its text is matched first as an online UUID, otherwise as a profile name (case-insensitive).
We use `active_profile` in `global.json` for the same purpose. With no profiles at all, built-ins are created: **"Modern PVP"** (favourites: Triggerbot, AimAssist, HitSwap, AutoMace, Sprint, CrystalAura, AutoTotem, AutoAnchor, WindCharge; selected when the game is 1.21.0 or later)
and **"Classic PVP"** (AimAssist, LeftClicker, JumpReset, HitSelect, Sprint, Backtrack). The first applicable one becomes active.

Global settings (`otherdata` array): entries are either local values (`{"id":"<setting>","value":"..."}`, only non-default) or wrapper objects `{"enemies":[...]}`, `{"frames":[...]}`, `{"inventoryManager":{...}}`.
Local values worth keeping (class `PublicProfileSettings`, ids and defaults): `Auto-load module states` true, `Frame positions per profile` false, `Notifications` true, `Toggle alert` false (dependent of Notifications), `Profile switch` false (profile-switch notification),
`Friend notifications` true, `GUI Bind` (BindValue, default 161), `GUI style` (mode: central or frames GUI), `Volume` 0..100 default 50, `Muted` false.
Dropped: `Save to Cloud`, `Auto save`, `alteningKey`, `alts`, `Language`, and everything in `PublicProfile*`, `Online*`, `RefreshableSettingsPayload`, `SettingsPayload`, `GlobalSettingsPayload`, `ProfilesSyncPayloadBuilder`, `ProfileRemoteMetadata`, `LegacyPublicProfile`, `DualJsonArrayPayload`, `SettingsDataType`, `SettingsScope`, `sync/*`: backend and account only.
`ProfileSnapshot`, `ProfileModuleSnapshot(+OrderComparator)` and `ValueSnapshot` serve the GUI profile editor (editing a profile without applying it): skip until the editor exists.
`ConfigJsonUtils` helpers (`getString/getBoolean/getInteger/getLong/getDouble/getJsonArray/getJsonObject` return null on missing, null or wrong type; `getDecodedBase64String` strips `b64:`): port as lenient accessors. Text encoding is standard base64 with padding, UTF-8.
Autosave: every `notify_changed` marks dirty and a debounce worker saves; Rust: dirty flag plus a save on world leave/unload and every few seconds while dirty.

## 5. Control claims

`ModuleControlClaim`: `owner`, `pending_owner`, `claimed`, `priorities: Map<ModuleId, i32>` (default 0), `priority_aware`.
- `try_claim(m)`: aware: fails when `claimed`, or when a pending owner exists and is not `m`; otherwise clear pending. Success: `owner = m, claimed = true`. Non-aware claims always succeed (last one wins).
- `try_acquire(m)`: success from `try_claim`; otherwise, aware and claimed and `m != owner`: fail if a pending owner other than `m` exists; fail if `prio(m) <= prio(owner)`; else `pending = m`. Always returns false in this branch.
  The pending owner gets the claim the next time it calls `try_acquire`, after the current owner released. An owner calling `try_acquire` again gets false (use `is_owned_by` first).
- `release(m)`: aware: if `m` is the pending owner: clear pending and return true (the owner is not touched); else if `m != owner`: return false. Otherwise `owner = None; claimed = false; return true`.
- Plain-flag API: `set_claimed(b)`, `mark_claimed()`, `clear_claimed()`, `is_claimed()`.
No code resets claims per tick. Each user releases explicitly (usually in `on_disable` or when its task ends). Rust: the registry should also release every claim held by a module when it is disabled.

`RotationControlClaim` (aware): `is_blocked_for(m)` = (`claimed && owner != m && !(prio(m) > prio(owner))`) or (`has_pending && pending != m && prio(pending) > prio(owner)`);
`is_owned_by(m)` = `claimed && owner == m && !has_pending`; `acquire(m)` = `acquire(m, false)`;
`acquire(m, allow_preemption)`: if preempting, claimed, `m != owner` and the active rotation controller is adaptive: when `prio(m) > prio(owner)` or the controller is in relative mode, clear pending and `release(owner)`; then `try_acquire(m)`.
Callers use `is_owned_by(m) || acquire(m)` and check `is_blocked_for(m)` to pause themselves.

The eight shared claims (`SharedModuleControlClaims`), with the semantics of the boolean ones:

| claim | kind | meaning | users |
| --- | --- | --- | --- |
| `rotation` | priority aware | who may steer the view/silent rotation | below |
| `primary_action` | priority aware, used as a flag | attack key is held back (lag/blink) | HitFlick (mark/clear), LagBlockHitMode (prio 5), FakeLag packet-delay sub-module, legacy FakeLag combat queue mode |
| `secondary_action` | priority aware | use key held back | KnockbackDelay (prio 5) |
| `right_click_use` | flag | "something owns the use key", `block_use()` sets, `clear_claimed()` clears | sets: AutoMace, BlatantScaffold, TellyBridge, PearlCatch, AutoLadder. reads: FastPlace, RightClicker, AutoMace |
| `mouse_buttons` | flag (`lock/unlock/is_locked`) | blocks the clickers | lock: Clutch, AutoLadder. reads: LeftClicker. BowAimbot holds it |
| `movement_input` | flag (`lock/unlock/is_locked`) | blocks player movement keys | lock: BlatantScaffold, TellyBridge. reads: AimAssist, Sprint, AutoLadder. also held by BowAimbot, BlockIn, Clutch, AntiAFK |
| `render_pass` | flag (`block_render`, `is_render_blocked`) | set by the renderer wrapper around its own nested world render, cleared afterwards, so FreeLook/Freecam do not re-enter | EventRender3DCallback, EntityRenderer; reads: FreeLookHudModule, Freecam |
| `mouse_over_update` | flag | when set, `MouseOverRayTraceUpdater` leaves the vanilla crosshair target alone | BedBreaker (set/clear), CrystalAuraPlacement holds it |

`rotation` users and priorities (`set_priority(this, n)`; 0 when none is set): Freecam 100, AutoTotem 99, Clutch 60, AutoLadder 50, MLG 10, BlockIn 9, AutoAnchor 8, PearlCatch 7, AutoPearl 7, BowAimbot 7,
Scaffold 6, HitFlick 6, CrystalAura 6, WindCharge 6, AutoMace 5, SilentAura 5, AntiAFK 0, CrystalAura target and placement sub-modules (they hold the claim; priority set by CrystalAura 6).
KillAura and AimAssist do not use the claim (AimAssist applies mouse deltas directly, section 6).
Scaffold's edge-sneak helper also acquires and releases it.

`AttackCancellationAdapter.set_cancelled(bool)`: one interface over two sources of an attack, the physical attack-key event (`PhysicalAttackCancellationAdapter`) and a synthetic attack request from a clicker
(`SyntheticAttackCancellationAdapter`, `AttackKeyController.requestSyntheticAttack(module)`). Modules that cancel or delay hits (HitSelect, WTap, block-hit modes) hold an adapter and do not care which source it is.
`FallRescuePriorityManager` (singleton): `should_stand_down(self, player)`: false if the player is null or a game-state predicate holds (`player.b$..Z$fqlxe4()`, unresolved);
AutoLadder stands down when Clutch is covering the fall; MLG stands down when Clutch or AutoLadder covers. Covering = module enabled and (`is_rescue_engaged()` or `can_handle_fall(player)`).
Results are cached per hash of (x, y, z, motion x, y, z, fall distance), so each state is computed once per tick.

## 6. Rotation

Everything here works in degrees, Minecraft convention (yaw 0 = +Z, pitch positive = down). `wrap_to_180(a)`: `a %= 360; if a >= 180 {a -= 360}; if a < -180 {a += 360}`.
`RotationAngles{yaw, pitch}`: `add`, `subtract`, `normalize_yaw`, `magnitude = |yaw|+|pitch|`; `has_same_yaw` = wrapped difference `< 0.1` or `> 359.9`; `approximately_equals` = same yaw and `|dpitch| < 0.1`;
`is_within(o, tol)`: yaw diff of wrapped values `< tol` or `> 360-tol`, and pitch diff `< tol`.

**Aim maths** (`RotationVectorMath.H(eye, target, current_yaw, normalize_yaw)`): `d = eye - target`; `yaw = atan2(d.x, -d.z)` (deg); `pitch = atan2(d.y, hypot(d.x, d.z))` (deg);
if `normalize_yaw` and `|wrap(trunc((yaw - current_yaw) % 360))| > 90` then `pitch = 90` before conversion. Returns (yaw, pitch) as f32. `eye` = player position with eye height.
`RotationVectorMath.l(a, b)` = (wrap(b.yaw) - wrap(a.yaw) folded into (-180, 180], b.pitch - a.pitch).

**Mouse emulation and sensitivity grid** (the "GCD fix"): rotations are never applied as raw angles. A controller produces fractional `pending_yaw/pitch` "mouse units", and each update turns whole units into one mouse delta:
`s = sensitivity*0.6 + 0.2; scale = s^3 * 8; delta = trunc(pending) * scale` (yaw) and likewise for pitch; the remainder `pending - trunc(pending)` stays. One mouse unit equals `scale * 0.15` degrees (the vanilla factor).
Applying a delta (`applyMouseDelta`): `yaw += delta_yaw * 0.15`; `pitch -= delta_pitch * 0.15`, clamp pitch to ±90; previous-tick rotation fields shift by the same amount. In `MouseRotationController.applyPendingMovement` the pitch delta is passed negated.
So the result always sits on the player's sensitivity grid. `sensitivity` is the 0..1 option, sampled once per tick (`RotationManager.mouseSensitivity`).

**MouseRotationController** (abstract): `speed=1.0`, `tolerance=3.0` degrees, `pending_yaw/pitch`, `yaw_distance/pitch_distance` (degrees moved so far, accumulate `|delta*0.15|`), `complete`, `retain_after_completion`, `randomize_movement`.
`update(player, screen)`: skip if player is null or a screen is open; `yaw_done = update_yaw(); pitch_done = update_pitch(); complete = both && |pending_yaw| < 1 && |pending_pitch| < 1`.
`apply_pending_movement`: when `randomize_movement`: per elapsed millisecond run `update_jitter` (`jitter_ticks++`; at `>= 250 + rand(50)` reset it to a random value in [-100, -50) and re-pick `yaw_dir ∈ {-1,0,1}`, `pitch_dir = -(pick)`; each ms each axis step is zeroed with probability 0.2 and while `jitter_ticks < 0` always;
with probability 1/20 `yaw_jitter += yaw_dir`, `pitch_jitter += pitch_dir`; a yaw jitter against the sign of `pending_yaw` is reset to 0), then add `yaw_jitter` and `pitch_jitter` to the pending values and clear them after the step. Then the integer-unit step above runs.
Apply is skipped while a screen is open or Freecam is enabled.

**FixedRotationController(target_yaw, target_pitch)**; `UNSET_ROTATION = -999` on an axis means "leave this axis alone" (that axis reports done). Options: `clamp_step_to_remaining`, `scale_axes_proportionally`, `restore_captured_rotation`, and acceleration modes `angle_based`, `linear`, `cubic` (checked in that order, first set wins).
Per update, for yaw (pitch is symmetric):
```
scale = (sens*0.6+0.2)^3 * 8
pred_yaw   = cur_yaw   + (int)pending_yaw * scale * 0.15
pred_pitch = cur_pitch - (int)(-pending_pitch) * scale * 0.15     // cur_pitch == -90 is treated as -89.99 for the pitch axis
yaw_err   = wrap((target_yaw   - pred_yaw)   % 360)
pitch_err = wrap((target_pitch - pred_pitch) % 360)
outside_tolerance(e) = round(|e| / (scale*0.15)) > max(round(tolerance / (scale*0.15)), 0)
if !outside_tolerance(|yaw_err|) { return done }
step = speed * 0.25
ratio = |yaw_err| / |pitch_err|; if scale_axes_proportionally && ratio < 1 { step *= ratio }
step = accel_yaw(step, |yaw_err|)
pending_yaw += sign(yaw_err) * step          // with clamp_step_to_remaining: step = min(step, |yaw_err| / (scale*0.15))
return not done
```
Yaw acceleration: `angle_based: step * (225 + e) / 180`; `linear: step + e*0.05`; `cubic: n = e/100 + 0.7; step * clamp(0.4 + 2n^3 + n^2, 1, 4)`.
Pitch acceleration: `angle_based: step * (135 + e) / 90`; `linear: step + e*0.05`; `cubic: n = e/75 + 0.7; step * max(1, 0.4 + 2n^3 + n^2)` (no upper cap).
`pre_mouse_update` hook: with `restore_captured_rotation`, put the player's yaw, previous yaw, pitch and previous pitch back to the values captured at the start of the frame (`capture_player_rotation`), undoing mouse movement so the camera does not follow.
`ThresholdFixedRotationController(player, dyaw, dpitch)`: target = (yaw - dyaw, pitch - dpitch); axis done when its `yaw_distance >= |dyaw|` (resp. pitch) or aligned; complete when both axes are done.
`PointRotationController(Vec3)`: Fixed, recomputes the target angles every update from a world point with `RotationVectorMath.H(eye, point, cur_yaw, normalize_yaw=true)`.
`WorldPointMouseRotationController(x,y,z)`: no smoothing maths; per update, if the yaw difference to the point exceeds `tolerance`, add or subtract `speed` to the pending yaw (direction from `RotationUtil.k`/`T`), same for pitch with `RotationUtil.H`/`h`. Unused by core modules, port on demand.

**AdaptiveRotationController** (silent rotation, extends Fixed): keeps its own `current_yaw/pitch` (the rotation the server and renderers see) separate from the player's real view; `apply_mouse_delta` adds to those instead of the player:
`current_yaw += dy*0.15; current_pitch = clamp(current_pitch - dp*0.15, -90, 90)`.
`relative_mode` (default false): when true, `current` is an offset from the reference entity's (default local player's) rotation and the target is (0,0); rendered yaw = `ref.yaw + current_yaw`, pitch = `clamp(ref.pitch + current_pitch, -90, 90)`.
`refresh_target_rotation` each update: relative: target (0,0); else target = `calculate_rotation(point)` (same aim maths, `normalize_yaw=false`) or the fixed angles, plus `yaw_offset` on yaw.
`update`: skip if player null or (`block_when_screen_open` and screen open); refresh target; yaw/pitch update as Fixed but on `current_*`; `complete = both done && pending < 1`; when not relative, complete and `!retain_after_completion` (retain = `!relative_mode`) it flips to relative mode.
`set_relative_mode(true)`: normalise so the player's yaw is within 180 of `current_yaw` (adding multiples of 360 to the player's yaw, previous yaw and body yaw), `current_yaw = wrap(-(ref.yaw - current_yaw))`, `current_pitch = clamp(-(ref.pitch - current_pitch), ±90)`;
`set_relative_mode(false)`: `current += ref.rotation`. Both set `complete = false`.
`post_render_tick` in relative mode without a reference entity: subtract the player's yaw/pitch change since the frame start from `current_*` when that moves `current` toward 0 (so the offset stays anchored while the player turns).
The wave jitter helpers (`updateJitter`, `calculateYaw/PitchJitter`) are private and not called in the recovered code: dead, skip. `copy_from(other)` copies all state when swapping controllers.

**RotationManager** (singleton, drives the active controller). State: `active_controller`, `managed_yaw/pitch` (rendered rotation of the adaptive controller), motion/previous-motion yaw and pitch, render body yaw, saved key states.
- `set_controller(c)`: no-op if same. Adaptive to adaptive: old goes relative and complete; new goes absolute and starts from the old one's rendered yaw/pitch. First adaptive controller: `managed_*` = its rendered angles.
- `release_controller(c)`: adaptive: `set_relative_mode(true)`; others: `retain=false, complete=true`.
- Pre-tick (`EventPreTick`, LOWEST): sample sensitivity; clear cached mouse-over; refresh reach ray traces; drop the controller if the player is null, or it is complete and not retained.
  Controller catch-up: `target_updates = round(50 * time_scale)`, `remaining = max(target - updates_done_this_tick, 0)`, run that many updates; reset the counter. `time_scale = ref_scale / cur_scale` with `ref_scale = 0.5^3*8 = 1` (sensitivity 0.5 as reference) and `cur_scale` as above, so lower sensitivity runs more updates per tick.
  Adaptive: `managed_yaw = rendered_yaw`, `managed_pitch = clamp(rendered_pitch, ±90)`; recompute the crosshair target from the managed rotation.
- Pre-render-tick: same drop rule; `elapsed_ms * timer_speed * time_scale` updates are accumulated and run (`advance_controller_updates` rounds the accumulator and carries the remainder). So the nominal rate is one update per game millisecond at sensitivity 0.5. Then `capture_player_rotation`, and `pre_mouse_update` / `post_render_tick` hooks are armed for the frame.
- Outgoing rotation: `EventPreMotion` (HIGHEST): with an adaptive controller, set the packet yaw/pitch to `managed_*`. Render side: when motion rotation differs from the player's, body yaw is smoothed for the third-person model
  (`body += wrap(target - body) * 0.3`, head clamped to ±75 from body, extra `0.2 * head_delta` when `head_delta^2 > 2500`) when setting `Third person aim view` is on.
- `EventThreadBoundPreTick`: with an adaptive controller, temporarily set the real player yaw/pitch to `managed_*` for the tick body (`apply_managed_rotation(true)`), restore afterwards (`PostTick`).
- Movement correction (client setting `Movement correction`: None / Slow / Proper): with an adaptive controller and the setting on, `on_pre_local_player_tick` remaps W/A/S/D so the player still moves relative to the real camera:
  `movement_yaw = camera_yaw + {fwd+left: +45, back+left: +135, left: +90, fwd+right: -45, back+right: -135, right: -90, back: +180}` (`adjustMovementYaw`); applied yaw = managed yaw (Proper) or `movement_yaw + 180` (Slow);
  `rel = wrap(wrap(applied) - movement_yaw)`, `fwd = cos(rel)`, `left = -sin(rel)`, thresholds 0.4 (0.075 while a movement task is active); press forward if `fwd >= th`, back if `fwd <= -th`, left if `left >= th`, right if `left <= -th`.
  Key states are saved and restored in `EventPostLocalPlayerTick`. `forward_movement_override` (NONE/PRESS/RELEASE) forces forward (HitFlick, WTap).
- `player.getViewYaw/Pitch` return FreeLook's saved rotation while FreeLook is active.

`PlayerMouseRotationApplier`: `apply_mouse_delta(player, dy, dp)` (yaw += dy*0.15, pitch -= dp*0.15, clamp, shift previous fields, set head yaw and notify FreeLook), `apply_tracked_mouse_delta` (same on the FreeLook-aware view rotation, used by clicker jitter and AimAssist),
`apply_local_mouse_delta` (no head/FreeLook sync), `set_local_rotation(yaw, pitch)` (absolute, clamp pitch, shift previous fields). Callers: ClickEngine jitter, AimAssist (targeting and rotation sub-modules), AutoMace and Clutch fixed controllers.
Controller creators: AutoLadder, Clutch, AutoAnchor, BowAimbot, CrystalAura (target and placement), BlockIn, WindCharge, AutoTotem, PearlCatch, AntiAFK, MLG use Adaptive when their `Silent aim` option is on, else Fixed or Point; Scaffold and BlatantScaffold use Fixed.
In Horizon, a "silent" rotation can only be shown through `set_local_rotation` plus packet-time override; if the host cannot override the outgoing rotation, Adaptive degrades to Fixed with `restore_captured_rotation`. Say so in each module spec.

## 7. Clicks

Used by LeftClicker, RightClicker, SilentAuraClicker (via `ClickEngine`), and KillAura and SilentAura (via `RandomClickDelayValue`). `ClickButton{RIGHT, LEFT}`.

**ClickEngine.calculate_next_click_delay()** (ms): `min = cps.min_int(); max = cps.max_int()`; `span = max - min`; `selected = span <= 0 ? min : rand(span) + min + 1` (uniform in `[min+1, max]`).
Randomisation mode index (ModeValue `Randomization`; `null` = 2): mode 0 returns `1000 / selected` (integer division) and nothing else. Modes 1 and 2 (any non-zero) call `AutoClickerTimingState`:
`configure_cps_range(min, max)` then `get_next_delay_millis()`. (The recovered file also holds an orphaned older "burst" algorithm after this method, not reachable; mode 1 used to be a separate pattern. Treat modes 1 and 2 as the same.)

**AutoClickerTimingState** (per engine; seeded randomness, any PRNG will do; Java seeds from account tier through splitmix64). Constants: drift interval 1200..3200 ms, target interval 30000..90000 ms, idle reset 1200 ms, `MAX_FATIGUE = 0.4`, `repeat_delay_chance = 0.06`.
`configure_cps_range(min, max)`: `lo = max(0, min) * 1.5`, `hi = max(lo_raw, max) * 1.5` where `lo_raw = max(0,min)`, both floored at 0.5; `minimum = lo`, `maximum = max(lo + 0.1, hi)`. On first use `target = mid`, `current = clamp(target + 0.25*normal(), min, max)`.
`normal()` = `(sum of 6 U[0,1) - 3) * 1.22474487139` (approximate standard normal). `noise()`: with p<0.12: `(U-0.5)*3`; p<0.17: `normal() * (1.4 + 0.6U)`; else `normal()`.
`get_next_delay_millis()` per call, `now` = ms clock:
1. First call: schedule next drift and target-change times (`now + 1200..3200`, `now + 30000..90000`), `target_offset = (2U-1)*0.75`, `target = clamp(mid + offset, min, max)`.
2. If idle (`now - last_click >= 1200`): `fatigue = max(0, fatigue - 0.004 * min(5000, idle)/10)`; `burst_clicks = (U<0.7) ? 2 + rand(4) : 0`; `repeat_delay_chance = 0.03 + 0.06U`; `pause_offset = 0.04U`.
3. Every `80 + rand(120)` clicks: re-roll `repeat_delay_chance` and `pause_offset` as above.
4. Drift due: `current += 0.25*(target - current) + 0.45*normal()`; with p 0.03 `current += (U-0.5)*1.2`; clamp; reschedule.
5. Target change due: new `target_offset`, `target = clamp(mid + offset)`; reschedule.
6. `eff = current`; if burst clicks remain: `eff *= 1 + 0.05*(0.4 + 0.8U)`, decrement. `eff *= 1 - min(0.4, fatigue)`; clamp to [min, max].
7. `delay = (1000/eff) * exp(0.24*noise()) + rand(max(1, 35 + (rand(11)-5)) + 1)`; burst click: `+ rand(15)`.
8. If `prev_delay > 0` and p < `repeat_delay_chance`: `delay = prev_delay + rand(7) - 3`. With p 0.07: `delay *= 0.7 + 0.2U`.
9. `pause_chance = min(0.04 + 0.12*fatigue + pause_offset, 0.18)`; with that probability `delay += 50 + rand(101)`.
10. `fatigue = min(0.4, fatigue + 0.015)`; `last_click = now`; `prev_delay = max(1, trunc(min(delay, i32::MAX)))`; return it.
Note the 1.5 CPS scaling in step `configure`: the engine aims at 1.5x the configured CPS; the click cycle then adds the hold/release split below.

**Click cycle** (`ClickerMod.runClickCycle`, worker thread every 5 ms in Java; Rust runs it per tick or from a timer that only enqueues actions): skip with a screen open or window unfocused;
if the activation is not held (`holdToClick` ? attack key physically down : left/right mouse in the engine's config) clear `activation_was_held` and return; on the first held poll record the time and wait `50 + start_delay_ms` ms;
require `can_click` (player exists, item restriction `Items` whitelist matches the held item when enabled) and not `should_block_click`/`should_defer_attack`. Then, with `d = next_delay - 5`:
- if `cps.min > 20`: `release_fraction = ((30 + (rand_i32 % 10)) + 40*scale) / 100` with `scale = (100 - min(d, 99) + 45) / 100`. (`rand_i32 % 10` keeps the sign: -9..9.)
- else: first `if d - 50 <= 0 { d = 45 }`, same formula.
- `hold = d * (1 - release_fraction)`, `release = d * release_fraction` (truncate to ms). Press the button (attack: synthetic attack request through `AttackKeyController` if the owner is a module, else attack key down; right: use key), then optionally also press use (block-hit simulation), sleep `hold`, release, sleep `release`.
- Jitter (`generate_jitter` on every press when the option is on): `h, v ~ U[-7, 7]`, `steps = (|h| + |v|) * 0.45`; each tick while steps remain, `pending_yaw += h/steps`, `pending_pitch += v/steps`; each frame the whole part is applied as a mouse delta
  (`yaw_units * scale`, `pitch_units * scale`, `scale` from the sensitivity grid), then the pending values are reduced to the fractional part (`floor(frac(x))`, always 0 in the recovered code, so the remainder is dropped).

**RandomClickDelayValue.has_click_delay_elapsed()**: returns `timer.elapsed_ms() >= calculate_next_delay_millis()` (a new delay is drawn on every poll; the timer is not reset here; callers call `reset_click_timer()` after attacking).
`has_click_delay_elapsed(ms)` compares against a given delay. `calculate_next_delay_millis()` as recovered (note: with `min <= max`, as is normal, `selected` is always `max` CPS, probably a recovery naming swap; port literally and say so):
```
span = min_int - max_int
selected = span <= 0 ? max_int : rand(span) + max_int + 1;  if selected == 0 { selected = 1 }
if !burst_active {
    delay = 1000 / selected                        // integer
    if rand(4) == 1 { burst_active = true; burst_len = 1 + rand(5) }
    else if rand(10) != 1 && rand(10) == 1 { burst_active = true; burst_len = 5 + rand(10) }
}
if burst_active { burst_progress += 1; if burst_progress >= burst_len { burst_progress = 0; burst_active = false } }
if rand(48) % 10 == 0 && !burst_active { delay += rand(45) + 25 }      // delay spike, 25..69 ms, sticks until the next recompute
return delay
```
The delay is only recomputed when no burst is active, so during a burst the same (possibly spiked) delay is returned.

## 8. Targets

**Order of checks in `EntityTargetFilterValue.is_valid_target(entity)`** (first failing check returns false; the Java mapped class in parentheses):
1. entity null; or its id is in the client's reserved set (negative ids of Vape's own fake entities; Rust: none unless fake entities are spawned);
2. `!peaceful && entity is AmbientCreature` (bats);
3. `entity == local player`; 4. not a `LivingEntity` (EntityLivingBase); 5. (1.7.10 only: ArmorStand, drop);
6. health `<= 0`;
7. `ignore invisible` and entity is "invisible" (`RotationUtil.k`): invisible flag set, nothing in main hand, and for players also no armour in any slot;
8. `ignore behind walls` and `!player.canSee(entity)`;
9. `FriendManager.is_friend(entity)` (name or uuid string, targeted friends only): reject;
10. classify: `is_player` = other-player entity (`EntityOtherPlayerMP`); `is_mob` = `Monster`, `Slime`, `Ghast`, `EnderDragon`; `is_peaceful` = `Animal`, `Villager`, `SnowGolem`;
11. players: if `!players` reject; if the name is an enemy accept immediately (skips the checks below); if `ignore naked` and the player is naked (nothing in main hand and all armour slots empty) reject; if `is_teammate(local, entity)` reject; accept iff `!is_bot(entity)`;
12. non-players: `is_mob && !mobs` reject; `is_peaceful && !peaceful` reject; finally accept iff `is_mob || is_peaceful || peaceful` (so with Peaceful on, any other living entity is a target; with it off, e.g. squid and iron golems are not).
`neutral` is stored, serialised and displayed but has no effect in `is_valid_target`. Port as dead.

`ClientSettings.is_valid_target(entity, reject_invisible)` (used by modules that do not carry their own filter): rejects null, any `AmbientCreature`, the local player, non-living, health <= 0, (`reject_invisible` and invisible per above), friends, teammates, bots; accepts everything else.

**AntiBot interface** (`module/blatant/AntiBot`, `Mod` in category Combat/Blatant, reachable as `ClientSettings.antiBot`): `is_teammate(local?, entity)`, `is_bot(entity)`, `resolve_entity_team_colour(...)` (render), `get_ping(player)`.
Both queries return false when the AntiBot module is off. Values: `AntiBot` (bool, "Prevents modules from attacking bots", default false), `Teams by server` (false), `Teams by color` (false), `Recolor visuals` (false), `Auto-Detect color` (true), `Your team color` (mode, 16 chat colours),
and a detected-colour display value.
- `is_teammate`: false unless `Teams by color` or `Teams by server` is on. Other-player entities only. Colour test: the team colour of the entity (name colour code in its formatted display name before the player name, or scoreboard team colour on 1.21.11+) equals the configured/auto-detected colour of the local player.
  Server test: both players have a scoreboard team (the entity's own team, else the tab-list entry's team); equal prefix text or `Team.isSameTeam`.
- `is_bot`: only meaningful on the 1.7.10 branch: `IS_LEGACY_1_7` gates it, so on 1.21 it is always false. Keep the interface and return false; heuristic (ping, tab-list membership, display name format) is in the Java if a legacy target is ever needed.
- Auto-detect colour runs each pre-tick: reads the local player's colour code and writes it into `Your team color` with persistence suppressed.

**Friends** (`FriendManager`, local, keep). Values (non-module owner, registered global values, ids show the dependency prefix): `Use friends` true, `Use alias` true, `Use alias-Spoof alias` false (child of Use alias),
`Recolor visuals` true, `Recolor visuals-Friends Color` (ColorValue, RGB 66,244,137). `TargetEntry{type: TargetType::{Friend, Enemy}}`; `FriendEntry` adds `targeted` (default true, setter refreshes player display names), `is_persistent` (true), `get_alias`, `get_display_name` (alias when `Use alias` else name).
`Friend{name, alias}`; JSON `{"name_2": base64(name), "alias_2": base64(alias), "target": bool}` (base64 without prefix); an older form with plain `name` and `alias` keys is also readable. Stored in the config root `friends` array (load stops after 100 entries; unreadable entries skipped).
`get_friends_by_name(name)` compares ignoring case; `is_friend(name)` = `Use friends` and any targeted entry; `is_friend(entity)` checks the name and the uuid text. `add_friend` replaces entries of the same name, except that an online (`ExternalFriend`) entry and a local entry coexist.
Crosshair toggle (`toggle_crosshair_target`, bound to a client setting key): looks at the entity under the crosshair (screen closed); another-player entity: toggles friend and shows INFO notifications `"§aAdded§r <name> to friends"` or `"§cRemoved§r <name> from friends"`, 2000 ms.
**Enemies** (`EnemyManager`, keep): `Use Enemies` true, `Use Alias` true, `Spoof alias` false, `Use color` true, `Enemies Color` (244,66,66). `Enemy{name, alias, exclusive}` JSON `{"name","alias","exclusive"}` (plain strings; a missing `exclusive` reads as true), saved in `otherdata` as `{"enemies":[...]}`.
`is_enemy(name)` = `Use Enemies` and an entry exists (ignoring case). Crosshair toggle adds/removes without notification. `find_targeted_enemy` in the recovered code returns null when an enemy exists and the enemy otherwise (inverted), so `is_exclusive_enemy` is always false there. Port the intended behaviour only if a module needs "exclusive".
Alias spoofing (`FriendAliasEventListener`, `FriendAliasDisplayNameListener`) rewrites names in chat, tab list and nametags; optional, defer to a later wave. Name colour for visuals: friend colour, then enemy colour, then team colour (`resolveEntityColor`).

Online parts to drop: `ExternalFriend`, `LocalOnlineFriend`, `OnlineFriend*`, `FriendModel`, `FriendRequest*`, `IncomingFriendRequest`, `OutgoingFriendRequest`, `PartyInvite`, `PartyManager`, `PartyState*`, `GroupUserModel`, `UserModel`, `OnlineStatus`, `friend/activity/`, `friend/ping/`, `friend/ui/`, `FriendNotificationSettings`, `FriendRelationColorState` (GUI colours).

## 9. Notifications

Types (`NotificationType`: display name, ARGB colour): `INFO` ("Info", 0xFFFFFFFF), `WARNING` ("Warning", 0xFFEC812C), `ALERT` ("Alert", 0xFFFA3238). The six `FRIENDS_*` types (and `NotificationGroup::Friends`) are online-only: drop.
Icon resource `noti_<display name lowercase>`; ALERT also draws a large alert icon.
A `Notification{type, title, content(text), duration_ms}`: height `25 + content height`, width `max(118, title_width + 2, content_width) + 18`. `ReusableTextNotification` is one object re-shown with `with_title/with_message/reset()` (`reset` = restart the timer and set the slide target again). Colour codes `§` are Minecraft formatting.
Manager (`NotificationManager.show(title, message, type, duration[, force])`, `show_info`, `show(notification)`, `enqueue(n, force)`):
- Dropped when setting `Notifications` is off and `force` is false. (Friend-type and group filters: drop with the friend types.)
- Queue capacity 20 (`ArrayBlockingQueue`); if full, the oldest is removed. A notification already in the queue is not added twice.
- Start position: `x = 0` (target `-width`), `y = -(height + 16 + sum(heights of queued) + 2 per queued)`; this places new notifications at the top of the stack. Layout: `next_y = -14`; for each queued notification in order `next_y -= height + 2; target_y = next_y`. Origin is the bottom-right corner of the window in GUI-scale units (`x + 3 + width/gui_scale/2`, `y + height/gui_scale/2`).
- Animation per frame: `step = trunc(|target - current| * 0.3)`; `eased = max(step * max(1, elapsed_ms) / 16.667, 0.1)`; `current += clamp(target - current, -eased, eased)` for x and y.
- Lifetime: the timer starts at the first render (`expires_at = now + duration`); progress bar width `width * remaining`; at `remaining <= 0` or on a left click inside the box, `dismiss()` sets `target_x = 5` (slides out to the right); the notification is removed once `current_x >= 1.0`.
- Only rendered when a world and player exist. Style: panel 0,0,0 alpha 173 (200 hovered), border 48,48,48 (60 hovered), radius 3, blur behind, title at +23 / +8, text at +23 / +21. Sound players are friend-only: drop.
Triggers in the core and common modules: module toggle (INFO, 1500 ms, setting-gated), hidden module toggle attempt and "Hidden Disabled" (WARNING, 2500), "Module in development" (WARNING, 10000), friend add/remove (INFO, 2000),
profile switch (`"Profile swap to §6<name>"`, `"<n> modules enabled"`, when `Profile switch` is on), module warnings such as Reach ("Reach is unsafe", WARNING), AutoAnchor, BlockIn ("Block-In Disabled", 2000 ms), Velocity migration notes, and the rescue modules' ALERT notification through `RescueModuleUtil.updateFailNotification`
(ALERT, 3500 ms, re-enqueued only after the previous one expired). In Rust, `Notify { title, message, kind, duration_ms, force }` is an action; rendering belongs to the HUD layer.

## 10. Event bus

Rust does not need Vape's reflection bus; Horizon hooks replace it. Semantics modules rely on:
- Dispatch is per exact event class (no inheritance dispatch). A listener has handlers per event type with `priority` and `skip_canceled` (default false).
- Priority enum order `LOWEREST, LOWEST, LOW, NORMAL, HIGH, HIGHEST`. `post()` iterates priorities ascending, and within one priority, listeners in registration order. So `LOWEREST` runs first and `HIGHEST` runs last, and the last handler to write a field wins:
  RotationManager's `HIGHEST` PreMotion override overrides every module's. This is the reverse of Forge's convention. Default is `NORMAL`.
- Registered listeners carry optional predicates (`registerListener(listener, filters...)`); the listener is skipped for an event when any predicate is false. Modules use `enabled` (and `selected` for sub-modules).
- Cancellation: `Event` (the base of game events) has `canceled`; `fire()` posts and returns `is_canceled()`. `ICancelableEvent.fire()` default and `BasicCancelableEvent` return `!canceled` (true = go on). Be careful which one an event type uses.
  Handlers with `skip_canceled` are not called once an earlier handler cancelled the event; others still run (cancellation does not stop propagation).
- Exceptions in a handler are swallowed and dispatch continues. In Rust, never panic out of a handler (guide rule 6).
- `unregister` removes the listener from every event type it handled. Event objects expose lazily cached `player`, `world`, `screen`, `game_settings` getters.
- Dropped: timing history, dispatch traces, generated/method-handle/reflective invokers, `EventNameFormatRewriteService`, `GeneratedEventHandlerInvokerMarker`, `forge/` adapters, `PacketSendDispatchGuardCallback`.
Lifecycle events used by the core: `ModStateChange(module, enabled)`, `ProfileChange(prev, next)`, `ProfileListMutation(profile, add|remove)` (GUI).

## Open points

1. On-disk layout of Vape's own config is in native code and not recoverable from Java; the layout in section 4 is ours. Needs a real `~/.vapeclient` sample to confirm that `profiles/<name>.json` import matches.
2. Cancelling a bound key's press (`Mod.u` returns true to eat the key) may not be possible from a Horizon input hook that gets a read-only host. Decide whether bound keys also reach the game.
3. Silent rotation (outgoing packet rotation different from the camera) needs a Horizon hook or native route for the move packet; unchecked here.
4. Priority claims in `RotationControlClaim` for KillAura and AimAssist: neither takes the claim in the recovered Java; they can fight with claim holders. Decide whether to make them check `is_blocked_for` in Rust.
5. `RandomClickDelayValue.calculate_next_delay_millis` looks like it has min and max swapped by the recovery (always uses the maximum CPS for normal ranges). Confirm with a recording before changing it.
6. Ids of values that are dependents of more than one condition (`ValueCondition.apply_to` with several entries) come from `HashMap` order. Check those values against sample profiles when porting the module that uses them (6 call sites use conditions in the modules).

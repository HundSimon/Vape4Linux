# MurdererFinder

Java: `module/world/MurderFinder.java`
Category: world
Wave: 2

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Callout` | none | boolean | `false` | "Calls out who the suspected murderer is in chat." | always |
| `Delay` | none | number | 3100 | 0..5000 ms, format `#`, unit `ms` | `Callout` on |
| `murder-messages` (display "Messages") | none | list (optional-limit), neutral colour | `%s is the murderer!`, `i saw that %s!` (both enabled) | free text, `%s` = player name | `Callout` on |
| `murderer-items` (display "Murderer Items") | none | limit list (item groups), block-list colour | groups `swords`, `shovels`, `axes`, `pickaxes`, and legacy item ids 288, 396, 421, 398, 369, 75, 50, 352 | item groups or ids | always |

Module name `MurdererFinder`, colour `-11859` = `0xFFFFD1AD`, description "Shows a list of suspected Murderers."

Legacy item ids in `murderer-items` (Hypixel Murder Mystery weapons): 288 feather, 396 golden carrot, 421 name tag, 398 carrot on a stick, 369 blaze rod, 75 redstone torch, 50 torch, 352 bone. Map them to modern names in the port; the JSON stores the numeric id (`ItemLimitData(int)`) so keep reading ids. The `swords`, `shovels`, `axes`, `pickaxes` entries are tool groups (any item of that kind).

## Behaviour

State: `murderer_ids: list<entity id>`, `tracked_world`, `pending_messages` (queue), `callout_timer`.

Each player tick (`EventPrePlayerTick`):
```
if world changed (tracked_world != current): clear murderer_ids and pending_messages; tracked_world = world
if pending_messages not empty && callout_timer.elapsed(Delay ms):
    send chat message pending_messages.pop_front(); callout_timer.reset()
for each player entity in the world that is not the local player and not already in murderer_ids:
    held = entity.main-hand item
    if held exists && murderer-items matches held:
        murderer_ids.push(entity.id)
        if Callout:
            msgs = enabled entries of Messages
            i = round(len(msgs) * random())     // 0..len inclusive; clamp i >= len to len-1
            pending_messages.push(msgs[i].replace("%s", entity.name))
```
So a player is flagged the first time they are seen holding a listed weapon and stays flagged until the world changes.

`EventRender2D`: if `murderer_ids` is not empty: draw `§nMurderer List` (underlined) at `(gui_width/2 - 20, 15)` in white with shadow; then one line per flagged player currently in the world (not the local player), name at `(gui_width/2 - 20, 25 + 10 * i)`, white with shadow (vanilla font).

`isMurderer(entity)` (used by other modules such as ESP/NameTags for recolouring): true if the module is enabled, the entity is a player and its id is in `murderer_ids`.

## Effects on the game

Sends chat messages through the player (`sendChatMessage`) when `Callout` is on, one per `Delay` ms, from the player tick. Not a packet hook; uses the normal chat send path.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPrePlayerTick` | `client_tick_pre` while a local player exists | unconfirmed |
| `EventRender2D` | `register_gui_layers` + `gui_layer_draw` | unconfirmed |
| chat send | `ClientHost` send chat command/message | unconfirmed |
| `client_level_unload` | reset state | unconfirmed |
| entity list, held item | `ClientHost` entity queries | unconfirmed |

## Native route

None.

## Original names

`MappedClasses.Yl` = player class, `z5` = local player class; `entity.S()` = entity id; `LimitValue.matches(stack)`; `OptionalLimitValue.getEnabledValues()`.

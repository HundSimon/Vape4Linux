# Toggle Sprint

Java: `module/render/hud/HudModuleVisibilityEntry.java`
Category: render (Game group)
Wave: 2 (placeholder)

## Values

None. Module name `Toggle Sprint`; key `toggle_sprint`; no frame.

## Behaviour

The class is an empty shell: no events, no values, no ticks. No other class references it (checked). Port as a toggle-only module with no effect, or implement a standard toggle sprint (hold sprint on via the sprint flag of `movement_input` while the module is on and forward is pressed) if wanted; that is new behaviour, not recovered.

## Effects on the game

None as recovered.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| (none) | `movement_input` sprint flag if implemented | unconfirmed |

## Native route

None.

## Original names

`HudModuleVisibilityEntry` = Toggle Sprint.

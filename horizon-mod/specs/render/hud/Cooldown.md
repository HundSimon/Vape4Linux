# Cooldown

Java: `module/render/hud/HudModuleCategoryEntry.java`, frame `HudModuleCategoryConfigFrame.java`
Category: render (HUD group)
Wave: 3 (placeholder)

## Values

Only shared `Render background`. Module name `Cooldown`, frame id `CooldownFrame`, size `55 x 55`.

## Behaviour

The frame's `renderHudContent` is empty in the recovered source: nothing is drawn except the optional background. Port as a module that registers a 55x55 HUD layer with the standard background only, or skip it. Open question: the original probably drew an item cooldown ring that was stripped from the build.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| frame draw | `gui_layer_draw` | unconfirmed |

## Native route

None.

## Original names

`HudModuleCategoryEntry` (module), `HudModuleCategoryConfigFrame` (frame) = Cooldown.

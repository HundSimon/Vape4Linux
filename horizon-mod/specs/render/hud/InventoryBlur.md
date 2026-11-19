# Inventory Blur

Java: `module/render/hud/InventoryBlurHudModule.java`
Category: render (Game group)
Wave: 3

## Values

None. Module name `Inventory Blur`; description "Blurs the background while in an inventory".

## Behaviour

On `EventGuiOpen(screen)`: if `screen` is null or one of three screen classes (mapped `qo`, `Fl`, `zL`: unresolved; presumably chat, pause menu and a third non-inventory screen), disable the blur shader (`ShaderGroupRenderStateManager.disable()`), otherwise enable it. The blur is the post-effect behind the screen.

## Effects on the game

Enables vanilla's menu blur post effect (26.x has `blur` in options); no input.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventGuiOpen` | `screen_opening`, `screen_closing` | unconfirmed |
| blur on/off | render pipeline pass, or the vanilla menu blur option | unconfirmed |

## Native route

Probably none if the vanilla blur can be toggled; otherwise register a render pipeline. Open question: which screens `qo`, `Fl`, `zL` are (grep `MappedClasses`).

## Original names

`MappedClasses.qo/Fl/zL` = excluded screens; `ShaderGroupRenderStateManager` = shader post-process toggle.

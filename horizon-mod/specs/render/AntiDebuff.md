# AntiDebuff

Java: `module/render/AntiDebuff.java`
Category: render
Wave: 2

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Remove Nausea` | none | boolean | `true` | | always |
| `Remove Blindness` | none | boolean | `true` | | always |
| `Remove Slowness` | none | boolean | `true` | | always |
| `Remove Effects` | none | boolean | `false` | "Removes non-visual effects. Can be detected by anti-cheat" | always |

Order in the GUI: nausea, blindness, slowness, effects. Module name `AntiDebuff`, colour `-256` = `0xFFFFFF00`, `setDefaultVisibility(false)` (hidden from the array list by default; JSON `visible` is only written when it differs from that default). Description "Removes negative visual potion effects".

## Behaviour

Per player tick (`EventPrePlayerTick`):
```
if Remove Nausea:                                   remove effect "nausea" from the local player (client side)
if Remove Blindness && Remove Effects:              remove "blindness"
if Remove Slowness  && Remove Effects:
    (1.16.5+) if player has slowness: call slowness.removeAttributeModifiers(player, player.attributes, amplifier)
    remove "slowness"
```
Removal is `player.removeEffect(id)` client side only (`player.q(effectId)`).

Render-only blindness suppression: `EventPreRenderTick` sets `duringRenderTick = true`, `EventPostRenderTick` sets false. On `EventPotionEffectCheck` (an `isPotionActive`-style query): if `duringRenderTick`, the entity is the local player, `Remove Blindness` is on and the queried effect is blindness: answer "not active" and cancel. This hides blindness from the renderer even when `Remove Effects` is off.

So: Nausea is removed outright (the effect vanishes from the player, also from the HUD); blindness is hidden for rendering only unless `Remove Effects` is on; slowness is only touched when `Remove Effects` is on.

## Effects on the game

Mutates the local player's effect map every tick (client only, no packets). The server still applies the real effects, which is why `Remove Effects` can desync movement prediction and flag anti-cheat.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPrePlayerTick` | `client_tick_pre` while a local player exists | unconfirmed |
| remove effect | `ClientHost` effect removal, probably missing | unconfirmed |
| `EventPotionEffectCheck` (render-time blindness) | `render_fog` / `compute_fog_color` or a native mixin on `hasEffect` | unconfirmed |
| `EventPreRenderTick`/`Post` | render-start/end hooks | unconfirmed |

## Native route

Likely for blindness (the render code asks `LivingEntity.hasEffect(BLINDNESS)`/`getEffect`); target the camera/fog code's effect check and answer false while rendering. Nausea removal may work through a host effect-removal call.

## Original names

`PotionRegistry.X` = nausea, `.K` = blindness, `.o` = slowness; `player.q(id)` = removePotionEffect; `EventPotionEffectCheck.setActive`.

# Fullbright

Java: `module/render/Fullbright.java` (no sibling package)
Category: render
Wave: 1

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Mode` | none | mode | `Night Vision` | `Night Vision`, `Gamma` | always |
| `Mode-Fade` | none | bool | false | "Brightness changes will fade in or out" | Mode = Gamma |

## Behaviour

State: `originalGamma = -1`, `currentGamma`, `fadingIn`, `fadingOut`, `fadeTimer`.

**Enable** (`onEnable`):
```
originalGamma = options.gamma                // the player's gamma slider value (0.0..1.0 normally)
if !Fade:                 options.gamma = 10.0     // regardless of mode
elif !fadingOut:          currentGamma = originalGamma; fadingIn = true
```
Without `Fade`, gamma is raised to 10.0 in both modes (also Night Vision) and stays until disable. With `Fade` in Night Vision mode the
gamma is not touched at all, because the fade loop below runs only in Gamma mode (`Fade` is hidden in that mode).

**Tick** (`EventPrePlayerTick`, every client tick, local player present): in `Night Vision` mode add a client-side night vision effect to the local player:
`MobEffectInstance(NIGHT_VISION, duration 5220, amplifier 0)` and set `fadingIn = false`. 5220 ticks avoids the flicker the
effect has below 200 ticks. In `Gamma` mode nothing is added.

**Render tick** (`EventPreRenderTick`, every frame), `Gamma` mode only -> `updateGammaFade`:
```
if fadeTimer.elapsed < 10 ms: return ; fadeTimer.reset() ; step = 0.4
if fadingIn and currentGamma < 10.0:
    currentGamma += step
    if currentGamma >= 10.0: options.gamma = 10.0; fadingIn = false
    else: options.gamma = currentGamma
if fadingOut and currentGamma >= originalGamma:
    currentGamma -= step
    if currentGamma <= originalGamma: options.gamma = originalGamma; fadingOut = false; module.setEnabled(false)  // really disables
    else: options.gamma = currentGamma
```
So a full fade from gamma 0.5 to 10.0 takes about 24 steps at 10 ms minimum spacing, i.e. one step per frame at typical frame rates (about 0.4 s at 60 fps).

**Toggle off** (`setEnabled(false)`): if mode is `Gamma` and `Fade` is on and the module is currently enabled, only set
`fadingOut = true; fadingIn = false` and keep the module enabled; the fade-out loop above performs the real disable when done.
Otherwise disable immediately. (Enabling always proceeds normally.)

**Mode changed** while enabled:
- to `Gamma`: remove the night vision effect by legacy id 16 (`removeEffect(16)`; on 26.x remove `NIGHT_VISION`; original passes the literal id 16 which is the 1.8-1.12 id, ineffective in 26.x so also call the registry-based removal);
- to `Night Vision`: if `originalGamma != -1`, restore `options.gamma = originalGamma` (the next enable/toggle sets 10 again only on re-enable).

**Disable** (`onDisable`):
- `Night Vision`: if a player exists: remove `NIGHT_VISION` effect, `fadingOut = false`; `options.gamma = originalGamma`.
- `Gamma`: if a player exists: remove `NIGHT_VISION` effect; if `!Fade`: `options.gamma = originalGamma` (with Fade the fade-out loop already restored it).

Dropped version branches: none in this class (the effect id lookup `PotionRegistry.T.getResolvedId()` resolves to night vision on all versions).
The Gamma path relies on the lightmap honouring a gamma above 1.0; on 26.x the lightmap uses `options.gamma`'s raw value; verify that it
still brightens (if the option instance clamps, bypass it by writing the field directly or use the Night Vision mode).

## Effects on the game

Writes the client option `gamma` (restored on disable) and a local night vision effect (visual only; it is never sent). No packets.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPrePlayerTick` | `client_tick_pre` while a local player exists | unconfirmed |
| `EventPreRenderTick` | `render_level_stage` (first stage) or a per-frame hook | unconfirmed |
| `options.gamma` read/write | host option accessor (`ClientHost` options write) | unconfirmed |
| add / remove client mob effect | host call to add an effect to the local player | unconfirmed |
| lightmap gamma | alternative: `compute_fog_color` is unrelated; a lightmap hook would be better | unconfirmed |

## Native route

None expected for Night Vision; Gamma needs the option write to be accepted. If Horizon cannot write options or add effects, mixin the lightmap
brightness (`LightTexture`) to force full brightness.

## Original names

`Minecraft.gameSettings().b()/y(float)` = get/set gamma. `PotionEffect.o(id, duration, amplifier)` = new effect instance, `player.s(effect)` = add effect
(client side), `player.q(id)` = remove effect by id, `PotionRegistry.T` = night vision. `Fullbright.mode.addActiveMode(fade, gamma)` makes `Fade` a child of `Mode`.

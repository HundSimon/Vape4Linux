# ClickerMod (shared click engine of LeftClicker and RightClicker)

Java: `module/combat/ClickerMod.java`, `module/combat/autoclicker/AutoClickerEntityPositionState.java`; engine in `click/ClickEngine.java`, `click/AutoClickerTimingState.java`, `click/ClickerWorker.java`
Category: combat
Wave: 2

ClickerMod is the base class of `LeftClicker` (module name `AutoClicker`) and `RightClicker` (module name `RightClicker`). It has no values of its own. The two subclasses build a `ClickEngine` from their values; this file specifies the engine once. See `LeftClicker.md` and `RightClicker.md` for the values and the per-button rules.

`autoclicker/AutoClickerEntityPositionState` is a data holder of 17 fields (entity id plus actual and "misplaced" x/z positions). Nothing in the recovered code reads or writes it. Drop it.

## Values

None on ClickerMod. The engine reads these values from its subclass: CPS (range), Randomization (mode), Jitter, Hold to click, item-limit toggle plus item list, and (right clicker only) Start Delay.

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| (none) | | | | | |

## Behaviour

### Driver loop

Java runs one daemon thread per clicker (`ClickerWorker`): `loop { sleep 5 ms; if module disabled, block; if button==LEFT and isClickCycleBlocked() skip; runClickCycle() }`. `runClickCycle` itself sleeps for the hold and release phases, so one cycle is one click and lasts about one click delay.

Rust port: no thread. Keep a `next_click_due_ms` per clicker and evaluate it in `client_tick_pre` (50 ms granularity, so the real maximum is 20 CPS, which equals the maximum CPS value). Suggested bookkeeping: when a click fires, `next_due += delay`, and clamp `next_due` to no earlier than `now - 50 ms` so a late tick does not cause a burst. The hold/release split below is only visible in sub-tick timing; in Rust one `click_mapping` call per click is enough, and the hold/release maths can be dropped except for the minimum delay clamp.

### Click cycle (`runClickCycle`), in order

1. Return if any screen is open (`currentScreen != null`).
2. Return if the window is not focused (`InputEventDispatcher.getFocusState().isFocused()`).
3. Activation: `isActivationHeld()`:
   - Hold to click on: the configured key mapping is physically down. Left clicker: `key.attack` (physical mouse/key state via `ClientSettings.isKeyBindingDown`). Right clicker: `key.use`.
   - Hold to click off: `Minecraft.a()` (original name; reads a boolean from the Minecraft instance, treat as "game window focused"). So with Hold to click off the module clicks continuously whenever it is enabled.
   - If not held: `activationWasHeld = false`; return.
4. On the first tick of a hold (`activationWasHeld` false): set it true and remember `activationStartTime = now`.
5. Return while `now - activationStartTime < 50 ms + getStartDelayMillis()`. The right clicker returns `Start Delay`; the left clicker returns 0.
6. `engine.canClick(player)`: player exists and the item restriction holds (see "Item restriction"). Else return.
7. `shouldBlockClick(player)`: subclass hook, default false. The right clicker blocks here when the `rightClickUse` claim is held by another module (see RightClicker.md).
8. Compute the click delay (see "Delay generation"); `D = nextDelay - 5`.
9. Clamp: if `D - 50 <= 0` then `D = 45`. (The recovered code also has a branch for `CPS min > 20` that skips this clamp. CPS max is 20, so that branch cannot run. Dropped.)
10. Re-check activation held (else `activationWasHeld=false`, return).
11. Left clicker only: `shouldDeferAttack(player)`; if true return without clicking (see "Attack deferral").
12. `Minecraft.a()` must be true, else return.
13. Press the click button (`pressClickButton`, below). If `shouldSimulateBlockHit` then also press use-item.
14. Hold for `holdMs`, release use-item if it was pressed, release the click button unless `shouldSuppressClickRelease()` (left clicker while breaking a block), then sleep `releaseMs`.

Hold/release split:

```
delayScale   = (100 - min(D, 99) + 45) / 100
holdBias     = 40 * delayScale
r            = javaRandom.nextInt() % 10        // full-range int, so r is in -9..9, not 0..9
releaseFrac  = (30 + r + holdBias) / 100
holdMs       = trunc(D * (1 - releaseFrac))
releaseMs    = trunc(D * releaseFrac)
```

Example: D=100 gives holdBias 18.4 and releaseFrac about 0.48 +- 0.09. D=45 gives holdBias 40 and releaseFrac about 0.70.

A dead state flag is tied to this function: `ClickEngine.clickStateMarker` and `GuiComponent.legacyComponentState`. The marker is set at the end of a cycle only if the legacy state is still null, and `LeftClicker.shouldSimulateBlockHit` always sets the legacy state first. The marker therefore stays null forever. Treat both as removed.

### Pressing and releasing

- `pressClickButton`: LEFT calls `pressAttack`, RIGHT calls `pressUseItem`; then `generateJitter()`.
- `pressAttack`: with an owner module it fires a `SyntheticAttackRequestEvent`. If any listener cancels that event, no press happens. Otherwise `key.attack` is set down (`KeyBindingHelper.updateKeyBinding(attack, true, true)`).
- `pressUseItem`: `key.use` set down (with owner module: `updateKeyBinding(use, true, true)`).
- `releaseAttack` / `releaseUseItem`: matching key set up. Both clickers pass an owner, so the owner paths are the live ones.

### Attack deferral (`shouldDeferAttack`, left clicker only)

Let `ray` = `RotationManager.getExtendedReachRayTrace()` (crosshair ray with the Reach and HitBoxes modules applied; with both off this is the vanilla crosshair target).

```
if ray hits an entity:
    if triggerMode && (1.12.2 only) cooldown < 1: defer          // 1.12.2 branch, dropped
    if isHitSelectActive() && ray.entity != null
       && player.onGround && ray.entity.hurtResistantTime > 12: defer
    else don't defer
else (miss or block):
    if triggerMode:
        if no screen is open: defer                              // never click without an entity under the crosshair
        (1.12.2 cooldown branch, dropped)
    don't defer
```

`hurtResistantTime` is the entity's invulnerability counter (`Entity.getHurtResistantTime`, original `V$src$I$fk0dv5`, 20 right after a hit). The `> 12` threshold and the `player.onGround` condition mean "the target was hit moments ago and I am not airborne".

### Item restriction (`canClick`)

`isItemRestrictionSatisfied`: true if a screen is open (the cycle never gets here then), true if the item-limit toggle is off, else `whitelist.matchesHeldItem()` (main hand; the right clicker's list also includes the off hand, `setIncludeOffhand(true)`). Item list entries are item classes such as `swords`, `blocks`, `pickaxes`; the list type belongs to the core value spec.

### Delay generation (`calculateNextClickDelay`)

`minCps`, `maxCps` are the integer parts of the CPS range. `sel = maxCps - minCps <= 0 ? minCps : rng.nextInt(maxCps - minCps) + minCps + 1` (the draw is 1 above the minimum, so it never equals `minCps` when the range is non-empty, and can reach `maxCps`). Mode index comes from Randomization (Normal=0, Extra=1, Extra+=2).

**Normal (0):** `delay = 1000 / sel` (integer division). No randomness beyond `sel`.

**Extra (1), `calculateLegacyRandomizedDelay(sel)`**, with `sel = max(sel, 1)`. State: `burstActive`, `burstLength`, `burstClickCount`, `fastPhaseActive=true` initially, `fastPhaseClickCount`, `configuredFastPhaseLength` (0 initially), `slowPhaseLength`, `slowPhaseClickCount`, `lastDelay`.

```
if !burstActive:
    lastDelay = 1000 / sel
    if rng.nextInt(4) == 1:            burstActive = true; burstLength = 1 + rng.nextInt(5)
    else if rng.nextInt(10) != 1 && rng.nextInt(10) == 1:
                                       burstActive = true; burstLength = 5 + rng.nextInt(10)
if burstActive && ++burstClickCount >= burstLength: burstClickCount = 0; burstActive = false
if rng.nextInt(48) % (fastPhaseActive ? 6 : 10) == 0 && !burstActive:
    lastDelay += rng.nextInt(45) + 40
if fastPhaseActive:
    if ++fastPhaseClickCount >= configuredFastPhaseLength:
        slowPhaseLength = 75 + rng.nextInt(125); fastPhaseActive = false; fastPhaseClickCount = 0
    return lastDelay + (rng.nextInt(5) == 3 ? 50 : 25)
if ++slowPhaseClickCount >= slowPhaseLength:
    fastPhaseActive = true; configuredFastPhaseLength = 7 + rng.nextInt(8); slowPhaseClickCount = 0
return lastDelay
```

Because `configuredFastPhaseLength` starts at 0, the first fast phase lasts one click. `lastDelay` is only refreshed when `!burstActive`; during a burst it keeps the previous value (so a burst repeats the same base delay).

**Extra+ (2), `AutoClickerTimingState`** (a drifting-CPS model, with fatigue and bursts). Constructed with a seed taken from the account tier; the seed only feeds the RNG, so use any random seed. `random` is a `SplittableRandom`; `nextInt(n)` means uniform in `[0, n)`.

```
configureCpsRange(minCps, maxCps):
    rawMin = max(0, minCps); rawMax = max(rawMin, maxCps)
    minC = max(0.5, rawMin * 1.5); maxC = max(0.5, rawMax * 1.5)      // note the x1.5 scale
    this.min = minC; this.max = max(minC + 0.1, maxC)
    if !initialized: targetCps = (min+max)/2; currentCps = clamp(targetCps + normal()*0.25, min, max)

normal()      = (sum of 6 uniform[0,1)) - 3) * 1.22474487139       // about N(0,1)
noise()       = roll = U[0,1); if roll < 0.12 return (U-0.5)*3.0
                if roll < 0.17 return normal() * (1.4 + U*0.6)
                return normal()
randomDuration(now, lo, hi) = lo + (abs((int)((now ^ salt) & 0xFFFF)) + nextInt(hi-lo+1)) % (hi-lo+1)
```

`getNextDelayMillis()`:

```
now = currentTimeMillis
first call: initialized=true; nextDrift = now + randomDuration(1200,3200); nextTarget = now + randomDuration(30000,90000)
            targetOffset = (U*2-1)*0.75; targetCps = clamp(mid + targetOffset, min, max); lastClick = now
idle = now - lastClick
if idle >= 1200:
    fatigue = max(0, fatigue - 0.004 * (min(5000, idle) / 10.0))
    burstClicksRemaining = U < 0.7 ? 2 + nextInt(4) : 0
    repeatDelayChance = 0.03 + U*0.06; pauseChanceOffset = U*0.04
if ++clicksSinceVariation > 80 + nextInt(120): repeatDelayChance = 0.03 + U*0.06; pauseChanceOffset = U*0.04; clicksSinceVariation = 0
if now >= nextDrift:
    currentCps += 0.25*(targetCps - currentCps) + 0.45*normal()
    if U < 0.03: currentCps += (U - 0.5) * 1.2
    currentCps = clamp(currentCps, min, max); nextDrift = now + randomDuration(1200,3200)
if now >= nextTarget:
    targetOffset = (U*2-1)*0.75; targetCps = clamp(mid + targetOffset, min, max); nextTarget = now + randomDuration(30000,90000)
burst = burstClicksRemaining > 0
eff = currentCps
if burst: eff *= 1 + 0.05*(0.4 + 0.8*U); burstClicksRemaining--
eff *= 1 - min(0.4, fatigue); eff = clamp(eff, min, max)
base = 1000 / eff
mult = exp(0.24 * noise())
microJitterMax = 35 + (nextInt(11) - 5)
delay = base * mult + nextInt(max(1, microJitterMax) + 1)
if burst: delay += nextInt(15)
if previousDelay > 0 && U < repeatDelayChance: delay = previousDelay + nextInt(7) - 3
if U < 0.07: delay *= 0.7 + U*0.2
pauseChance = min(0.04 + 0.12*fatigue + pauseChanceOffset, 0.18)
if U < pauseChance: delay += 50 + nextInt(101)
fatigue = min(0.4, fatigue + 0.015)
lastClick = now
previousDelay = (long)max(1, min(delay, INT_MAX)); return previousDelay
```

Effective CPS in Extra+ is lower than the configured range suggests: the `+nextInt(36)` ms micro jitter is added to every delay and the pause branch adds 50 to 150 ms. Do not "fix" it. The cycle's 50 ms floor still applies (`D=45`).

### Jitter (Jitter value on)

`generateJitter()` runs on each press. `h, v = uniform(-7, 7)` each (floats); `jitterStepCount = remainingSteps = (|h| + |v|) * 0.45`.

`updateJitter` (each client tick, pre): if `remainingSteps > 0`: `pendingYaw += h / jitterStepCount; pendingPitch += v / jitterStepCount; remainingSteps -= 1`, else both pending values are reduced to `floor(frac(x))` which is 0. Guard against `jitterStepCount == 0`.

`applyJitterRotation` (each render frame, pre): needs world and player and no screen, and pending != 0. `yawUnits = (int) pendingYaw` (truncate toward zero), `pitchUnits = (int) pendingPitch`. `scale = (sens*0.6+0.2)^3 * 8` where `sens` is the mouse sensitivity option. View yaw += `yawUnits * scale * 0.15` degrees; pitch += `pitchUnits * scale * 0.15` degrees (pitch increases downward, so positive pitchUnits looks down), clamp pitch to [-90, 90]. Afterwards both pending values are set to 0 (`floor(frac)`), so the fractional part is lost. One unit equals one pixel of vanilla mouse movement. Both jitter updates run for the clicker even when the module's cycle is idle.

## Effects on the game

- Left click: press `key.attack` (a synthetic attack request that other modules can veto), release after the hold phase. Vanilla does the swing, the cooldown check and the attack packet.
- Right click: press `key.use`, release after the hold phase.
- Left clicker may also press `key.use` for a block-hit during the hold phase (`shouldSimulateBlockHit`, see LeftClicker.md).
- Jitter: small view rotations as above.
- Claims: `SharedModuleControlClaims.mouseButtons` (`isLocked`, read by the left clicker only; see LeftClicker.md), `SharedModuleControlClaims.rightClickUse` (`isClaimed`, read by the right clicker). The clickers do not take a claim themselves. The synthetic attack request (`SyntheticAttackRequestEvent`) is the veto point other modules (for example KillAura) use.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `ClickerWorker` loop (5 ms thread) | `client_tick_pre` with the due-time scheduler above | unconfirmed |
| `EventPreTick` (`updateJitter`) | `client_tick_pre` | unconfirmed |
| `EventPreRenderTick` (`applyJitterRotation`) | no per-frame hook in the guide table; fallback `client_tick_pre` (rotation applied once per tick) or a render hook if one exists | unconfirmed |
| `pressAttack` / `releaseAttack` | `ClientHost::click_mapping("key.attack")` (press and release in one call) | unconfirmed |
| `pressUseItem` / `releaseUseItem` | `ClientHost::click_mapping("key.use")` | unconfirmed |
| `SyntheticAttackRequestEvent` veto | internal event of the Rust port in `core/control.rs`; run before `click_mapping("key.attack")` | unconfirmed |
| view rotation (jitter) | `ClientHost::set_local_rotation` | unconfirmed |
| held-down state of the attack/use key | `key_mapping_pre` / `input_key` or a host read of the physical mapping state | unconfirmed |
| crosshair ray (`getExtendedReachRayTrace`) | `ClientHost::crosshair_target`, or `raycast` when Reach/HitBoxes are active | unconfirmed |
| focus and screen state | `screen_opening`/`screen_closing` flags plus a host read of the current screen | unconfirmed |

## Native route

None.

## Original names

- `ClickerMod.shouldDeferAttack`: no single original name; the hit-select and trigger-mode tests live here.
- `ClickEngine.pressAttack/pressUseItem/releaseAttack/releaseUseItem`: original, readable.
- `Minecraft.a()`: boolean read from the Minecraft instance; behaves as "window focused / in game". Unconfirmed.
- `Entity.b$src$Z$fqlxe4()`: `onGround` (confirmed by the crit logic in `ClientSettings.applyAttackEffects`).
- `Entity.V$src$I$fk0dv5()`: `hurtResistantTime` (wrapper alias `getHurtResistantTime`).
- `AutoClickerTimingState`: the Extra+ delay model; its constructor `seed` is the account tier (a licensing leftover).
- `MODULE_ID` (7524649824893733649): numeric module id of the clickers in the original registry, cast to int; not needed for profiles.

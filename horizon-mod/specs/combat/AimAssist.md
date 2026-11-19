# AimAssist

Java: `module/combat/AimAssist.java`, `module/combat/aimassist/` (`AimAssistRotationSubModule` = mode "Simple", `AimAssistTargetingSubModule` = mode "Adaptive", and two worker threads)
Category: combat
Wave: 2

"Smoothly aims to closest valid target." Two aiming engines selected by `Mode`; target selection and the gating conditions are shared and live in `AimAssist`.

Naming: the recovered names of the Simple engine are misleading in places (for example `pitchBoost` is used by the horizontal axis, `yawBoost` by the vertical axis, `targetAbove` means "pitch has to increase, look down"). This spec uses the meaning, with the original name in brackets.

## Values

Ids are the name strings. Display order is the order below. `Target Settings AimAssist` is an `EntityTargetFilterValue` (see Triggerbot.md for the format; default `1000000`; child ids `Players<parent id>` and so on).

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Mode` | none | mode (sub-module selector) | `Simple` | `Simple` ("Lightweight smooth aiming"), `Adaptive` ("Advanced tracking with adaptive behavior") | always |
| `Target Settings AimAssist` | none | entity filter | `1000000` | | always |
| `Require mouse down` | none | bool | true | "Only aim while mouse is down" | always |
| `Strafe increase` | none | bool | false | "Increase speed while strafing away from target" | always |
| `Check block break` | none | bool | false | "Prevents from aiming while breaking blocks" | always |
| `Break blocks whitelist` | none | bool | false | | `Check block break` on |
| `aimassist-blockbreak-items` | none | item list | `pickaxes`, `shovels` | allow-list | `Break blocks whitelist` on |
| `Aim vertically` | none | bool | false | "Aims up and down as well" | always |
| `Vertical speed` | none | number | 5 | 1 to 10, format `#.#` | `Aim vertically` on |
| `Horizontal speed` | none | number | 5 | 1 to 10, format `#.#`, 0 fraction digits in the display; HUD suffix shows this value | always |
| `Max angle` | none | number | 180 | 1 to 360, step 1, format `#`. "Maximum allowed angle to still aim at target" | always |
| `Distance` | none | number | 5 | 1 to 8, step 0.1. "Maximum distance allowed to still aim at target" | always |
| `Limit to items` | none | bool | false | "AimAssist functions only while holding selected items" | always |
| `aimassist-alloweditems` | none | item list | `swords` | allow-list | `Limit to items` on |
| `Target area` | none | mode | `Center` | `Center` ("Center of entity"), `Closest` ("Closest position on entity hitbox") | always |
| `Target mode` | none | mode | `Yaw` | `Yaw`, `Distance`, `Armor`, `Threat`, `Health`. "How AimAssist should prioritize targets. Armor/Threat will default to Distance for non player targets" | always |

Module id in profiles: `AimAssist`. The two sub-modules have no values of their own.

## Behaviour

### Shared pieces (`AimAssist`)

`canAim()` (checked on each worker tick):

```
if player or playerController is null: false
if SharedModuleControlClaims.movementInput.isLocked(): false
checkBlock = CheckBlockBreak
if checkBlock && BreakBlocksWhitelist: checkBlock = held item matches aimassist-blockbreak-items
if checkBlock:
    if the vanilla crosshair target (RayTraceUtil.o(): reach 3.0 on 1.20.6+) is a block: blockBreakCooldown = 250; false
    if blockBreakCooldown > 0: blockBreakCooldown -= 1
    if blockBreakCooldown > 0: false          // the counter drops by one per worker tick, about 250 ms
hasRequiredItem()                              // !LimitToItems || aimassist-alloweditems.isValid(heldItem, false)
```

`isValidTarget(t)`:

```
not null, not the local player, t.health > 0 and not dead
player.distanceTo(t) < (int) Distance                  // truncated: Distance 5.9 acts as 5
RotationUtil.a(player, t) <= (int) MaxAngle / 2        // |yaw difference| between the player's body yaw and the bearing to t, integer degrees 0..180
not a friend; t is not the entity the player is riding
if LimitToItems: held item must be in aimassist-alloweditems
TargetSettings.isValidTarget(t)                        // the filter value
```

`findBestTarget()`: take all loaded entities, keep living entities that pass `isValidTarget`, sort ascending (first element wins):

| Target mode | Comparator |
| --- | --- |
| `Yaw` | `RotationUtil.a(player, e)` (integer yaw difference), smallest first |
| `Distance` | `player.distanceTo(e)`, nearest first |
| `Threat` | both players: `ItemStackScoreUtil.I(armor stacks)` score, scaled by `1.375 * (amplifier+1)` when Resistance (potion `t`) is active; lowest first; otherwise Distance. (`EntityArmorValueComparator`, which is why the original calls this "armor value"; only the armor-pieces score `ItemStackScoreUtil.I` is used) |
| `Armor` | both players: sum of `ItemStackScoreUtil.L(stack)` over the whole inventory (`EntityEquipmentValueComparator`); lowest first; otherwise Distance |
| `Health` | `health`, lowest first |

The scoring functions in `ItemStackScoreUtil` are shared helpers (core spec). Note the mode names are swapped relative to the Java class names: `Threat` uses the armor comparator and `Armor` uses the equipment comparator.

Both engines refresh the target the same way:

```
tick():
    if world or player null: return
    if !canAim(): reset; (Adaptive also target = null); return
    if RequireMouseDown && !attackButtonPhysicallyDown: target = null; reset; return
    if target != null && (target dead || health <= 0 || player.distanceTo(target) > Distance (the double, not truncated)): reset; target = null
    if (RequireMouseDown && attackDown && target == null) || !RequireMouseDown:
        candidate = findBestTarget()
        if !RequireMouseDown:
            retargetCounter += 1
            Simple:   if retargetCounter > 700 || target == null || !isValidTarget(target): target = candidate; retargetCounter = 0
            Adaptive: if retargetCounter > 700 || target == null: if target == null || target != candidate: reset(); target = candidate; retargetCounter = 0
        else:
            Simple:   target = candidate
            Adaptive: if target == null || target != candidate: reset(); target = candidate
    if target != null && no screen open && client input enabled: aim step
    else Simple: reset ; Adaptive: target = null; reset
```

With `Require mouse down` on, the target is picked when the button goes down and is kept until it dies, goes beyond `Distance` or the button is released. With it off, the target is re-picked every 700 worker ticks (~0.7 s at 1 ms per tick); Simple also re-picks when the current target stops being valid.

### Worker cadence

Each engine runs on its own daemon thread: `loop { sleep(1 ms); if the module is enabled and this sub-module is selected: tick() }` (the thread condition in the Java reads `while (!Vape.INSTANCE.isEnabled())`, an inverted-looking predicate; intent is "while the client is alive"). A tick therefore is about 1 ms to 2 ms of wall time. All Simple-mode counters (11, 250, 700 ticks) are in these units. Rendering is separate: a per-frame handler (`EventPreRenderTick`) turns the accumulated aim into actual view rotation.

Rust port guidance: run a fixed-step accumulator at 1 ms per step inside the nearest available per-frame or per-tick hook, with a cap on catch-up steps (for example 50) so a stutter does not loop for long. Per-frame application needs a render-frame hook; if there is only `client_tick_pre`, apply the accumulated delta once per tick (20 Hz steps will feel coarse). The Adaptive engine measures dt with `System.nanoTime` and clamps it, see below.

### Turning the view

`applyTrackedMouseDelta(dx, dy)` (`rotation/PlayerMouseRotationApplier`): `yaw += dx * 0.15; pitch -= dy * 0.15`; pitch clamped to [-90, 90]; the previous-frame rotation values are shifted by the same amount so the rendered view does not interpolate. Both engines pass `dx = steps * scale` and `dy = -steps * scale`, where

```
scale = (sens * 0.6 + 0.2)^3 * 8        // sens = the mouse sensitivity option (0..1)
```

so the effect is the same as moving the mouse by `steps` counts: the view turns by `steps * scale * 0.15` degrees. Positive vertical steps look down. `RotationManager.getViewYaw/Pitch` return the player's yaw/pitch (or the free-look saved values when Freelook is active; ignore Freelook for now).

### Simple mode (`AimAssistRotationSubModule`)

Per-engine state: accumulators `hAcc`, `vAcc` (mouse steps, float); velocities `hv` (`horizontalVelocity`), `hvb` (`horizontalVelocityBuffer`), `vv` (`verticalVelocity`), `vvb` (`verticalVelocityBuffer`); `lastAngleDiff`; `prevTargetX/Z`; `prevOnLeft`, `prevAbove`; `sampleCounter`; `swapTickCounter`; `retargetCounter`; `pitchBoost`, `yawBoost`; the drift state (`driftTimer`, `randomOffsetX/Y`, `driftX/Y`). `reset()` (`resetRotationState`) zeroes only `hAcc, vAcc, randomOffsetX/Y, driftX/Y` (the velocity buffers and flags persist). `onDisable`: target = null, then reset.

Aim step (after `tick()` chose a target): `updateVelocityBuffers(); applyRotation()`.

```
updateVelocityBuffers():
    swapTickCounter += 1
    if swapTickCounter > 10:
        vvb = vv; hv = hvb; hvb = 0; vv = 0; swapTickCounter = 0
```

(Every 11 ticks the velocity gathered during the last window becomes the one in force for the next window; the horizontal axis uses `hv`, the vertical axis uses `vvb`.)

```
applyRotation():
    updateDrift()
    tx = target.x; ty = target.feetY; tz = target.z         // position, interpolated by partial ticks when the host offers it
    if TargetArea == Closest:
        (cx, cz) = closest point of the target's bounding box to the player's x/z       // RotationUtil.T; if that coordinate equals the player's, add 0.01
        mx = target.x - target.prevX; mz = target.z - target.prevZ                        // original f()/R()
        prevCx = cx - mx; prevCz = cz - mz
        tx = prevCx + (cx - prevCx) * partialTicks; tz = prevCz + (cz - prevCz) * partialTicks
    motX = tx - prevTargetX; motZ = tz - prevTargetZ; prevTargetX = tx; prevTargetZ = tz     // change since the last worker tick (mostly 0, a jump on frames where the position updates)
    px = tx + motX * 1.7; pz = tz + motZ * 1.7                                               // predicted point
    yaw = viewYaw
    h = abs(wrap180(bearing(player -> (px,pz)) - yaw))                  // RotationUtil.C(...), degrees as double, 0..180
    onLeft = (int) wrap180(bearing(player -> (px,pz)) - yaw) < 0         // RotationUtil.p; true: target is to the left, yaw has to decrease
    vDiff = (int) wrap180(player.pitch - desiredPitch(player -> (tx, ty, tz)))    // RotationUtil.H; see note; desiredPitch = -atan2(ty - player.y, horizDist) in degrees
    pitchDown = vDiff < 0                          // [targetAbove]: pitch has to increase, look down
    dead = abs(vDiff) - 10                         // [verticalDeadZoneDistance]

    hf = 1 + U(0,2) + h/50
    vf = 1 + U(0,2) + abs(dead)/50
    if abs(h - lastAngleDiff) > 6: hf += h/35
    hf += max(0, (9 - dist)/2.5 - 2)               // dist = player.distanceTo(target); close-range boost
    strafe = player.input.leftImpulse              // +1 left (A), -1 right (D)
    away = onLeft ? strafe < 0 : strafe > 0
    if StrafeIncrease && away: hf *= 1.6
    if dist < 0.5: hf /= 5

    ha = hf/90 * (onLeft ? -1 : 1)
    va = vf/90 * (pitchDown ? 1 : -1)
    if h < 5:
        ha = 0; hv *= 0.7
        if (onLeft ? strafe > 0 : strafe < 0): hv *= 0.5                 // moving toward the target
    if onLeft != prevOnLeft:  hv = -hv; hvb = -hvb; hAcc = 0
    if pitchDown != prevAbove: vvb = -vvb; vv = -vv; vAcc = 0
    if dead < 5: va = 0; vvb *= 0.7
    hvb += ha; vv += va
    sh = hv; sv = vvb
    if abs(sh) > 10: hvb = 0; hv = 0; return                              // returns before updating prev flags and sampleCounter
    hAdj = sh * 0.15
    if h <= 9: hAdj /= (10 - h)
    if NaN(hAdj): hvb = 0; hv = 0; return
    queueHorizontal(hAdj)
    if AimVertically:
        vAdj = sv * 0.15
        if NaN(vAdj): vv = 0; vvb = 0; return
        queueVertical(vAdj, vDiff)
    prevAbove = pitchDown; prevOnLeft = onLeft
    sampleCounter += 1; if sampleCounter > 10: lastAngleDiff = h; sampleCounter = 0
```

`vDiff` note: the original aims the pitch at the target's **feet** Y relative to the player's own Y coordinate (`Entity.A()` for the target, `Entity.N()` for the player; neither includes the eye height), so at equal ground level the pull is toward pitch 0 and not at the body. Keep this as is; do not "fix" it to eye height.

```
queueHorizontal(adj):
    if adj != 0:
        adj *= 5
        speed = HorizontalSpeed
        a = RotationUtil.a(player, target)          // integer yaw difference using the body yaw
        if a <= 10: pitchBoost = speed              // [original name]
        if pitchBoost > 0: speed -= pitchBoost / 3; pitchBoost -= a / 200
        hAcc += speed * adj
    else hAcc = 0
queueVertical(adj, diff):
    if adj != 0:
        adj *= 5
        speed = VerticalSpeed
        if abs(diff) <= 10: yawBoost = speed        // [original name]
        if yawBoost > 0: speed -= yawBoost / 3; yawBoost -= abs(diff) / 200
        vAcc += speed * adj
    else vAcc = 0
```

Drift (`updateDrift`, called at the top of `applyRotation`; adds tiny random mouse counts so the aim is not perfectly smooth):

```
driftTimer += 1
if driftTimer >= 250 + rng.nextInt(50):
    driftTimer = randomInt(-100, -50)                  // upper bound exclusive
    randomOffsetX = randomInt(-1, 2); randomOffsetY = randomInt(-1, 2)      // -1, 0 or 1
hStep = randomOffsetX; vStep = randomOffsetY
if rng.nextInt(10) < 2: hStep = 0
if rng.nextInt(10) < 2: vStep = 0
if driftTimer < 0: hStep = 0; vStep = 0
if rng.nextInt(20) == 1: driftX += hStep; driftY += vStep
if (hAcc > 0 && driftX < 0) || (hAcc < 0 && driftX > 0): driftX = 0
```

(The original also draws two further `nextInt(10) < 2` rolls with empty bodies; skip them.)

Per frame (`EventPreRenderTick`, only while the world exists and `target != null`):

```
hAcc += driftX; vAcc += driftY
hSteps = trunc(hAcc); vSteps = trunc(vAcc)          // toward zero
hAcc -= hSteps; vAcc -= vSteps
applyTrackedMouseDelta(hSteps * scale, -(vSteps * scale))     // yaw += hSteps*scale*0.15 ; pitch += vSteps*scale*0.15
driftX = 0; driftY = 0
```

If the module sits on a client without a per-frame hook, do this once per client tick.

### Adaptive mode (`AimAssistTargetingSubModule`)

Targeting and gating are as above. `reset()` zeroes all state below (plus `pendingYaw/Pitch`, `initialized=false`, `aimPointInitialized=false`, `lastFrameNanos=0`, `noiseStartNanos=now`, drift values). `onEnable` and `onDisable` call it.

Constants: `SNAP_ENTER = 5`, `SNAP_EXIT = 7`, `SNAP_MAX_ANGLE = 20` (unused). Snap needs `HorizontalSpeed > 20` or (`Aim vertically` and `Vertical speed` > 20); the value ranges stop at 10, so snap is unreachable with valid profiles. The `shouldSnap` hysteresis (enter at `|err| <= 5`, leave above 7), `resolveSnapPoint` and the snap application in the frame handler can be omitted unless a profile can load values above 10. All formulas below assume `snapYaw = snapPitch = false`.

Each worker step (`updateAim`), `dt` and helpers:

```
dt = first step ? 1/60 : clamp((now - lastFrame) in seconds, 1/120, 0.12)          // 0.008333334 .. 0.12
smoothStep(e0, e1, x) = t*t*(3 - 2t), t = clamp((x - e0)/(e1 - e0), 0, 1)
lerp(f, a, b) = a + f*(b - a)
```

Note: the worker steps at about 1 ms but `dt` is clamped to at least 1/120 s, so each step integrates 8.3 ms of motion. In effect the engine runs about 8 times faster than a 120 Hz reading of the constants suggests. Open question for the implementer: replicate this literally (1 kHz steps with dt = 1/120) or retune (see the end of this file).

1. Aim point (`resolveAimTarget`):

```
eyeY = player.y + player.eyeHeight
minY, maxY = target.boundingBox.minY, maxY ; centerY = minY + (maxY - minY) * 0.65
airOff = min(0.85, airFactor); eyeOff = 0.1 + airOff
eyeAligned = clamp(eyeY - eyeOff, minY + 0.01, maxY - 0.01)
blend = clamp(airOff / 0.55, 0, 1)
tY = clamp(eyeAligned + (centerY - eyeAligned) * blend, minY + 0.01, maxY - 0.01)
Center: (target.x, tY, target.z)
Closest: (cx, cy, cz) = closest point on the box to the player (cy from RotationUtil.T uses the player's eye Y)
         cy = clamp(cy - eyeOff, minY+0.01, maxY-0.01); cy += (centerY - cy)*blend; cy = clamp(cy, ...)
         smooth with the previous point: p = prev + (new - prev) * 0.35 (when predictionInitialized); store as prev
```

2. Aim point smoothing and lead:

```
tm = target motion (dx, dy, dz); rm = tm - player motion
lead = tm + rm * (0.08, 0.1, 0.08)
first step: aim = resolved; leadV = lead
targetHS = hypot(tm.x, tm.z); relHS = hypot(rm.x, rm.z); dist = player.distanceTo(target)
aimSm = clamp((Closest ? 0.30 : 0.28) + min(0.35, relHS*0.5), 0.08, 0.75)
leadSm = clamp(0.18 + min(0.42, (targetHS + relHS*0.25)*0.72), 0.12, 0.68)
frameScale = clamp(dt*60, 0.45, 2.4)
aimBlend = 1 - (1 - aimSm)^frameScale; leadBlend = 1 - (1 - leadSm)^frameScale
aim += (resolved - aim) * aimBlend; leadV += (lead - leadV) * leadBlend
if hypot(resolved.x - aim.x, resolved.z - aim.z) > 0.3 + targetHS*1.3 + relHS*0.4: aim = resolved; leadV = lead
leadAmount = clamp(0.35 + dist*0.045 + targetHS*0.95 + min(0.18, relHS*0.12), 0.1, 1.05)
leadAmount *= 0.3 + 0.7 * clamp((dist - 0.8)/2.5, 0, 1); leadAmount = max(0.05, leadAmount)
```

3. Player air state:

```
eyeY = player.y + eyeHeight
measuredVV = (initialized && lastEyeY != 0) ? (eyeY - lastEyeY)/dt : 0
verticalVelocity += (measuredVV - verticalVelocity) * 0.65; lastEyeY = eyeY
if player.onGround: lastGroundEyeY = eyeY; airFactor *= 0.35
else:
    if lastGroundEyeY == 0: lastGroundEyeY = eyeY
    h = max(0, eyeY - lastGroundEyeY)
    airFactor = max(airFactor*0.92, max(min(0.7, max(0, verticalVelocity)*0.34), min(0.82, h*0.58)))
```

4. Vertical lead and target angles:

```
vOff = clamp(abs(aim.y - eyeY)/0.7, 0, 1)
vLead = leadV.y * min(leadAmount, 0.7 + dist*0.04) * (0.28 + 0.52*vOff)
lim = 0.16 + dist*0.055; vLead = clamp(vLead, -lim, lim)
adj = (aim.x, aim.y + vLead, aim.z)
dx = adj.x - player.x; dz = adj.z - player.z; dy = adj.y - eyeY; hd = hypot(dx, dz)
targetYaw = deg(atan2(dz, dx)) - 90
targetPitch = -deg(atan2(dy, max(hd, 1e-4)))
```

(`leadAmount` is computed but only the vertical lead is applied; horizontal lead is not used.)

5. Target-rate limiting (only when `initialized`):

```
yawChg = abs(wrap180(targetYaw - lastTargetYaw)); pitChg = abs(wrap180(targetPitch - lastTargetPitch))
thr = Closest ? 20 : 12
abrupt = clamp((max(yawChg, pitChg) - thr)/50, 0, 1)
overshoot = max(overshoot, abrupt)
if abrupt > 0.3: aimStrength *= 0.3; aim = resolved; leadV = lead
yawScale = 1 + min(2, yawChg/60); pitScale = 1 + min(2, pitChg/60)
maxYawRate = (120 + relHS*700) * yawScale; maxPitRate = (95 + abs(leadV.y)*550) * pitScale
viewDiff = abs(wrap180(targetYaw - viewYaw)); wide = smoothStep(10, 35, viewDiff)
maxYawRate = clamp(maxYawRate * (1 + wide*1.5), 90, 1080); maxPitRate = clamp(maxPitRate, 70, 500)
yawStep = clamp(wrap180(targetYaw - lastTargetYaw), -maxYawRate*dt, maxYawRate*dt)
pitStep = clamp(wrap180(targetPitch - lastTargetPitch), -maxPitRate*dt, maxPitRate*dt)
targetYaw = lastTargetYaw + yawStep; targetPitch = lastTargetPitch + pitStep
overshoot *= 0.02^dt; if overshoot < 0.01: overshoot = 0
overshootMul = 1 + 3*overshoot
```

(The `overshoot*=...` and `overshootMul` lines run on every step, also the first.)

6. Errors and aim strength:

```
playerYaw = viewYaw; playerPitch = viewPitch
yawErr = wrap180(targetYaw - playerYaw); pitErr = AimVertically ? wrap180(targetPitch - playerPitch) : 0
ay = abs(yawErr); ap = abs(pitErr); comb = hypot(ay, ap)
desired = 1 - smoothStep(1.5, 8, comb)
if initialized:
    closing = -(ay - abs(lastYawDiff))/dt
    desired = clamp(desired + clamp(closing/20, -0.3, 0.3), 0, 1)
blend = desired > aimStrength ? clamp(dt*3, 0.01, 0.25) : clamp(dt*20, 0.05, 0.8)
aimStrength += (desired - aimStrength) * blend ; cs = aimStrength
```

7. Target rates (when `initialized`):

```
targetYawRate = wrap180(targetYaw - lastTargetYaw)/dt ; targetPitRate likewise
playerYawRate = wrap180(playerYaw - lastPlayerYaw)/dt ; playerPitRate likewise
ab = clamp(dt*12, 0.05, 0.45)
yawAccel += (targetYawRate - yawAccel)*ab ; pitchAccel += (targetPitRate - pitchAccel)*ab
sTY = yawAccel ; sTP = pitchAccel                 // smoothed target rates; 0 on the first step
```

8. Speed factors and bias:

```
hs = HorizontalSpeed*0.75 ; vs = VerticalSpeed*0.75
hsf = clamp((hs - 10)/90, 0, 1) ; vsf = clamp((vs - 10)/90, 0, 1)            // 0 for any UI value
if sign(yawErr) != sign(lastYawDiff) && abs(yawErr) > 0.1 && abs(lastYawDiff) > 0.1: yawBias *= 0.3        // pitch likewise
yawBias += yawErr*dt*cs^2*(1 - hsf) ; pitchBias += pitErr*dt*cs^2*(1 - vsf)
ret = 1 - (1 - cs)*clamp(dt*5, 0, 0.5) ; yawBias *= ret ; pitchBias *= ret
yawBias = clamp(yawBias, ±15*(1 - hsf*0.9)) ; pitchBias = clamp(pitchBias, ±10*(1 - vsf*0.9))
yawErrVel = initialized ? (yawErr - lastYawDiff)/dt : 0 ; pitErrVel likewise
yawVelocity = yawVelocity*0.85 + yawErrVel*0.15 ; pitchVelocity likewise
```

9. Flicks:

```
ft = Closest ? 1.5 : 0.5
yawSign = signum(yawErr)
yawFlick = (yawSign != lastYawSign && abs(yawErr) > ft) ? min(yawFlick + 1, 8) : max(0, yawFlick - dt*3) ; lastYawSign = yawSign   // pitch likewise
yf = clamp(yawFlick/5, 0, 1) ; pf = clamp(pitchFlick/5, 0, 1)
```

10. Gains (`lh = min(hs, 10)`, `lv = min(vs, 10)`):

```
hg = (lh - 1)/9 squared ; vg = (lv - 1)/9 squared
hScale = 0.15 + 0.85*clamp(hg, 0, 1) ; vScale = 0.15 + 0.85*clamp(vg, 0, 1)
yawErrGain   = lerp(cs, 8,   2.5 + lh*0.15) * hScale        pitErrGain   = lerp(cs, 7,   2.2 + lv*0.13) * vScale
yawBiasGain  = lerp(cs, 0.15, 0.8 + lh*0.04) * hScale       pitBiasGain  = lerp(cs, 0.12, 0.65 + lv*0.035) * vScale
yawVelGain   = lerp(cs, 0.08, 0.25) * hScale                pitVelGain   = lerp(cs, 0.06, 0.2) * vScale
tYawGain     = (0.85 + lh*0.015) * hScale                   tPitGain     = (0.82 + lv*0.013) * vScale
yawComp      = lerp(cs, 0.1, 0.3)                           pitComp      = lerp(cs, 0.08, 0.25)
yawErrGain *= 1 - 0.6*yf ; yawVelGain *= 1 + 2*yf ; pitErrGain *= 1 - 0.6*pf ; pitVelGain *= 1 + 2*pf
```

11. Rates in degrees per second:

```
yawRate = yawErrGain*yawErr + yawBiasGain*yawBias + yawVelGain*yawVelocity + tYawGain*sTY - yawComp*playerYawRate
if AimVertically: pitRate = pitErrGain*pitErr + pitBiasGain*pitchBias + pitVelGain*pitchVelocity + tPitGain*sTP - pitComp*playerPitRate
else: pitRate = 0; pitchBias = 0; pitchVelocity = 0
pitRate += computePitchDrift(playerPitch, dt, now)              // every step (snap is off)
if StrafeIncrease && abs(strafe) > 0.01 && (yawErr > 0 ? strafe < 0 : strafe > 0): yawRate *= 1.15       // note: 1.15 here, 1.6 in Simple
wideYaw = smoothStep(8, 40, ay) ; wideMul = 1 + wideYaw*2.5
yawBase = (22 + lh*15)*hScale*overshootMul*wideMul ; pitBase = (18 + lv*13)*vScale*overshootMul
yawMot  = (abs(sTY)*0.4 + 18)*(0.35 + hScale*0.65)*wideMul ; pitMot = (abs(sTP)*0.38 + 14)*(0.35 + vScale*0.65)
maxYaw = min(400*overshootMul*wideMul, max(yawBase, yawMot)) ; maxPit = min(300*overshootMul, max(pitBase, pitMot))
yawRate = clamp(yawRate, ±maxYaw) ; pitRate = clamp(pitRate, ±maxPit)
distScale = smoothStep(0.5, 3, dist)
wBase = lerp(wideYaw, 0.15, 0.65)
yawRate *= lerp(cs, wBase + (1 - wBase)*distScale, 0.4 + 0.6*distScale)
pitRate *= lerp(cs, 0.2 + 0.8*distScale, 0.45 + 0.55*distScale)
```

12. Noise (added after the distance scaling; `t = (now - noiseStart)` in seconds):

```
hiYaw   = 0.4 sin(62.83t) + 0.25 sin(47.12t) + 0.15 sin(78.54t)
hiPitch = 0.35 sin(56.55t + 1.3) + 0.2 sin(43.98t + 0.7) + 0.12 sin(72.26t + 2.1)
midYaw  = 0.8 sin(12.57t) + 0.5 sin(7.85t) ; midPitch = 0.6 sin(10.47t + 0.9) + 0.4 sin(5.65t + 1.8)
loYaw   = 0.3 sin(1.26t) ; loPitch = 0.2 sin(0.94t + 0.5)
ns = 0.15 + 0.85*cs ; sp = 0.5 + 0.5*(1 - hg)
yawNoise = (hiYaw + midYaw + loYaw)*ns*sp*1.5 ; pitchNoise = (hiPitch + midPitch + loPitch)*ns*sp
yawRate += yawNoise ; if AimVertically: pitRate += pitchNoise
```

13. Pitch drift (`computePitchDrift(playerPitch, dt, now)`, always added to `pitRate` even when `Aim vertically` is off):

```
s = 0.65 + 0.35*aimStrength
if driftNext == 0 || now >= driftNext:
    amp = lerp(s, 0.05, 0.15)
    corr = playerPitch > 22 ? -0.18 : (playerPitch < -22 ? 0.18 : 0)
    driftTarget = clamp((U*2 - 1)*amp + corr, -0.5, 0.5)
    driftNext = now + 300 ms + rng.nextInt(420) ms
spring = lerp(s, 2, 5) ; damp = 0.04^dt
driftVelocity += (driftTarget - driftPos)*spring*dt ; driftVelocity *= damp ; driftPos += driftVelocity*dt
lim = lerp(s, 0.45, 0.8)
if driftPos > lim: driftPos = lim; driftVelocity = min(0, driftVelocity)
else if driftPos < -lim: driftPos = -lim; driftVelocity = max(0, driftVelocity)
driftNoise += ((U*2 - 1) - driftNoise)*clamp(dt*5, 0.02, 0.18)
t = (now - noiseStart) seconds
noise = 0.35 sin(8.7t + 0.4) + 0.22 sin(13.1t + 2.2) + 0.12 sin(19.6t + 1.1) + driftNoise*0.3
out = driftVelocity*0.25 - driftPos*lerp(s, 1.4, 3.0) + noise*lerp(s, 0.35, 0.9)
limit = lerp(s, 0.25, 0.55) * (1 - 0.85*smoothStep(72, 88, abs(playerPitch)))
return clamp(out, ±limit)
```

14. Convert to mouse counts:

```
yawDelta = yawRate*dt ; pitDelta = pitRate*dt                  // degrees this step
unit = scale*0.15                                              // degrees per mouse count
if unit > 1e-5:
    yawU = yawDelta/unit ; pitU = pitDelta/unit
    pitBlend = AimVertically ? vsf : 0
    if hsf > 0: pendingYaw += yawU*(1 - hsf) + clamp(yawErr/unit - pendingYaw, ±hs*2)*hsf      // not reachable (hsf = 0)
    else pendingYaw += yawU
    pending pitch likewise with pitBlend (0 when vertical is off or vs <= 10)
initialized = true
lastYawDiff = yawErr ; lastPitchDiff = pitErr ; lastTargetYaw = targetYaw ; lastTargetPitch = targetPitch ; lastPlayerYaw = playerYaw ; lastPlayerPitch = playerPitch
```

Per frame (`EventPreRenderTick`, world exists and `target != null`):

```
yawSteps = trunc(pendingYaw) ; pitchSteps = trunc(pendingPitch)
pendingYaw -= yawSteps ; pendingPitch -= pitchSteps
applyTrackedMouseDelta(yawSteps*scale, -pitchSteps*scale)
```

Without the snap branch, the sub-integer remainder carries to the next frame.

## Effects on the game

- Turns the player's view (yaw always, pitch when `Aim vertically` is on, plus a small automatic pitch drift in Adaptive even when it is off) through mouse-equivalent steps; it neither attacks nor presses keys. Vanilla mouse-look math applies (the delta is `steps * scale * 0.15` degrees), so the server sees ordinary rotations in the next move packet.
- Claims: reads `SharedModuleControlClaims.movementInput.isLocked()` (aiming stops while another module, for example KillAura or Scaffold, has locked it). Does not take a claim; it should take a low-priority rotation claim in `core/control.rs` so that a rotating module (KillAura, Scaffold) wins.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| Worker threads (1 ms) | fixed-step accumulator inside `client_tick_pre` or a per-frame hook | unconfirmed |
| `EventPreRenderTick` (apply mouse steps) | per-frame hook (not in the guide's table); fallback `client_tick_pre` | unconfirmed |
| view turn | `ClientHost::set_local_rotation(yaw, pitch)` | unconfirmed |
| entity list, bounding boxes, eye position | `level_all_entities`, `entity_bounding_box`, `entity_eye_position` | unconfirmed |
| crosshair block test (`Check block break`) | `crosshair_target` | unconfirmed |
| attack button down | track via `mouse_button_pre`/`input_key`, or host read | unconfirmed |
| strafe input (`movementInput().leftImpulse`) | `movement_input` (read the left/right axis) | unconfirmed |
| player/target motion, onGround, health, riding, effects | host reads | unconfirmed |
| `movementInput` claim | `core/control.rs` | n/a |

## Native route

None expected.

## Original names

- `AimAssistRotationSubModule` = mode **Simple**; `AimAssistTargetingSubModule` = mode **Adaptive**; both are `SubModule<AimAssist>` and have no values.
- Simple: `pitchBoost` is used for the horizontal axis and `yawBoost` for the vertical axis; `targetAbove` = "pitch must increase (look down)"; `horizontalVelocityBuffer`/`horizontalVelocity` swap every 11 ticks.
- `RotationUtil.a(e1, e2)`: integer yaw difference between `e1`'s yaw and the bearing to `e2`. `RotationUtil.C(x, z, yaw, tx, tz)`: same as a double. `RotationUtil.p`: "target is left" (signed difference negative). `RotationUtil.H(entity, x, y, z)`: integer pitch difference to a point. `RotationUtil.T(...)`: closest bounding-box point.
- `Entity.c()`/`A()`/`Z()`: x, feet y, z of an entity (interpolated x/z when available); `Entity.z()/h()`: raw x/z; `Entity.f()/R()`: previous-tick x/z; `Entity.N()`: y; `Entity.X()`: eye height; `Entity.t()/q()/T()`: motion x/y/z; `EntityLivingBase.w$...15l9epb()`: health; `Entity.b$...fqlxe4()`: onGround; `Entity.M$...ff28xj()`: isDead.
- `Minecraft.gameSettings().y()`: mouse sensitivity. `MappedClasses.zm`: living entity. `Entity.S$...dgzs12()`: riding entity.
- `PlayerMouseRotationApplier.applyTrackedMouseDelta`: described above. `MathUtil.wrapAngleTo180` = vanilla `wrapDegrees`.

## Open questions (decide before implementing Adaptive)

1. dt/cadence. The Java steps Adaptive about every 1 ms with `dt` clamped up to 1/120 s, so every constant behaves as if the loop ran at 120 Hz while it really runs near 1 kHz. Decide whether to replicate that (1 kHz fixed step, dt = 1/120) or to run at true 120 Hz (every constant then acts roughly 8 times slower).
2. A render-frame hook is not in the guide's hook table. Without one, mouse steps can only be applied per client tick.

# Triggerbot

Java: `module/combat/Triggerbot.java`
Category: combat
Wave: 2

Attacks when the crosshair is on a valid target and the attack is charged. It never turns the view. No sibling package.

## Values

Display order (Java `addValue` order): Target Settings, Extra delay, Mouse over delay, Require mouse down, Ignore activation click, Air crits, Shield check, Select first hit, Target miss chance, Early hit chance, Limit to items, Allowed Items.

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Target Settings Triggerbot` | none | entity filter (see below) | `1000000` | | always |
| `Extra delay` | none | random range (ticks) | 0 to 0 | allowed -20 to 20, step 0.1, format `#`, suffix `ticks`. "Extra delay after attack cooldown (in ticks). Negative values attack before cooldown is complete." | always |
| `Mouse over delay` | none | random range (ms) | 0 to 0 | allowed 0 to 200, step 10, suffix `ms`. "Delay after your crosshair reaches a target before attacking." | always |
| `Require mouse down` | none | bool | false | | always |
| `Ignore activation click` | none | bool | false | "Ignores first manual click (unless already hovering a valid target with attack ready)" | `Require mouse down` on |
| `Air crits` | none | bool | false | "Won't attack in air unless you will crit" | always |
| `Shield check` | none | bool | false | "Won't attack players blocking with shield. Using HitSwap module with axes will override this behavior." | always |
| `Select first hit` | none | bool | false | "Waits for the opponent to hit you first before attacking" | always |
| `Target miss chance` | none | number (%) | 0 | 0 to 100, step 1, format `#`. "Chance to attack without hovering a valid target when attack is ready" | always |
| `Early hit chance` | none | number (%) | 0 | 0 to 100, step 1, format `#`. "Chance to attack earlier than attack is ready" | always |
| `Limit to items` | none | bool | false | "Trigger functions only while holding selected items" | always |
| `trigger-alloweditems` | none | item list | empty | allow-list. An empty list matches everything (`isValid(stack, false)`). | `Limit to items` on |

Entity filter value (`EntityTargetFilterValue`, shared; core spec covers serialisation): value string is seven chars `0/1` in the order Players, Mobs, Peaceful, Neutral, Ignore naked, Ignore invisible, Ignore behind walls; default `1000000`. The child boolean ids are `Players<parent id>` and so on (for example `PlayersTarget Settings Triggerbot`). `isValidTarget(entity)` is in `value/EntityTargetFilterValue.java`.

## Behaviour

### State

`attackTimer`: ms since the last attack-button press event (reset by the input handlers). `mouseDown`, `waitingForFirstHit`, `selectTargetId=-1`, `graceActive`, `selectTimer`, `mouseOverTargetId=-1`, `mouseOverDelayMs`, `mouseOverTimer`, `missAttackPending`, `earlyHitTicks`, `releasePending`, `lastHurtTime`.

### On disable

`mouseDown=false; missAttackPending=false; earlyHitTicks=0;` reset the mouse-over state and the select state; if `releasePending` release the attack key and clear it.

### Input handlers (`EventKeyPress` and `EventMouseButton`, only for the attack mapping, only when a player exists)

`handleInput(pressed, event)`:

```
if RequireMouseDown && pressed && !mouseDown:
    mouseDown = true
    if IgnoreActivationClick && canAttack(false):
        cancelClick = false
        if !isAttackReady(-ExtraDelay.minInt): cancelClick = true         // the stored range minimum, as an int
        if crosshairRay.type == MISS: cancelClick = true                  // not block, not entity
        if cancelClick: cancel the input event (the click does not happen)
    return
if pressed:
    attackTimer.reset()
    earlyHitTicks = (EarlyHitChance > 0 && rand(100) < EarlyHitChance) ? 2 + rand(2) : 0     // 2 or 3 ticks
    hovering = crosshair entity exists && isValidTarget(entity)
    missAttackPending = hovering && TargetMissChance > 0 && rand(100) < TargetMissChance
```

Releases are not handled here; they are detected in the tick.

### Tick (`EventPreTick`)

```
if player == null: return
hurtTime = player.hurtTime                       // EntityLivingBase.c$src$I$15a9iwo
wasJustHurt = lastHurtTime <= 0 && hurtTime > 0
lastHurtTime = hurtTime
if RequireMouseDown && mouseDown && !attackKey physically down: mouseDown = false; resetSelectState()
if SelectFirstHit && waitingForFirstHit && selectTargetId != -1 && wasJustHurt: waitingForFirstHit = false
if attackTimer.elapsed < 50 ms: return
if releasePending: release attack key; releasePending = false; return     // costs one tick
if !canAttack(true): return
cooldownOffset = -ExtraDelay.random() + earlyHitTicks                        // ticks, float
ray = extendedReachRayTrace
if ray is an entity hit:
    e = ray.entity
    if isValidTarget(e):
        if updateSelectFirstHit(e, wasJustHurt) && hasMouseOverDelayElapsed(e) && isAttackReady(cooldownOffset):
            release attack key
            releasePending = requestSyntheticAttack()          // true if no module vetoed and the key was pressed
    else:
        resetMouseOverState(); updateSelectGrace()
else:
    resetMouseOverState(); updateSelectGrace()
    if missAttackPending && isSelectFirstHitSatisfied() && isAttackReady(cooldownOffset):
        release attack key; releasePending = requestSyntheticAttack(); missAttackPending = false
```

`ExtraDelay.random()` is a fresh uniform draw in `[min, max]` every tick.

### canAttack(requireActivation)

```
if a screen is open or the window is unfocused: false
if requireActivation && (RequireMouseDown && !mouseDown): false
if LimitToItems && !AllowedItems.isValid(mainHandStack, false): false
if AirCrits && !player.onGround:
    if (player.posY - player.prevPosY) >= 0: false        // rising or level: no air attack, only while falling
true
```

### isAttackReady(offset)

`canBypassCooldown() || attackStrengthScale(offset) == 1.0`.

`attackStrengthScale(offset)` is vanilla's `player.getAttackStrengthScale(adjustTicks)`; the original calls `getCooledAttackStrength(partialTicks)` and tests `== 1.0f`. `offset` is added to the ticks since the last swing before the division, so a positive `offset` (negative Extra delay, or early-hit ticks) attacks before the charge is full and a negative `offset` (positive Extra delay) waits extra ticks. The 1.12.2 branch (`MC_1_12_2.v()` returns true unconditionally) is dropped.

`canBypassCooldown()`: only when the player is falling with fall distance of at least 1.5 (`RotationUtil.u`: `posY - prevPosY < 0 && fallDistance >= 1.5`), and then one of:
- `AutoMace` enabled and `hasReadyMace()`;
- `HitSwap` disabled (or absent) and the main hand item is the mace class (`MappedClasses.zx`; original class name unresolved, treat as the mace item);
- `HitSwap` enabled and `hasValidWeaponSwap()`.

If those fail it returns false. (A mace smash attack ignores the cooldown.)

### isValidTarget(entity)

```
if ShieldCheck:
    enforce = true
    if ShieldBreaker enabled && hasAxeInHotbar():         enforce = false
    if HitSwap enabled && hasAlternateAxe():              enforce = false
    if AutoMace enabled && canHandleMaceAttack():         enforce = false
    if enforce && entity is a player && RotationUtil.n(entity): return false     // n: player is blocking with a shield (shield in either hand with use time left > 0)
return TargetSettings.isValidTarget(entity)
```

Other modules (`ShieldBreaker`, `HitSwap`, `AutoMace`) have their own specs; treat missing ones as disabled.

### Mouse over delay

```
hasMouseOverDelayElapsed(e):
    if mouseOverTargetId != e.id: mouseOverTargetId = e.id; mouseOverDelayMs = (long) MouseOverDelay.random(); mouseOverTimer.reset()
    return mouseOverTimer.elapsed >= mouseOverDelayMs
resetMouseOverState(): mouseOverTargetId = -1; mouseOverDelayMs = 0; mouseOverTimer.reset()
```

### Select first hit

```
updateSelectFirstHit(e, wasJustHurt):
    if !SelectFirstHit: resetSelectState(); return true
    if selectTargetId != e.id: selectTargetId = e.id; waitingForFirstHit = true
    graceActive = false; selectTimer.reset()
    if waitingForFirstHit && wasJustHurt: waitingForFirstHit = false
    return !waitingForFirstHit
isSelectFirstHitSatisfied(): !SelectFirstHit || selectTargetId == -1 || !waitingForFirstHit
updateSelectGrace():
    if !SelectFirstHit || selectTargetId == -1: return
    if !graceActive: graceActive = true; selectTimer.reset(); return
    if selectTimer.elapsed >= 1000 ms: resetSelectState()
resetSelectState(): selectTargetId = -1; waitingForFirstHit = false; graceActive = false; selectTimer.reset()
```

So the bot waits until the player itself takes damage (`hurtTime` rising from 0) after first aiming at a target; looking away from valid targets for more than one second forgets the target.

## Effects on the game

- Synthetic attack: `AttackKeyController.releaseAttackKey()` then `requestSyntheticAttack(this)`, i.e. release `key.attack`, then press it unless a module cancels `SyntheticAttackRequestEvent`. Next tick (after at least 50 ms since the last click event) the key is released. In Rust: one `click_mapping("key.attack")`; keep the "skip the next tick" rule (so it attacks at most every second tick) and the 50 ms rule.
- May cancel the user's activation click (Ignore activation click) by cancelling the mouse/key event.
- Reads: crosshair ray with Reach/HitBoxes, attack strength, hurt time, held item.
- No rotation, no claims taken. Honors vetoes via the synthetic attack request.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreTick` | `client_tick_pre` | unconfirmed |
| `EventKeyPress`, `EventMouseButton` (attack mapping) | `mouse_button_pre`, `input_key`, `key_mapping_pre` (read-only host; cancelling the event needs the hook's return value) | unconfirmed |
| `requestSyntheticAttack` | queue `ClickAttack` -> `ClientHost::click_mapping("key.attack")` | unconfirmed |
| `getExtendedReachRayTrace` | `crosshair_target`, or `raycast` with reach and hitbox expansion when Reach/HitBoxes are on | unconfirmed |
| attack strength `getCooledAttackStrength` | host read of the local player's attack strength scale (not listed in the guide's table; may need a native read) | unconfirmed |
| `hurtTime`, `onGround`, `posY`, `prevPosY`, `fallDistance`, held item | host reads of the local player (`entity_*`/`camera`/inventory reads) | unconfirmed |
| shield check (`RotationUtil.n`) | host read of the target's held items and use state | unconfirmed |

## Native route

None expected. If the attack strength scale cannot be read, the cooldown has to be derived: ticks since the last swing divided by `attackStrengthTicks` (`20 / attackSpeed`), which the port can track itself from `client_tick_pre` and the swing/attack events. Record this as the fallback.

## Original names

- `EntityLivingBase.c$src$I$15a9iwo()`: `hurtTime`. `Entity.V$src$I$fk0dv5()`: `hurtResistantTime`. `Entity.b$src$Z$fqlxe4()`: `onGround`. `Entity.N()` and `Entity.W()`: `posY` and previous-tick `posY`.
- `MappedClasses.lG`: player class. `MappedClasses.zm`: living entity class. `MappedClasses.zx`: the item class `canBypassCooldown` tests for (the mace).
- `RotationUtil.u(entity)`: "is falling with fallDistance >= 1.5" (mace smash condition). `RotationUtil.n(player)`: "is blocking with a shield".
- `AttackCooldownUtil.isAttackReady(partialTicks)`: attack-strength test.

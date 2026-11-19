# HitSelect

Java: `module/combat/HitSelect.java`, `module/combat/wtap/WTapRightClickUseCancelMode.java` (sub-mode "Pause"), `module/combat/wtap/WTapSprintResetMode.java` (sub-mode "Active")
Category: combat
Wave: 2

HitSelect drops attack clicks that would be wasted. Its two modes live in the `wtap/` package (the file names say "WTap", the mode names are "Pause" and "Active"). The `WTap` module is separate (`WTap.md`).

It uses `combat/AttackPacketTimingTracker` (shared, core spec): `getAverageHitDelay()` in ms (mean of up to 19 recorded delays between this client's attack and the damage packet of the target, each under 500 ms; 0 when empty) and `getExpectedHurtTimeTicks() = floor(averageHitDelay / 50)`.

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Mode` | none | mode (sub-module selector) | `Pause` | `Pause`, `Active` | always. Description "Mode". |
| `Chance` | none | number (%) | 90 | 0 to 100, format `#`, 0 fraction digits | always |
| `Active-Preference` | none | mode | `KB reduction` | `KB reduction`, `Critical hits`. "KB reduction: Favors knockback reduction. Critical hits: Favors critical hit frequency." | `Mode` = `Active` |

`Active-Preference`: the value is owned by the sub-module named `Active`, so its id is `<sub-module name>-<value name>`. The `Pause` sub-module has no values. HUD suffix: `"<mode name> <chance>%"`.

`HitSelect.shouldTrigger()`: `Chance >= random(0..100)`, i.e. true with probability `Chance` percent (at Chance 0 it is almost never true; at 100 always).

## Behaviour

Only the selected sub-module's handlers run.

### Mode Pause (`WTapRightClickUseCancelMode`, original name; also read by `LeftClicker.isHitSelectActive`)

State: `cooldownTicks = -1`, `cancelActive = false`. Evaluated each `EventPreTick`:

```
if player == null: cancelActive = false; return
if cooldownTicks > 0: cooldownTicks -= 1; cancelActive = false; return
ray = extendedReachRayTrace
target = ray.entity if it is a living entity else none
if target == none && no screen open: cancelActive = false; return
if target != none && player.onGround && target.hurtResistantTime > 12:
    if !shouldTrigger(): cooldownTicks = 8        // constant read from a long: (int) -5882419382201614328L == 8
    cancelActive = true
    return
cancelActive = false
```

Reading: while the player is on the ground and the target in the crosshair is still in its hurt-invulnerability window (the counter starts at 20 after a hit, so `> 12` is roughly the first 8 ticks), attack clicks are swallowed. A failed chance roll still cancels this tick, then gives 8 free ticks. A successful roll keeps pausing next tick. If the player is airborne the click goes through (for critical hits).

`EventClickMouse` handler: when `cancelActive`, cancel the click event (the vanilla attack/use click for this tick does not run).

The module also publishes `isRightClickCancelActive()` (true only if Pause is the selected mode and `cancelActive`). The left clicker reads it (`isHitSelectActive`) to defer its own auto-clicks with the same `hurtResistantTime > 12` and `onGround` test (see `ClickerMod.md`). The method name says "right click" but the cancelled click is the attack click (`EventClickMouse` is the left-click event; the right-click event is a separate `EventRightClickMouse`).

### Mode Active (`WTapSprintResetMode`, original name)

State: `velocityTicks = 0`, `lastResetTime = 0`, `pendingTimestampUpdate = false`, `cancelUse = true` (initial value; reset to false at each pre-tick).

Handlers:

1. `EventPacketReceive`: if the local player exists and the packet is an explosion packet (class `qe`) or an entity-velocity packet whose entity id equals the local player's id: `velocityTicks = 7` (constant `(int) 988881679777005575L`).
2. `EventPreTick`: `if pendingTimestampUpdate: lastResetTime = now; pendingTimestampUpdate = false`. Then `cancelUse = false`.
3. `EventClickMouse` (a left click is about to attack), in this order:

```
if !HitSelect.shouldTrigger(): return                    // chance roll first
airborneAfterVelocity = false
if velocityTicks > 0:
    velocityTicks -= 1
    if player.onGround: velocityTicks = 0
    if Preference == KB reduction: return                 // allow the click while a knockback is being absorbed
    if player.motionY > 0: airborneAfterVelocity = true
    else if !player.onGround: return
ray = extendedReachRayTrace
if ray hits a living entity:
    target = ray.entity
    if !movingToward(target): return
    if !airborneAfterVelocity:
        expected = tracker.expectedHurtTimeTicks
        if target.hurtTime <= expected && (now - lastResetTime) >= tracker.averageHitDelay * 2:
            pendingTimestampUpdate = true; return          // let this click through, remember when
        if target.hurtTime > expected && target.hurtTime <= expected + 1: return    // let it through
    cancel the click event
    cancelUse = true
    ClientSettings.applyAttackEffects(target)             // fake the hit visually (see below)
```

`movingToward(target)`: `(target.posX - player.posX < 0) == (player.motionX < 0) && (target.posZ - player.posZ < 0) == (player.motionZ < 0)`, i.e. the player's horizontal motion signs point at the target on both axes.

Note: `target.hurtTime` is `EntityLivingBase.hurtTime` (original `c$src$I$15a9iwo`), distinct from `hurtResistantTime`.

4. While `cancelUse` is true (until the next pre-tick): cancel `EventPlayerUseItem` (an item-use started by right click), cancel `EventRightClickMouse`, and cancel `EventSendClickBlockToController` (the "continue destroying block" call). This stops the other half of a hit/use click pair in the same tick.

`ClientSettings.applyAttackEffects(target)`: cosmetic client-side stand-in for the cancelled attack, no packet is sent: (a) arm swing: if the player is not mid-swing, or the swing counter is at or past half the swing duration, restart the swing animation (`swingProgressInt = -1; isSwingInProgress = true`). The duration used is 6 ticks, or `6 + (1 + level) * 2` with Mining Fatigue; with Haste the threshold is 0, so the swing always restarts; (b) if the player is falling (fallDistance > 0, not on ground, not on a ladder, not in water, not blind, no vehicle) spawn the critical hit particles on the target; (c) if the held item's enchantment damage bonus against the target's creature attribute is above 0, spawn the enchantment crit particles. Port: swing arm only if Horizon exposes a swing call, particles optional. Must not send an attack packet.

## Effects on the game

- Pause: cancels the client's attack click event while active; the left clicker's cycle also holds off.
- Active: cancels the attack click, the use-item event, the right-click event and the block-destroy continuation for the rest of that tick; plays a local swing (and optional particles).
- No keys pressed, no rotation, no packets sent, no claims taken.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreTick` | `client_tick_pre` | unconfirmed |
| `EventClickMouse` (cancellable) | `interaction_key_mapping_triggered` (cancellable?) or `mouse_button_pre`; the guide lists both for `EventClickMouse`. Need the hook that can veto the attack mapping. | unconfirmed |
| `EventRightClickMouse`, `EventPlayerUseItem` | `interaction_key_mapping_triggered`, `right_click_item` | unconfirmed (guide: verify that `right_click_item` fires on the client) |
| `EventSendClickBlockToController` | no direct equivalent listed; likely covered by cancelling `key.attack` in `interaction_key_mapping_triggered` | unconfirmed |
| `EventPacketReceive` (velocity, explosion for the local player) | `client_packet`, or `player_velocity` | unconfirmed (guide: verify the side of `player_velocity`) |
| crosshair ray | `crosshair_target` / `raycast` | unconfirmed |
| `onGround`, `motionX/Y/Z`, `posX/Z`, `hurtTime`, `hurtResistantTime` | host reads of local player and target entity | unconfirmed |
| `AttackPacketTimingTracker` | `client_packet_send` (use-entity attack packets) plus `client_packet` (entity event 2 / hurt animation); core spec | unconfirmed |

## Native route

None expected. If no hook can veto the vanilla attack click, this module needs a native route on the client's attack-start function; record it after `hooks` is run.

## Original names

- `WTapRightClickUseCancelMode` is the mode shown as **Pause**; its method `isCancelActive()` is surfaced by `HitSelect.isRightClickCancelActive()`.
- `WTapSprintResetMode` is the mode shown as **Active**.
- `Entity.b$src$Z$fqlxe4()`: `onGround`. `Entity.V$src$I$fk0dv5()`: `hurtResistantTime`. `EntityLivingBase.c$src$I$15a9iwo()`: `hurtTime`. `Entity.t()/q()/T()`: motion x/y/z. `Entity.z()/h()`: position x/z. `Entity.S()`: entity id.
- `MappedClasses.zm`: living entity. `MappedClasses.qe`: explosion packet (assumed). `MappedClasses.YX`: entity-velocity packet.
- `COOLDOWN_TICKS` (8) and `VELOCITY_RESET_TICKS` (7) are `long` constants cast to int; the recovered constants are scrambled but truncate to these values.

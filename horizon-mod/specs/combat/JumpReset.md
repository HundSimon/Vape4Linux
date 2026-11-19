# JumpReset

Java: `module/combat/JumpReset.java`
Category: combat
Wave: 2

"Reduces knockback taken by jumping when hit." After the server's knockback reaches the local player, the module holds the jump key for one tick so the jump lands on the knockback tick.

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Chance` | none | number (%) | 40 | 0 to 100, format `#`, 0 fraction digits. "Chance of reducing knockback" | always |
| `Accuracy` | none | random range (%) | 40 to 60 | allowed 0 to 100, step 1, format `#`. "If you will jump, this is the chance that you will actually land a perfect jump reset on time" | always |
| `Only when targeting` | none | bool | false | "Only reduce knockback while being face to face with opponent" | always |
| `Water check` | none | bool | false | "Won't reduce knockback if in water" | always |

Display order: Chance, Accuracy, Only when targeting, Water check. HUD suffix: `"<chance>%"`.

## Behaviour

State: `jumping`, `shouldJump`, `waitingForReset`, `motionX/Y/Z` (expected values). `rng` = java.util.Random.

### On velocity packet (`EventPacketReceive`, any packet; ignores packets when the player is null)

```
if packet is an entity-velocity packet for the local player's entity id:
    mx, my, mz = packet motion        // Java: raw ints / 8000.0 (old 1/8000 fixed point). In 26.x use the packet's motion in blocks per tick directly.
    unsuitable = (mx == 0 && mz == 0) || my < 0
    if !unsuitable && shouldReduce():
        expected = (mx, my, mz); waitingForReset = true
```

`shouldReduce()`:

```
if jumping: false
if player has the Jump Boost effect: false          // PotionRegistry.Z (1.7.10 id 8)
if Water check on && player is in water: false      // isInWater() also returns true when the player is null
if Only when targeting && !isFacedByOpponent(): false
roll = rng.nextInt(100)
return roll >= 100 - Chance                          // true with probability Chance percent
```

`isFacedByOpponent()` (`RotationUtil.H` and `RotationUtil.F`, which are identical): there is another player (not the local one, alive, not dead, not a friend) within 6 blocks (3D distance) whose own yaw points at the local player to within 60 degrees: `angleBetween(opponent.yaw, bearingFrom(opponent, player)) < 60`, where the angle is the integer yaw difference (0..180) between the opponent's look yaw and the bearing from the opponent to the player. Only the yaw is tested. (Both of the Java pitch and yaw checks call the same function.)

### Each client tick pre (`EventPreTick`)

```
if player == null || !waitingForReset: return
if round3(player.motionX) == round3(expX) && round3(player.motionY) == round3(expY) && round3(player.motionZ) == round3(expZ):
    expected = 0; waitingForReset = false
    if !jumpKey.isDown(): shouldJump = true
```

`round3(x)` is HALF_UP to 3 decimals. Meaning: the knockback has been applied to the player's velocity this tick; `getDeltaMovement` still equals the packet's motion. (If the player's motion is changed by the tick before this check, the condition never holds and `waitingForReset` stays true until the next velocity packet overwrites it; the Java has no timeout.)

### Each player pre-tick (`EventPrePlayerTick`)

```
if shouldJump:
    roll = rng.nextInt(100); acc = Accuracy.random()          // fresh draw in [min, max]
    if roll < 100 - acc: return                               // not this tick, shouldJump stays true: tries again next tick
    press the jump key; (1.21.4 only: also set movementInput.jump = true)
    jumping = true; shouldJump = false
```

So `Accuracy` is the per-tick chance of firing; on a failed roll the module retries each tick until it succeeds, so the jump may come late.

### Each player post-tick (`EventPostPlayerTick`)

```
if jumping: release the jump key (physical state and logical state; 1.21.4 also movementInput.jump = false); jumping = false
```

The jump is therefore held for exactly one player tick.

Dropped branches: `MC_1_21_4`-only `movementInput().V(bool)` calls (the Rust port sets the mapping only; check whether `movement_input` needs a jump-flag edit in the same tick instead).

## Effects on the game

- Presses `key.jump` for one player tick, so vanilla jumps (if on the ground). No rotation, no packets, no claims.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPacketReceive` (entity velocity for the local player) | `client_packet` or `player_velocity` | unconfirmed (guide: verify the side of `player_velocity`) |
| `EventPreTick` | `client_tick_pre` | unconfirmed |
| `EventPrePlayerTick` | `client_tick_pre` while a local player exists (guide: verify `entity_tick_pre` for the local player) | unconfirmed |
| `EventPostPlayerTick` | `client_tick_post` | unconfirmed |
| press/release jump | `ClientHost::set_mapping_down("key.jump", true/false)`, or set the jump flag in `movement_input` | unconfirmed |
| player motion (`deltaMovement`), potion effect, in-water, other players' position and yaw | host reads | unconfirmed |

Ordering note: `Pre player tick` must run before vanilla reads the jump key for that tick, and `Post player tick` after it; with only `client_tick_pre` and `client_tick_post` the press happens in the pre hook of tick N and the release in the post hook of tick N.

## Native route

None expected.

## Original names

- `Minecraft.gameSettings().O()`: the jump key (`key.jump`).
- `Entity.t()/q()/T()`: motion x/y/z. `Entity.S()`: entity id. `PotionRegistry.Z`: Jump Boost. `Entity.h$src$Z$ftwoya()`: `isInWater`.
- `MappedClasses.YX`: entity-velocity packet. `Packet.n(packet, handler)`: dispatches the packet (and, when backtrack queues packets, each queued packet) to `handleVelocityPacket`.
- `MathUtil.randomExclusiveUpper(rng, lo, hi)` = `rng.nextInt(hi - lo) + lo`.

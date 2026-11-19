# NoClickDelay

Java: `module/render/hud/NoClickDelayHudModule.java`
Category: render (Game group)
Wave: 2

## Values

None. Module name `NoClickDelay`; description "Removes the click delay that normally occurs after missing an attack".

## Behaviour

Every `EventPreTick`: if the attack button is held and no screen is open, set the client's left-click counter to 0
(`Minecraft.r(0)`, the miss-delay field; `ForgeVersion.MC_1_8_9.d()` is ">= 1.8.9", true on 26.x too).
`ModManager.finishModuleInitialization` auto-enables it only on 1.8.9, so on 26.x it is a normal off-by-default module.

## Effects on the game

Resets the attack delay field each tick.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPreTick` | `client_tick_pre` | unconfirmed |
| attack button down | key-mapping state `key.attack` | unconfirmed |
| miss-time write | `ClientHost` setter probably missing | unconfirmed |

## Native route

Likely (private `missTime` field). Open question: the 26.x attack cooldown works differently; confirm the field before building.

## Original names

`Minecraft.r(int)` writes the miss-delay counter (mapped native call `MMinecraft.x`); unverified identity.

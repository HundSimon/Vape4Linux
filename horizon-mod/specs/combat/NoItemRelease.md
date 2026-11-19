# NoItemRelease

Java: `module/combat/NoItemRelease.java`
Category: utility (the Java registers it as `Category.OTHER` although it sits in `module/combat/`)
Wave: 2 (needs only a packet-send hook that can cancel; move to wave 3 if that hook cannot cancel)

Stops the client from telling the server you released the use-item key, so the item (a sword block, food, a potion) stays in use server-side.

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `noitemrelease-alloweditems` | none | item list (display name "Allowed items") | `swords`, `food`, `potions` | allow-list of item classes | always |

## Behaviour

On every outgoing packet (`EventPacketSend`):

```
if packet is the player-digging/action packet whose action is RELEASE_USE_ITEM
   && allowedItems.matches(player's held item):
        cancel the packet
```

(A `Minecraft.l$src$Z$b9uwii()` call named `inGui` precedes the check. It always returns false in the recovered code, so its branch, which cancelled every release regardless of the held item, is dead. Dropped.)

In 26.x the packet is the serverbound player-action packet with `Action.RELEASE_USE_ITEM` (the 1.8 `C07PacketPlayerDigging` with status `RELEASE_USE_ITEM`). The held item test uses the main hand.

Because the release is never sent, the server keeps the use-item state until something else ends it, for example a hotbar slot change or another use packet. The client still releases locally.

## Effects on the game

- Cancels outgoing release-use-item action packets while the held item is on the list. No keys, no rotation, no claims.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventPacketSend` (cancel) | `client_packet_send` (guide: observes or cancels outgoing play packets) | unconfirmed |
| held-item test | host read of the local player's main-hand stack, plus the shared item-list matcher | unconfirmed |

## Native route

None, as long as `client_packet_send` can cancel the action packet.

## Original names

- `MappedClasses.DN` / `CPacketPlayerDigging`: the player-action (digging) packet; `isReleaseUseItem()` tests the action.
- `Minecraft.l$src$Z$b9uwii()`: constant false, named `inGui` by the decompiler.
- `Minecraft.thePlayer().B$src$Lgg_vape_wrapper_impl_ItemStack_$impdvt()`: the held item (main hand).

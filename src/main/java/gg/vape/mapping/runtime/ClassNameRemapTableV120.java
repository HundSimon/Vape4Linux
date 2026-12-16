package gg.vape.mapping.runtime;

/**
 * Minecraft 26.3. Classes that only moved package (blaze3d -> renderpearl,
 * EnderMan -> Enderman, ...) are resolved by Vanilla263Mappings; this table
 * only carries the cases where 26.3 replaced a class outright.
 */
public class ClassNameRemapTableV120
extends ClassNameRemapTableV110 {
    public ClassNameRemapTableV120() {
        // The hand-less punch packet is what a swing sends in 26.3.
        this.Q("net/minecraft/network/play/client/C0APacketAnimation", "net/minecraft/network/protocol/game/ServerboundPunchPacket");
    }
}

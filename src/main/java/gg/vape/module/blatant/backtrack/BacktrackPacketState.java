package gg.vape.module.blatant.backtrack;

import gg.vape.utils.MathUtil;
import gg.vape.utils.datas.PlayerLocationSnapshot;
import gg.vape.wrapper.impl.Entity;
import gg.vape.wrapper.impl.ForgeVersion;
import gg.vape.wrapper.impl.NetworkPlayerInfo;
import gg.vape.wrapper.impl.SEntityPacket;
import gg.vape.wrapper.impl.SPacketEntity;
import gg.vape.wrapper.impl.SPacketEntityTeleport;
import gg.vape.wrapper.impl.Vec3;

public class BacktrackPacketState {
    private long encodedZ;
    private long encodedX;
    private long encodedY;

    public void applyAbsolutePacket(SPacketEntity entityPacket) {
        if (ForgeVersion.MC_1_12_2.d()) {
            double scale = BacktrackPacketState.positionScale();
            this.encodedX = (long)Math.floor(entityPacket.getDoubleX() * scale);
            this.encodedY = (long)Math.floor(entityPacket.getDoubleY() * scale);
            this.encodedZ = (long)Math.floor(entityPacket.getDoubleZ() * scale);
        } else {
            this.encodedX = entityPacket.getX();
            this.encodedY = entityPacket.getY();
            this.encodedZ = entityPacket.getZ();
        }
    }

    public static BacktrackPacketState fromAbsolutePacket(SPacketEntity entityPacket) {
        if (ForgeVersion.MC_1_12_2.d()) {
            double scale = BacktrackPacketState.positionScale();
            return new BacktrackPacketState(
                    (long)Math.floor(entityPacket.getDoubleX() * scale),
                    (long)Math.floor(entityPacket.getDoubleY() * scale),
                    (long)Math.floor(entityPacket.getDoubleZ() * scale));
        }
        return new BacktrackPacketState(entityPacket.getX(), entityPacket.getY(), entityPacket.getZ());
    }

    public static BacktrackPacketState fromTeleportPacket(SPacketEntityTeleport teleportPacket) {
        if (ForgeVersion.MC_1_12_2.d()) {
            double scale = BacktrackPacketState.positionScale();
            return new BacktrackPacketState(
                    (long)Math.floor(teleportPacket.getDoubleX() * scale),
                    (long)Math.floor(teleportPacket.getDoubleY() * scale),
                    (long)Math.floor(teleportPacket.getDoubleZ() * scale));
        }
        return new BacktrackPacketState(teleportPacket.getX(), teleportPacket.getY(), teleportPacket.getZ());
    }

    public void applyNetworkPlayerInfo(NetworkPlayerInfo playerInfo) {
        Vec3 position = playerInfo.getValues().getPosition();
        double scale = BacktrackPacketState.positionScale();
        this.encodedX = (long)Math.floor(position.getX() * scale);
        this.encodedY = (long)Math.floor(position.getY() * scale);
        this.encodedZ = (long)Math.floor(position.getZ() * scale);
    }

    public static BacktrackPacketState fromEntity(Entity entity) {
        double scale = BacktrackPacketState.positionScale();
        return new BacktrackPacketState(
                (long)Math.floor(entity.double_z() * scale),
                (long)Math.floor(entity.double_N() * scale),
                (long)Math.floor(entity.double_h() * scale));
    }

    private static double positionScale() {
        return ForgeVersion.MC_1_12_2.d() ? 4096.0 : 32.0;
    }

    public PlayerLocationSnapshot toSnapshot() {
        return new PlayerLocationSnapshot((double)this.encodedX / BacktrackPacketState.positionScale(), (double)this.encodedY / BacktrackPacketState.positionScale(), (double)this.encodedZ / BacktrackPacketState.positionScale());
    }


    public void applyRelativeMove(SEntityPacket entityPacket) {
        this.encodedX += (long)entityPacket.getDeltaX();
        this.encodedY += (long)entityPacket.getDeltaY();
        this.encodedZ += (long)entityPacket.getDeltaZ();
    }

    public BacktrackPacketState(long x, long y, long z) {
        this.encodedX = x;
        this.encodedY = y;
        this.encodedZ = z;
    }
}


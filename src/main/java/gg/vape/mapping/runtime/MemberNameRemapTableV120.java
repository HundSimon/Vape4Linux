package gg.vape.mapping.runtime;

import gg.vape.mapping.MappedClasses;

/** Minecraft 26.3 member renames on top of the 26.2 table. */
public class MemberNameRemapTableV120
extends MemberNameRemapTableV110 {
    protected void registries263() {
        // Enchantments stay in the world registries, which got their own builder.
        this.t(MappedClasses.qV, "createLookup", "createWorldLookup");
    }

    protected void renderPipeline263() {
        // GameRenderer#render lost its (DeltaTracker, boolean) parameters;
        // MEntityRenderer requests the no-argument signature on 26.3.
        this.t(MappedClasses.FW, "updateCameraAndRender", "render");
        // LevelRenderer#render: MRenderGlobal asks for the 26.3 parameter list.
        this.t(MappedClasses.zs, "renderLevel", "render");
    }

    protected void members263() {
        // ServerboundUseItemOnPacket became a record.
        this.B(MappedClasses.YB, "blockHit", "hitResult");
        // Post effects were reworked; the spectator effect keeps the old flag.
        this.B(MappedClasses.FW, "useShader", "spectatedEntityEffectActive");
        // blocksMotion() was folded into the legacy solid flag it mostly mirrored.
        this.t(MappedClasses.Vv, "blocksMotion", "isSolid");
        this.B(MappedClasses.Zi, "CLIENT", "PREDICTED");
        this.B(MappedClasses.Zi, "SERVER", "SERVER_ONLY");
        // drawFromBuffers was split; executeDraw is the single indexed draw without the pipeline argument.
        this.f(MappedClasses.zg, "drawFromBuffers", "executeDraw", Void.TYPE,
                MappedClasses.uq, Integer.TYPE, Integer.TYPE, Integer.TYPE,
                MappedClasses.Yz, Integer.TYPE, Integer.TYPE);
    }

    protected void swing263() {
        this.t(MappedClasses.zm, "getSwingProgress", "getSwingAnimation");
    }
}

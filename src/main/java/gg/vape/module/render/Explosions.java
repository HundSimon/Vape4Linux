package gg.vape.module.render;

import gg.vape.event.EventHandler;
import gg.vape.event.impl.EventRender3D;
import gg.vape.mapping.MappedClasses;
import gg.vape.module.Category;
import gg.vape.module.Mod;
import gg.vape.module.render.pearl.PearlEspEnderPearlEntityWrapper;
import gg.vape.utils.render.BufferedRenderPrimitives;
import gg.vape.utils.render.GuiRenderPrimitives;
import gg.vape.utils.render.OpenGlBackendHolder;
import gg.vape.utils.render.RenderUtil;
import gg.vape.utils.render.glu.GluSphere;
import gg.vape.value.BooleanValue;
import gg.vape.wrapper.impl.Minecraft;
import gg.vape.wrapper.impl.RenderManager;
import java.awt.Color;
import org.lwjgl.opengl.GL11;

public class Explosions
extends Mod {
    public final BooleanValue showBlastRing = BooleanValue.create(this, "Blast ring", true, "Shows the blast radius where blocks will be broken");

    private static void drawBufferedSphere(double cx, double cy, double cz, float radius, int slices, int stacks, Color color, boolean wireframe) {
        double dPhi = Math.PI / (double)stacks;
        double dTheta = (Math.PI * 2.0) / (double)slices;
        for (int i = 0; i < stacks; ++i) {
            double phi0 = -Math.PI / 2.0 + (double)i * dPhi;
            double phi1 = phi0 + dPhi;
            double y0 = cy + (double)radius * Math.sin(phi0);
            double y1 = cy + (double)radius * Math.sin(phi1);
            double r0 = (double)radius * Math.cos(phi0);
            double r1 = (double)radius * Math.cos(phi1);
            for (int j = 0; j < slices; ++j) {
                double theta0 = (double)j * dTheta;
                double theta1 = theta0 + dTheta;
                double cos0 = Math.cos(theta0);
                double sin0 = Math.sin(theta0);
                double cos1 = Math.cos(theta1);
                double sin1 = Math.sin(theta1);
                double x00 = cx + r0 * cos0;
                double z00 = cz + r0 * sin0;
                double x01 = cx + r0 * cos1;
                double z01 = cz + r0 * sin1;
                double x11 = cx + r1 * cos1;
                double z11 = cz + r1 * sin1;
                double x10 = cx + r1 * cos0;
                double z10 = cz + r1 * sin0;
                if (wireframe) {
                    BufferedRenderPrimitives.drawLine3D(x00, y0, z00, x01, y0, z01, 1.0f, color);
                    BufferedRenderPrimitives.drawLine3D(x00, y0, z00, x10, y1, z10, 1.0f, color);
                } else {
                    BufferedRenderPrimitives.fillQuad(x00, y0, z00, x01, y0, z01, x11, y1, z11, x10, y1, z10, color);
                }
            }
        }
    }

    @EventHandler
    public void onRender3D(EventRender3D event) {
        double cameraX = RenderManager.getInterpolatedRenderPosX();
        double cameraY = RenderManager.getInterpolatedRenderPosY();
        double cameraZ = RenderManager.getInterpolatedRenderPosZ();
        boolean buffered = GuiRenderPrimitives.d();
        boolean blendEnabled = !buffered && GL11.glIsEnabled(3042);
        double blockDamageRadius = 4.0;
        double entityDamageRadius = 8.0;
        for (Object e : Minecraft.theWorld().z()) {
            if (!MappedClasses.qM.isAssignableFrom(e.getClass())) continue;
            PearlEspEnderPearlEntityWrapper pearl = new PearlEspEnderPearlEntityWrapper(e);
            float partialTicks = event.getTicks();
            double pearlX = pearl.M() + (pearl.z() - pearl.M()) * (double)partialTicks;
            double pearlY = pearl.W() + (pearl.N() - pearl.W()) * (double)partialTicks;
            double pearlZ = pearl.m$src$D$fwnne5() + (pearl.h() - pearl.m$src$D$fwnne5()) * (double)partialTicks;
            float pulseProgress = ((float)(pearl.getAgeTicks() % 5) - partialTicks + 1.0f) / 5.0f;
            float pulseAlpha = pearl.getAgeTicks() / 5 % 2 == 0 ? 1.0f : pulseProgress * pulseProgress;
            int alpha = Math.max(Math.min((int)(255.0f * pulseAlpha), 255), 0);
            if (buffered) {
                double relX = pearlX - cameraX;
                double relY = pearlY - cameraY;
                double relZ = pearlZ - cameraZ;
                if (this.showBlastRing.getEffectiveValue().booleanValue()) {
                    Color ringColor = new Color(255, 255, 0, Math.max(0, Math.min(255, (int)((float)alpha * 0.75f))));
                    Explosions.drawBufferedSphere(relX, relY, relZ, (float)blockDamageRadius, 16, 12, ringColor, true);
                }
                Color fillColor = new Color(255, 0, 0, Math.max(0, Math.min(255, (int)((float)alpha * 0.4f))));
                Explosions.drawBufferedSphere(relX, relY, relZ, (float)entityDamageRadius, 20, 14, fillColor, false);
                continue;
            }
            GluSphere gluSphere;
            RenderUtil.d();
            OpenGlBackendHolder.backend.enableCapability(3042);
            OpenGlBackendHolder.backend.disableCapability(3553);
            GL11.glBlendFunc((int)770, (int)771);
            double distanceToPlayer = Minecraft.thePlayer().i(pearlX, pearlY, pearlZ);
            OpenGlBackendHolder.backend.translate(pearlX - cameraX, pearlY - cameraY, pearlZ - cameraZ);
            if (this.showBlastRing.getEffectiveValue().booleanValue()) {
                OpenGlBackendHolder.backend.setColor(255.0f, 255.0f, 0.0f, (int)((float)alpha * 0.75f));
                gluSphere = new GluSphere();
                gluSphere.setDrawStyle(GluSphere.DRAW_LINE);
                gluSphere.draw((float)blockDamageRadius, 24, 24);
            }
            OpenGlBackendHolder.backend.setColor(255.0f, 0.0f, 0.0f, (int)((float)alpha * 0.4f));
            gluSphere = new GluSphere();
            gluSphere.setDrawStyle(GluSphere.DRAW_FILL);
            gluSphere.setOrientation(distanceToPlayer < entityDamageRadius ? GluSphere.ORIENTATION_INSIDE : GluSphere.ORIENTATION_OUTSIDE);
            gluSphere.draw((float)entityDamageRadius, 32, 32);
            OpenGlBackendHolder.backend.enableCapability(3553);
            OpenGlBackendHolder.backend.disableCapability(3042);
            GL11.glPopMatrix();
        }
        if (blendEnabled) {
            OpenGlBackendHolder.backend.enableCapability(3042);
        }
    }


    public Explosions() {
        super("Explosions", 11534100, Category.RENDER, "Shows the explosion radius of TNT");
        this.addValue(this.showBlastRing);
    }
}


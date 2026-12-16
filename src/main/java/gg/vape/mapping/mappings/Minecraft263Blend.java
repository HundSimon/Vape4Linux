package gg.vape.mapping.mappings;

import gg.vape.Vape;
import gg.vape.mapping.MappedClasses;
import java.lang.reflect.Method;

/**
 * Minecraft 26.3 tracks blending per draw buffer: {@code GlStateManager.BLEND}
 * holds only the blend functions, and the enabled flag lives in
 * {@code BLEND_ENABLE[]}. Going through {@code _enableBlend(int)} and
 * {@code _disableBlend(int)} keeps Minecraft's state cache in step with GL.
 */
public final class Minecraft263Blend {
    private static volatile Method enable;
    private static volatile Method disable;
    private static volatile boolean failed;

    private Minecraft263Blend() {
    }

    public static void setBlend(boolean enabled) {
        if (!resolve()) {
            return;
        }
        try {
            (enabled ? enable : disable).invoke(null, 0);
        }
        catch (ReflectiveOperationException | RuntimeException exception) {
            fail(exception);
        }
    }

    private static boolean resolve() {
        if (enable != null) {
            return true;
        }
        if (failed) {
            return false;
        }
        try {
            Class<?> owner = MappedClasses.K;
            Method on = owner.getDeclaredMethod("_enableBlend", Integer.TYPE);
            Method off = owner.getDeclaredMethod("_disableBlend", Integer.TYPE);
            on.setAccessible(true);
            off.setAccessible(true);
            disable = off;
            enable = on;
            return true;
        }
        catch (ReflectiveOperationException | RuntimeException exception) {
            fail(exception);
            return false;
        }
    }

    private static void fail(Throwable throwable) {
        if (!failed) {
            failed = true;
            Vape.debugLog("26.3 blend state unavailable: " + throwable);
        }
    }
}

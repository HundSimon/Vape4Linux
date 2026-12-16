package gg.vape.mapping;

import java.lang.reflect.Method;

/**
 * Minecraft 26.3's GameRenderer#render() no longer receives the frame's
 * DeltaTracker. Hooks injected into it call {@link #currentDeltaTracker()}
 * to get the same object from Minecraft#getDeltaTracker().
 */
public final class Minecraft263Frame {
    public static final String OWNER = "gg/vape/mapping/Minecraft263Frame";
    public static final String DELTA_TRACKER_EXPRESSION =
            Minecraft263Frame.class.getName() + ".currentDeltaTracker()";
    private static volatile Method getInstance;
    private static volatile Method getDeltaTracker;

    private Minecraft263Frame() {
    }

    public static Object currentDeltaTracker() {
        try {
            if (getDeltaTracker == null) {
                Class<?> minecraft = MappedClasses.uP;
                getInstance = minecraft.getMethod("getInstance");
                getDeltaTracker = minecraft.getMethod("getDeltaTracker");
            }
            Object instance = getInstance.invoke(null);
            return instance == null ? null : getDeltaTracker.invoke(instance);
        }
        catch (ReflectiveOperationException | RuntimeException exception) {
            return null;
        }
    }
}

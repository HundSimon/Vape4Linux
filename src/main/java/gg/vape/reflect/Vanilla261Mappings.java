package gg.vape.reflect;

import java.lang.reflect.Method;

/**
 * Recognizes the unobfuscated Minecraft 26.1 client, including NeoForge, which
 * keeps the official names. Forge 26.1 is identified by its own version field.
 *
 * <p>26.1, 26.1.1 and 26.1.2 share one protocol and one mapping profile, so the
 * release is matched by id prefix instead of an exact world version.
 */
public final class Vanilla261Mappings {
    private static final String MINECRAFT_CLASS =
            "net/minecraft/client/Minecraft";
    private static final String VERSION_ID = "26.1";
    private static final int PROTOCOL_VERSION = 775;

    private Vanilla261Mappings() {
    }

    public static Class<?> resolveClass(String sourceClassName,
                                        ClassLoader... preferredLoaders) {
        return Vanilla262Mappings.resolveClass(
                sourceClassName, preferredLoaders);
    }

    public static boolean isRuntimePresent(ClassLoader... preferredLoaders) {
        return Vanilla262Mappings.isReleaseFamilyPresent(
                VERSION_ID, PROTOCOL_VERSION, preferredLoaders);
    }

    /**
     * True when this is a 26.1 client that has no world yet. Minecraft binds
     * item components while a world loads, and frame initialization waits
     * forever without them. An unreadable client state does not block injection.
     */
    public static boolean isWaitingForWorld(ClassLoader... preferredLoaders) {
        if (!isRuntimePresent(preferredLoaders)) {
            return false;
        }
        Class<?> minecraftClass = resolveClass(MINECRAFT_CLASS, preferredLoaders);
        if (minecraftClass == null) {
            return false;
        }
        try {
            Method getInstance = minecraftClass.getMethod("getInstance");
            Object minecraft = getInstance.invoke(null);
            return minecraft == null
                    || minecraftClass.getField("level").get(minecraft) == null;
        }
        catch (ReflectiveOperationException | RuntimeException unreadable) {
            return false;
        }
    }
}

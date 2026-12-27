package gg.vape.reflect;

/**
 * Recognizes the unobfuscated Minecraft 26.1 client, including NeoForge, which
 * keeps the official names. Forge 26.1 is identified by its own version field.
 *
 * <p>26.1, 26.1.1 and 26.1.2 share one protocol and one mapping profile, so the
 * release is matched by id prefix instead of an exact world version.
 */
public final class Vanilla261Mappings {
    private static final String VERSION_ID = "26.1";
    private static final int PROTOCOL_VERSION = 775;
    private static final int JAVA_VERSION = 25;

    private Vanilla261Mappings() {
    }

    public static Class<?> resolveClass(String sourceClassName,
                                        ClassLoader... preferredLoaders) {
        return Vanilla262Mappings.resolveClass(
                sourceClassName, preferredLoaders);
    }

    public static boolean isRuntimePresent(ClassLoader... preferredLoaders) {
        return Vanilla262Mappings.isReleaseFamilyPresent(
                VERSION_ID, PROTOCOL_VERSION, JAVA_VERSION, preferredLoaders);
    }
}

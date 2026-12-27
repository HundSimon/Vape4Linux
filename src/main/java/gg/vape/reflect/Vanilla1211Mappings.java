package gg.vape.reflect;

/**
 * Recognizes Minecraft 1.21 and 1.21.1 clients that run on the official names,
 * such as NeoForge 21.0 and 21.1. The obfuscated vanilla client is not matched.
 *
 * <p>Both releases share protocol 767 and the 1.21.0 mapping tables. Later
 * 1.21.x releases also start with "1.21." but use a newer protocol.
 */
public final class Vanilla1211Mappings {
    private static final String VERSION_ID = "1.21";
    private static final int PROTOCOL_VERSION = 767;
    private static final int JAVA_VERSION = 21;

    private Vanilla1211Mappings() {
    }

    public static boolean isRuntimePresent(ClassLoader... preferredLoaders) {
        return Vanilla262Mappings.isReleaseFamilyPresent(
                VERSION_ID, PROTOCOL_VERSION, JAVA_VERSION, preferredLoaders);
    }
}

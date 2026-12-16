package gg.vape.reflect;

/** Resolves official names in the unobfuscated Minecraft 26.3 Fabric runtime. */
public final class Fabric263Mappings {
    private static final String FABRIC_LAUNCHER_CLASS =
            "net/fabricmc/loader/impl/launch/FabricLauncherBase";

    private Fabric263Mappings() {
    }

    public static Class<?> resolveClass(String sourceClassName,
                                        ClassLoader... preferredLoaders) {
        return Vanilla263Mappings.resolveClass(
                sourceClassName, preferredLoaders);
    }

    public static boolean isRuntimePresent(ClassLoader... preferredLoaders) {
        return Vanilla263Mappings.isRuntimePresent(preferredLoaders)
                && Vanilla262Mappings.resolveClass(
                        FABRIC_LAUNCHER_CLASS, preferredLoaders) != null;
    }
}

package gg.vape.reflect;

import java.io.BufferedReader;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.HashMap;
import java.util.Map;

/**
 * Resolves official names in the unobfuscated Minecraft 26.3 client.
 *
 * <p>The payload's 26.x code paths are written against 26.2 names. 26.3 moved
 * most of {@code com/mojang/blaze3d} into {@code com/mojang/renderpearl} and
 * renamed a handful of game classes, so a name that no longer exists is
 * retried under its 26.3 name from {@code mappings/vanilla263/class-renames.txt}.
 */
public final class Vanilla263Mappings {
    private static final String RENAMES_RESOURCE =
            "/mappings/vanilla263/class-renames.txt";
    private static volatile Map<String, String> renames;

    private Vanilla263Mappings() {
    }

    public static Class<?> resolveClass(String sourceClassName,
                                        ClassLoader... preferredLoaders) {
        String internalName = Vanilla262Mappings.normalizeInternalName(
                sourceClassName);
        if (internalName == null || internalName.isEmpty()) {
            return null;
        }
        String renamed = renamedClass(internalName);
        for (ClassLoader loader
                : Vanilla262Mappings.candidateLoaders(preferredLoaders)) {
            Class<?> resolved = Vanilla262Mappings.resolveRuntimeClass(
                    internalName, loader);
            if (resolved == null && renamed != null) {
                resolved = Vanilla262Mappings.resolveRuntimeClass(
                        renamed, loader);
            }
            if (resolved != null) {
                return resolved;
            }
        }
        return null;
    }

    public static boolean isRuntimePresent(ClassLoader... preferredLoaders) {
        return Vanilla262Mappings.isRuntimePresent(
                "26.3", 5023, 777, preferredLoaders);
    }

    /** The 26.3 internal name of a 26.2 class, or null when it kept its name. */
    public static String renamedClass(String internalName) {
        return internalName == null ? null : loadRenames().get(internalName);
    }

    private static Map<String, String> loadRenames() {
        Map<String, String> loaded = renames;
        if (loaded != null) {
            return loaded;
        }
        synchronized (Vanilla263Mappings.class) {
            if (renames != null) {
                return renames;
            }
            Map<String, String> table = new HashMap<String, String>();
            try (InputStream stream = Vanilla263Mappings.class
                    .getResourceAsStream(RENAMES_RESOURCE)) {
                if (stream != null) {
                    BufferedReader reader = new BufferedReader(
                            new InputStreamReader(stream,
                                    StandardCharsets.UTF_8));
                    String line;
                    while ((line = reader.readLine()) != null) {
                        line = line.trim();
                        if (line.isEmpty() || line.charAt(0) == '#') {
                            continue;
                        }
                        int split = line.indexOf(' ');
                        if (split > 0) {
                            table.put(line.substring(0, split),
                                    line.substring(split + 1).trim());
                        }
                    }
                }
            }
            catch (Exception ignored) {
                // Fall back to resolving names as written.
            }
            renames = Collections.unmodifiableMap(table);
            return renames;
        }
    }
}

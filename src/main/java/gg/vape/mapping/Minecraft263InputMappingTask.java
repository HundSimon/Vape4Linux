package gg.vape.mapping;

import gg.vape.Vape;
import gg.vape.input.Minecraft263InputHook;
import javassist.CtClass;
import javassist.CtMethod;

/**
 * Routes Minecraft 26.3's SDL-driven keyboard and mouse handlers through
 * {@link Minecraft263InputHook}; returning early swallows the event, the way
 * the GLFW callback wrappers do on older versions.
 */
public class Minecraft263InputMappingTask
extends JavassistMappingTask {
    private static final String HOOK = Minecraft263InputHook.class.getName();
    private final boolean keyboard;

    private Minecraft263InputMappingTask(Class<?> target, boolean keyboard) {
        super(target);
        this.keyboard = keyboard;
    }

    public static Minecraft263InputMappingTask keyboard() {
        return new Minecraft263InputMappingTask(MappedClasses.un, true);
    }

    public static Minecraft263InputMappingTask mouse() {
        return new Minecraft263InputMappingTask(MappedClasses.Ys, false);
    }

    @Override
    public void transform() {
        try {
            CtClass target = this.x();
            if (this.keyboard) {
                insert(target, "keyPress", "(JILnet/minecraft/client/input/KeyEvent;)V",
                        "if (" + HOOK + ".onKey($2, $3.key(), $3.modifiers())) return;");
                insert(target, "charTyped", "(JLnet/minecraft/client/input/CharacterEvent;)V",
                        "if (" + HOOK + ".onChar($2.codepoint())) return;");
            } else {
                insert(target, "onButton", "(JLnet/minecraft/client/input/MouseButtonInfo;I)V",
                        "if (" + HOOK + ".onButton($2.button(), $3, $2.modifiers())) return;");
                insert(target, "onMove", "(JDDDD)V",
                        "if (" + HOOK + ".onMove($2, $3)) return;");
                insert(target, "onScroll", "(JDD)V",
                        "if (" + HOOK + ".onScroll($2, $3)) return;");
            }
        }
        catch (Exception exception) {
            Vape.logThrowable(exception);
        }
    }

    private static void insert(CtClass target, String name, String descriptor, String source) {
        try {
            CtMethod method = target.getMethod(name, descriptor);
            method.insertBefore("{" + source + "}");
        }
        catch (Exception exception) {
            Vape.logThrowable(exception);
        }
    }
}

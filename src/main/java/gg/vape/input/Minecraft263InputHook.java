package gg.vape.input;

/**
 * Minecraft 26.3 replaced GLFW with SDL3, so the GLFW callback wrappers in
 * {@link GlfwWaylandInputHook} have nothing to attach to. Instead the
 * keyboard and mouse handlers call into this class (see
 * Minecraft263InputMappingTask); it translates SDL scancodes, actions and
 * buttons to their GLFW equivalents and feeds {@link PlatformInputBridge}.
 * A {@code true} result swallows the event, as the GLFW wrappers did.
 */
public final class Minecraft263InputHook {
    private static final int SDL_REPEAT = -1;
    private static final int[] SCANCODE_TO_GLFW = new int[256];

    static {
        for (int scancode = 4; scancode <= 29; ++scancode) {
            SCANCODE_TO_GLFW[scancode] = 'A' + (scancode - 4);
        }
        for (int scancode = 30; scancode <= 38; ++scancode) {
            SCANCODE_TO_GLFW[scancode] = '1' + (scancode - 30);
        }
        SCANCODE_TO_GLFW[39] = '0';
        SCANCODE_TO_GLFW[40] = 257; // enter
        SCANCODE_TO_GLFW[41] = 256; // escape
        SCANCODE_TO_GLFW[42] = 259; // backspace
        SCANCODE_TO_GLFW[43] = 258; // tab
        SCANCODE_TO_GLFW[44] = 32;  // space
        SCANCODE_TO_GLFW[45] = 45;  // minus
        SCANCODE_TO_GLFW[46] = 61;  // equal
        SCANCODE_TO_GLFW[47] = 91;  // left bracket
        SCANCODE_TO_GLFW[48] = 93;  // right bracket
        SCANCODE_TO_GLFW[49] = 92;  // backslash
        SCANCODE_TO_GLFW[50] = 92;  // non-US hash, same key position
        SCANCODE_TO_GLFW[51] = 59;  // semicolon
        SCANCODE_TO_GLFW[52] = 39;  // apostrophe
        SCANCODE_TO_GLFW[53] = 96;  // grave accent
        SCANCODE_TO_GLFW[54] = 44;  // comma
        SCANCODE_TO_GLFW[55] = 46;  // period
        SCANCODE_TO_GLFW[56] = 47;  // slash
        SCANCODE_TO_GLFW[57] = 280; // caps lock
        for (int scancode = 58; scancode <= 69; ++scancode) {
            SCANCODE_TO_GLFW[scancode] = 290 + (scancode - 58); // F1-F12
        }
        SCANCODE_TO_GLFW[70] = 283; // print screen
        SCANCODE_TO_GLFW[71] = 281; // scroll lock
        SCANCODE_TO_GLFW[72] = 284; // pause
        SCANCODE_TO_GLFW[73] = 260; // insert
        SCANCODE_TO_GLFW[74] = 268; // home
        SCANCODE_TO_GLFW[75] = 266; // page up
        SCANCODE_TO_GLFW[76] = 261; // delete
        SCANCODE_TO_GLFW[77] = 269; // end
        SCANCODE_TO_GLFW[78] = 267; // page down
        SCANCODE_TO_GLFW[79] = 262; // right
        SCANCODE_TO_GLFW[80] = 263; // left
        SCANCODE_TO_GLFW[81] = 264; // down
        SCANCODE_TO_GLFW[82] = 265; // up
        SCANCODE_TO_GLFW[83] = 282; // num lock
        SCANCODE_TO_GLFW[84] = 331; // keypad divide
        SCANCODE_TO_GLFW[85] = 332; // keypad multiply
        SCANCODE_TO_GLFW[86] = 333; // keypad subtract
        SCANCODE_TO_GLFW[87] = 334; // keypad add
        SCANCODE_TO_GLFW[88] = 335; // keypad enter
        for (int scancode = 89; scancode <= 97; ++scancode) {
            SCANCODE_TO_GLFW[scancode] = 321 + (scancode - 89); // keypad 1-9
        }
        SCANCODE_TO_GLFW[98] = 320;  // keypad 0
        SCANCODE_TO_GLFW[99] = 330;  // keypad decimal
        SCANCODE_TO_GLFW[100] = 162; // non-US backslash (GLFW world 2)
        SCANCODE_TO_GLFW[101] = 348; // menu
        SCANCODE_TO_GLFW[103] = 336; // keypad equal
        for (int scancode = 104; scancode <= 115; ++scancode) {
            SCANCODE_TO_GLFW[scancode] = 302 + (scancode - 104); // F13-F24
        }
        SCANCODE_TO_GLFW[224] = 341; // left control
        SCANCODE_TO_GLFW[225] = 340; // left shift
        SCANCODE_TO_GLFW[226] = 342; // left alt
        SCANCODE_TO_GLFW[227] = 343; // left super
        SCANCODE_TO_GLFW[228] = 345; // right control
        SCANCODE_TO_GLFW[229] = 344; // right shift
        SCANCODE_TO_GLFW[230] = 346; // right alt
        SCANCODE_TO_GLFW[231] = 347; // right super
    }

    private Minecraft263InputHook() {
    }

    /** GLFW key code for an SDL scancode, or -1 (GLFW_KEY_UNKNOWN). */
    public static int glfwKey(int scancode) {
        if (scancode < 0 || scancode >= SCANCODE_TO_GLFW.length) {
            return -1;
        }
        int key = SCANCODE_TO_GLFW[scancode];
        return key == 0 ? -1 : key;
    }

    static int glfwAction(int sdlAction) {
        return sdlAction == SDL_REPEAT ? PlatformInputBridge.REPEAT
                : sdlAction == 0 ? PlatformInputBridge.RELEASE
                : PlatformInputBridge.PRESS;
    }

    static int glfwModifiers(int sdlModifiers) {
        int modifiers = 0;
        if ((sdlModifiers & 0x0003) != 0) modifiers |= 0x01; // shift
        if ((sdlModifiers & 0x00C0) != 0) modifiers |= 0x02; // control
        if ((sdlModifiers & 0x0300) != 0) modifiers |= 0x04; // alt
        if ((sdlModifiers & 0x0C00) != 0) modifiers |= 0x08; // super
        if ((sdlModifiers & 0x2000) != 0) modifiers |= 0x10; // caps lock
        if ((sdlModifiers & 0x1000) != 0) modifiers |= 0x20; // num lock
        return modifiers;
    }

    /** SDL numbers buttons from 1 as left, middle, right; GLFW uses 0 left, 1 right, 2 middle. */
    static int glfwButton(int sdlButton) {
        switch (sdlButton) {
            case 1: return 0;
            case 2: return 2;
            case 3: return 1;
            default: return sdlButton - 1;
        }
    }

    public static boolean onKey(int action, int scancode, int modifiers) {
        try {
            return PlatformInputBridge.onGlfwKey(glfwKey(scancode), scancode,
                    glfwAction(action), glfwModifiers(modifiers));
        }
        catch (Throwable error) {
            return false;
        }
    }

    public static boolean onChar(int codePoint) {
        try {
            return PlatformInputBridge.onCodePoint(codePoint);
        }
        catch (Throwable error) {
            return false;
        }
    }

    public static boolean onButton(int button, int action, int modifiers) {
        try {
            return PlatformInputBridge.onMouseButton(glfwButton(button),
                    glfwAction(action), glfwModifiers(modifiers));
        }
        catch (Throwable error) {
            return false;
        }
    }

    public static boolean onMove(double x, double y) {
        try {
            return PlatformInputBridge.onCursorPosition(x, y);
        }
        catch (Throwable error) {
            return false;
        }
    }

    public static boolean onScroll(double horizontal, double vertical) {
        try {
            return PlatformInputBridge.onScroll(horizontal, vertical);
        }
        catch (Throwable error) {
            return false;
        }
    }
}

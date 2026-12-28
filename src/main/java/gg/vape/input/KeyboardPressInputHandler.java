package gg.vape.input;

import gg.vape.input.InputEventDispatcher;
import gg.vape.input.InputEventHandler;
import gg.vape.input.KeyboardCodeUtil;
import gg.vape.input.KeyboardInputState;
import gg.vape.ui.click.component.GuiKeyTypedDispatcher;
import java.util.HashSet;
import java.util.Set;

public class KeyboardPressInputHandler
implements InputEventHandler {
    private final Set<Integer> navigationKeys = new HashSet<Integer>();


    public KeyboardPressInputHandler() {
        this.navigationKeys.add(8);
        this.navigationKeys.add(9);
        this.navigationKeys.add(13);
        this.navigationKeys.add(46);
        this.navigationKeys.add(37);
        this.navigationKeys.add(39);
        this.navigationKeys.add(36);
        this.navigationKeys.add(35);
    }

    @Override
    public boolean handle(long virtualKey, long keyMetadata) {
        if (this.navigationKeys.contains((int)virtualKey)) {
            // These keys type nothing. Their codes are also printable characters
            // (39 is an apostrophe), so they must not be passed on as text.
            GuiKeyTypedDispatcher.dispatch('\0', (int)virtualKey);
        }
        int keyCode = KeyboardCodeUtil.resolveModifierKey((int)virtualKey, (int)keyMetadata);
        KeyboardInputState keyboardState = InputEventDispatcher.getInstance().getKeyboardState();
        keyboardState.setKeyState(keyCode, true);
        return keyboardState.isCanceled();
    }
}

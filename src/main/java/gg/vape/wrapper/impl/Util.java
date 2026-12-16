package gg.vape.wrapper.impl;

import gg.vape.wrapper.Wrapper;

public class Util
extends Wrapper {
    public static long glfwGetCurrentContext() {
        if (Util.vapeInstance.getMappingsMapperCompat().Rf == null) {
            // 26.3 runs on SDL3; its GL context handle answers the same question.
            return Util.sdlCall("org.lwjgl.sdl.SDLVideo", "SDL_GL_GetCurrentContext");
        }
        return Util.vapeInstance.getMappingsMapperCompat().Rf.glfwGetCurrentContext();
    }

    public Util(Object wrappedObject) {
        super(wrappedObject);
    }

    public static void glfwPollEvents() {
        if (Util.vapeInstance.getMappingsMapperCompat().Rf == null) {
            Util.sdlCall("org.lwjgl.sdl.SDLEvents", "SDL_PumpEvents");
            return;
        }
        Util.vapeInstance.getMappingsMapperCompat().Rf.glfwPollEvents();
    }

    private static long sdlCall(String owner, String method) {
        try {
            Object result = Class.forName(owner).getMethod(method).invoke(null);
            return result instanceof Long ? (Long)result : 0L;
        }
        catch (ReflectiveOperationException | LinkageError exception) {
            return 0L;
        }
    }
}

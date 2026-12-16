package gg.vape.mapping;

import gg.vape.mapping.MappingClassBytecodeResolver;
import java.io.ByteArrayInputStream;
import java.io.DataInputStream;
import javassist.ByteArrayClassPath;
import javassist.ClassPool;
import javassist.CtClass;
import javassist.NotFoundException;
import javassist.bytecode.ClassFile;
import javassist.bytecode.Descriptor;

public class BytecodeClassPool
extends ClassPool {
    private final MappingClassBytecodeResolver W;

    private static Exception a(Exception exception) {
        return exception;
    }

    /*
     * Lunar Client 3.8 serves classes of its named runtime through a loader
     * whose resource stream still uses the lunar obfuscated internal name:
     * a request for net/minecraft/client/DeltaTracker.class returns a class
     * file named "fgf".  Javassist then throws
     * "cannot find net.minecraft.client.DeltaTracker: fgf found in ...".
     * The bytecode from MappingClassBytecodeResolver is the class as the JVM
     * defined it, so its internal name always matches the runtime class name.
     * Detect the mismatch and retry through that resolver instead.
     */
    private static boolean isNameMismatch(Throwable failure) {
        for (; failure != null; failure = failure.getCause()) {
            String message = failure.getMessage();
            if (message != null && message.contains("cannot find ")
                    && message.contains(" found in ")) {
                return true;
            }
        }
        return false;
    }

    @Override
    public CtClass get(String string) throws NotFoundException {
        CtClass ctClass;
        try {
            ctClass = super.get(string);
        }
        catch (NotFoundException notFoundException) {
            if (this.N(string)) {
                return super.get(string);
            }
            throw notFoundException;
        }
        if (string.indexOf('[') >= 0) {
            return ctClass;
        }
        try {
            ctClass.getClassFile2();
            return ctClass;
        }
        catch (RuntimeException mismatch) {
            if (!BytecodeClassPool.isNameMismatch(mismatch)) {
                throw mismatch;
            }
            this.removeCached(string);
            if (!this.N(string)) {
                throw mismatch;
            }
            CtClass resolved = super.get(string);
            resolved.getClassFile2();
            return resolved;
        }
    }

    public BytecodeClassPool(MappingClassBytecodeResolver mappingClassBytecodeResolver) {
        super(true);
        this.W = mappingClassBytecodeResolver;
    }

    @Override
    public CtClass getOrNull(String string) {
        try {
            return this.get(string);
        }
        catch (NotFoundException ignored) {
            return null;
        }
    }

    private boolean N(String string) {
        String className = string;
        if (className.startsWith("[")) {
            className = Descriptor.toClassName(className);
        }
        while (className.endsWith("[]")) {
            className = className.substring(0, className.length() - 2);
        }
        byte[] byArray = this.W.y(className);
        if (byArray != null) {
            if (!BytecodeClassPool.hasClassName(byArray, className)) {
                return false;
            }
            this.insertClassPath(new ByteArrayClassPath(className, byArray));
            return true;
        }
        return false;
    }

    /* Refuse to cache bytecode whose internal name contradicts the lookup. */
    private static boolean hasClassName(byte[] bytecode, String expected) {
        if (bytecode == null || bytecode.length == 0) {
            return false;
        }
        try {
            ClassFile classFile = new ClassFile(
                    new DataInputStream(new ByteArrayInputStream(bytecode)));
            return classFile.getName().equals(expected);
        }
        catch (Exception invalidClassFile) {
            return false;
        }
    }
}

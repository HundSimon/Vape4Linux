package gg.vape.asm.helper;

import org.objectweb.asm.Opcodes;
import org.objectweb.asm.tree.ClassNode;
import org.objectweb.asm.tree.MethodInsnNode;
import org.objectweb.asm.tree.MethodNode;

/** Event argument produced by a no-argument static call, for hooks whose target lacks the value. */
public class StaticCallValue
extends Local {
    private final String owner;
    private final String name;

    public StaticCallValue(String owner, String name, String returnDescriptor) {
        super("");
        this.owner = owner;
        this.name = name;
        this.resolvedDescriptor = returnDescriptor;
    }

    @Override
    public void prepare(ClassNode classNode, MethodNode methodNode) {
        this.loadInstructions.clear();
        this.loadInstructions.add(new MethodInsnNode(Opcodes.INVOKESTATIC, this.owner,
                this.name, "()" + this.resolvedDescriptor, false));
    }
}

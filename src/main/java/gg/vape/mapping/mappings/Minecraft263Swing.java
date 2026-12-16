package gg.vape.mapping.mappings;

import gg.vape.Vape;
import java.lang.reflect.Field;
import java.lang.reflect.Method;

/**
 * Minecraft 26.3 replaced LivingEntity's swing fields with a SwingState object
 * and dropped ServerboundSwingPacket. A swing is now
 * {@code swing(hand, stack.getAttackAnimation(), false)} followed by
 * {@code ServerboundPunchPacket.INSTANCE}, which is what Minecraft#startAttack
 * does. Names here are 26.3 official names, which both the vanilla and
 * Fabric runtimes use.
 */
public final class Minecraft263Swing {
    private static volatile Members members;
    private static volatile boolean failureLogged;

    private Minecraft263Swing() {
    }

    /** Swings the main hand, sending the punch packet when {@code entity} is the local player. */
    public static void swingMainHand(Object entity) {
        Members m = members(entity);
        if (m == null) {
            return;
        }
        try {
            Object stack = m.getItemInHand.invoke(entity, m.mainHand);
            Object animation = stack != null ? m.getAttackAnimation.invoke(stack) : null;
            if (animation == null) {
                animation = m.defaultAnimation;
            }
            m.swing.invoke(entity, m.mainHand, animation, Boolean.FALSE);
            if (m.localPlayer.isInstance(entity)) {
                Object connection = m.connection.get(entity);
                if (connection != null) {
                    m.send.invoke(connection, m.punchPacket);
                }
            }
        }
        catch (ReflectiveOperationException | RuntimeException exception) {
            logOnce(exception);
        }
    }

    public static boolean isSwinging(Object entity) {
        Members m = members(entity);
        if (m == null) {
            return false;
        }
        try {
            return (Boolean)m.isSwinging.invoke(entity);
        }
        catch (ReflectiveOperationException | RuntimeException exception) {
            logOnce(exception);
            return false;
        }
    }

    /** Only clearing is supported: 26.3 has no swing without a description. */
    public static void setSwinging(Object entity, boolean swinging) {
        if (swinging) {
            return;
        }
        Members m = members(entity);
        if (m == null) {
            return;
        }
        try {
            Object state = m.swingState.get(entity);
            if (state != null) {
                m.currentSwing.set(state, null);
            }
        }
        catch (ReflectiveOperationException | RuntimeException exception) {
            logOnce(exception);
        }
    }

    public static int getSwingTicks(Object entity) {
        Members m = members(entity);
        if (m == null) {
            return 0;
        }
        try {
            Object state = m.swingState.get(entity);
            return state != null ? m.ticks.getInt(state) : 0;
        }
        catch (ReflectiveOperationException | RuntimeException exception) {
            logOnce(exception);
            return 0;
        }
    }

    public static void setSwingTicks(Object entity, int ticks) {
        Members m = members(entity);
        if (m == null) {
            return;
        }
        try {
            Object state = m.swingState.get(entity);
            if (state != null) {
                m.ticks.setInt(state, ticks);
            }
        }
        catch (ReflectiveOperationException | RuntimeException exception) {
            logOnce(exception);
        }
    }

    private static Members members(Object entity) {
        Members resolved = members;
        if (resolved != null || entity == null) {
            return resolved;
        }
        synchronized (Minecraft263Swing.class) {
            if (members == null) {
                try {
                    members = new Members(entity.getClass().getClassLoader());
                }
                catch (ReflectiveOperationException | RuntimeException | LinkageError exception) {
                    logOnce(exception);
                    return null;
                }
            }
            return members;
        }
    }

    private static void logOnce(Throwable throwable) {
        if (!failureLogged) {
            failureLogged = true;
            Vape.debugLog("Minecraft 26.3 swing bridge failed: " + throwable);
        }
    }

    private static final class Members {
        final Object mainHand;
        final Object defaultAnimation;
        final Object punchPacket;
        final Class<?> localPlayer;
        final Method swing;
        final Method getItemInHand;
        final Method getAttackAnimation;
        final Method isSwinging;
        final Method send;
        final Field connection;
        final Field swingState;
        final Field currentSwing;
        final Field ticks;

        Members(ClassLoader loader) throws ReflectiveOperationException {
            Class<?> livingEntity = Class.forName("net.minecraft.world.entity.LivingEntity", false, loader);
            Class<?> hand = Class.forName("net.minecraft.world.InteractionHand", false, loader);
            Class<?> swingAnimation = Class.forName("net.minecraft.world.item.component.SwingAnimation", false, loader);
            Class<?> itemStack = Class.forName("net.minecraft.world.item.ItemStack", false, loader);
            Class<?> swingStateClass = Class.forName("net.minecraft.world.entity.LivingEntity$SwingState", false, loader);
            Class<?> punch = Class.forName("net.minecraft.network.protocol.game.ServerboundPunchPacket", false, loader);
            Class<?> packet = Class.forName("net.minecraft.network.protocol.Packet", false, loader);
            this.localPlayer = Class.forName("net.minecraft.client.player.LocalPlayer", false, loader);
            Class<?> listener = Class.forName("net.minecraft.client.multiplayer.ClientPacketListener", false, loader);

            this.mainHand = hand.getField("MAIN_HAND").get(null);
            this.defaultAnimation = swingAnimation.getField("DEFAULT").get(null);
            this.punchPacket = punch.getField("INSTANCE").get(null);
            this.swing = livingEntity.getMethod("swing", hand, swingAnimation, Boolean.TYPE);
            this.getItemInHand = livingEntity.getMethod("getItemInHand", hand);
            this.getAttackAnimation = itemStack.getMethod("getAttackAnimation");
            this.isSwinging = livingEntity.getMethod("isSwinging");
            this.send = listener.getMethod("send", packet);
            this.send.setAccessible(true);
            this.connection = this.localPlayer.getField("connection");
            this.swingState = accessible(livingEntity.getDeclaredField("swingState"));
            this.currentSwing = accessible(swingStateClass.getDeclaredField("currentSwing"));
            this.ticks = accessible(swingStateClass.getDeclaredField("ticks"));
        }

        private static Field accessible(Field field) {
            field.setAccessible(true);
            return field;
        }
    }
}

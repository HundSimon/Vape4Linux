package gg.vape.wrapper.impl;

import gg.vape.wrapper.Wrapper;
import java.util.List;
import java.util.function.Consumer;

public class LevelEntityGetter
extends Wrapper {
    private final World fallbackWorld;

    public LevelEntityGetter(Object wrappedObject) {
        super(wrappedObject);
        this.fallbackWorld = null;
    }

    private LevelEntityGetter(World fallbackWorld) {
        super(null);
        this.fallbackWorld = fallbackWorld;
    }

    public static LevelEntityGetter fromWorld(World world) {
        return new LevelEntityGetter(world);
    }

    public void forEachEntityInBounds(AxisAlignedBB boundingBox, Consumer consumer) {
        if (this.fallbackWorld != null) {
            List entities = this.fallbackWorld.z();
            if (entities == null) {
                return;
            }
            for (Object entityObject : entities) {
                if (entityObject == null) continue;
                Entity entity = new Entity(entityObject);
                AxisAlignedBB entityBounds = entity.R$src$Lgg_vape_wrapper_impl_AxisAlignedBB_$r19dfl();
                if (entityBounds.isNotNull() && entityBounds.intersects(boundingBox)) {
                    consumer.accept(entityObject);
                }
            }
            return;
        }
        LevelEntityGetter.vapeInstance.getMappingsMapperCompat().levelEntityGetter.forEachEntityInBounds(this.I, boundingBox.getObject(), consumer);
    }
}

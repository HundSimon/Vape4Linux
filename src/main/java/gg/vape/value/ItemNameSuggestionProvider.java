package gg.vape.value;

import gg.vape.Vape;
import gg.vape.mapping.ItemMappingEntry;
import gg.vape.mapping.MappedClasses;
import gg.vape.utils.ItemStackScoreUtil;
import gg.vape.wrapper.impl.Item;
import gg.vape.wrapper.impl.ItemStack;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import org.jetbrains.annotations.UnmodifiableView;

public class ItemNameSuggestionProvider
extends AbstractListValueSuggestionProvider {
    private final boolean blocksOnly;
    private List<String> cachedNames;

    public ItemNameSuggestionProvider() {
        this(false);
    }

    public ItemNameSuggestionProvider(boolean blocksOnly) {
        this.blocksOnly = blocksOnly;
    }

    @Override
    public @UnmodifiableView List<String> getValues() {
        if (this.cachedNames == null) {
            this.cachedNames = this.collectNames();
        }
        return this.cachedNames;
    }

    private List<String> collectNames() {
        Set<String> names = new LinkedHashSet<String>();
        for (ItemStack itemStack : ItemStackScoreUtil.S()) {
            if (itemStack == null || itemStack.isNull()) continue;
            Item item = itemStack.getItem();
            if (item == null || item.isNull() || this.blocksOnly && !item.isInstance(MappedClasses.Vw)) continue;
            String displayName = itemStack.x();
            if (displayName != null && !displayName.trim().isEmpty()) {
                names.add(displayName);
            }
            ItemMappingEntry mappingEntry = Vape.INSTANCE.getItemStackResolver().resolve(itemStack);
            if (mappingEntry == null || mappingEntry.getModernId() == null) continue;
            String modernId = mappingEntry.getModernId();
            names.add(modernId);
            int namespaceSeparator = modernId.indexOf(':');
            String path = namespaceSeparator >= 0 ? modernId.substring(namespaceSeparator + 1) : modernId;
            names.add(path);
            names.add(path.replace('_', ' '));
        }
        return new ArrayList<String>(names);
    }
}

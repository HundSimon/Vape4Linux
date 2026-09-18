package gg.vape.value;

import gg.vape.Vape;
import gg.vape.module.Mod;
import gg.vape.module.render.hud.HudModule;
import java.util.ArrayList;
import java.util.List;
import org.jetbrains.annotations.UnmodifiableView;

public class HudModuleNameSuggestionProvider
extends AbstractListValueSuggestionProvider {
    @Override
    public @UnmodifiableView List<String> getValues() {
        ArrayList<String> moduleNames = new ArrayList<String>();
        for (Mod module : Vape.INSTANCE.getModManager().getActiveModuleList()) {
            if (!(module instanceof HudModule)) continue;
            moduleNames.add(module.getName());
        }
        return moduleNames;
    }
}

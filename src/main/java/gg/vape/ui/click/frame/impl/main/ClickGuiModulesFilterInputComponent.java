package gg.vape.ui.click.frame.impl.main;

import gg.vape.ui.click.component.LabeledTextInputComponent;
import gg.vape.ui.click.frame.impl.main.ClickGuiModulesPage;
import gg.vape.value.HudModuleNameSuggestionProvider;

public class ClickGuiModulesFilterInputComponent
extends LabeledTextInputComponent {
    final ClickGuiModulesPage J7;

    public ClickGuiModulesFilterInputComponent(ClickGuiModulesPage clickGuiModulesPage, String string) {
        super(string);
        this.J7 = clickGuiModulesPage;
        this.setSuggestionProvider(new HudModuleNameSuggestionProvider());
    }

    @Override
    public void setText(String text) {
        super.setText(text);
        ClickGuiModulesPage.setLegitSearchQuery(this.J7, text);
        ClickGuiModulesPage.rebuildModuleCards(this.J7, ClickGuiModulesPage.getLegitContent(this.J7), true);
    }
}

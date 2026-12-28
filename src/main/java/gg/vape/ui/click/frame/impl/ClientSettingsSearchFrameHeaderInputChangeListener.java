package gg.vape.ui.click.frame.impl;

import gg.vape.module.none.ClientSettings;
import gg.vape.ui.click.component.GuiKeyTypedListener;
import gg.vape.ui.click.frame.impl.ClientSettingsSearchFrame;
import gg.vape.ui.click.frame.impl.ClientSettingsSearchFrameHeader;

public class ClientSettingsSearchFrameHeaderInputChangeListener
implements GuiKeyTypedListener {
    final ClientSettingsSearchFrameHeader W;
    final ClientSettingsSearchFrame y;
    private String previousText = "";


    @Override
    public void onKeyTyped(char c, int n) {
        String text = ClientSettingsSearchFrameHeader.j(this.W).getText();
        if (!text.equals(this.previousText)) {
            this.previousText = text;
            this.y.rebuildContent();
            ClientSettings.activeTooltips = null;
        }
    }

    public ClientSettingsSearchFrameHeaderInputChangeListener(ClientSettingsSearchFrameHeader clientSettingsSearchFrameHeader, ClientSettingsSearchFrame clientSettingsSearchFrame) {
        this.W = clientSettingsSearchFrameHeader;
        this.y = clientSettingsSearchFrame;
    }
}

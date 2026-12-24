package states;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;

final class WalletScreen extends Screen {
    private static final int PAPER = 0xfff5efdd, SOFT = 0xffa4c1ce, MINT = 0xff66e0c3, GOLD = 0xffffc472;
    private SovereignStates.Statement previous;
    private int age;

    WalletScreen() {
        super(Component.translatable("wallet.title"));
    }

    private String tr(String key) {
        return Component.translatable("wallet." + key).getString();
    }

    @Override public boolean isPauseScreen() { return false; }

    @Override protected void init() {
        if (minecraft.player == null) return;
        previous = SovereignStates.statement(minecraft.player.getStringUUID());
        age = 0;
        minecraft.player.connection.sendCommand("sovereign money statement");
    }

    @Override public void tick() {
        if (++age == 80) init();
    }

    private void label(GuiGraphics g, String text, int x, int y, int color) {
        g.drawString(font, text, x, y, color, false);
    }

    private void right(GuiGraphics g, String text, int x, int y, int color) {
        label(g, text, x - font.width(text), y, color);
    }

    @Override public void render(GuiGraphics g, int mx, int my, float partial) {
        if (minecraft.player == null) { onClose(); return; }
        var view = SovereignStates.statement(minecraft.player.getStringUUID());
        g.fill(0, 0, width, height, 0xb5091420);
        int w = Math.min(380, width - 16), x = (width - w) / 2, y = (height - 216) / 2;
        g.fill(x, y, x + w, y + 216, 0xff112431);
        g.fill(x, y, x + w, y + 28, 0xff1d3946);
        g.fill(x, y, x + 3, y + 28, MINT);
        label(g, title.getString(), x + 12, y + 10, PAPER);
        if (view == null || view == previous && age > 40) {
            label(g, tr(age > 40 ? "offline" : "waiting"), x + 12, y + 44, SOFT);
            return;
        }
        right(g, tr("tick") + " " + view.tick(), x + w - 12, y + 10, SOFT);
        var wallet = view.wallet();
        long[] amounts = {wallet.getAvailable(), wallet.getReserved(), wallet.getTotal()};
        String[] keys = {"available", "reserved", "total"};
        for (int i = 0; i < 3; i++) {
            int left = x + 12 + i * (w - 16) / 3;
            label(g, tr(keys[i]), left, y + 39, SOFT);
            String amount = Long.toUnsignedString(amounts[i]);
            float scale = Math.min(1.25f, (w - 36) / (3f * font.width(amount)));
            g.pose().pushPose();
            g.pose().translate(left, y + 52, 0);
            g.pose().scale(scale, scale, 1);
            label(g, amount, 0, 0, i == 0 ? MINT : i == 1 ? GOLD : PAPER);
            g.pose().popPose();
        }
        g.fill(x + 12, y + 72, x + w - 12, y + 73, 0xff35505d);
        label(g, tr("recent"), x + 12, y + 82, SOFT);
        right(g, tr("amount"), x + w - 12, y + 82, SOFT);
        int row = 0;
        for (var entry : wallet.getRecentList()) {
            int top = y + 96 + row * 17;
            if (row++ % 2 == 0) g.fill(x + 6, top, x + w - 6, top + 17, 0xff1a3342);
            label(g, "#" + entry.getId(), x + 12, top + 5, SOFT);
            label(g, tr(entry.getCategory()), x + 68, top + 5, PAPER);
            right(g, (entry.getIncoming() ? "+" : "-") + Long.toUnsignedString(entry.getAmount()),
                x + w - 12, top + 5, entry.getIncoming() ? MINT : GOLD);
        }
        if (row == 0) label(g, tr("empty"), x + 12, y + 105, SOFT);
        label(g, tr("window"), x + 12, y + 202, SOFT);
    }
}

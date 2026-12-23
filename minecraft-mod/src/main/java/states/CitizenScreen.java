package states;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import states.wire.Sovereign.Profile;

final class CitizenScreen extends Screen {
    private static final int PAPER = 0xfff5efdd, GOLD = 0xffffc472, TEAL = 0xff63dec6, SOFT = 0xff99b4c3;
    private final String uuid;
    CitizenScreen(String uuid) {
        super(Component.translatable("citizen.title"));
        this.uuid = uuid;
    }
    static String tr(String key) {
        return Component.translatable("citizen." + key).getString();
    }
    @Override
    public boolean isPauseScreen() {
        return false;
    }
    private void text(GuiGraphics g, String value, int x, int y, int color) {
        g.drawString(font, font.plainSubstrByWidth(value, 143), x, y, color, false);
    }
    private void meter(GuiGraphics g, String name, int x, int y, int value, boolean axis) {
        text(g, name, x, y, SOFT);
        int color = axis ? GOLD : value < 35 ? 0xffef8269 : TEAL;
        text(g, Integer.toString(value), x + 118, y, color);
        g.fill(x, y + 10, x + 137, y + 13, 0xff293f50);
        int start = axis ? 68 : 0, end = axis ? 68 + value * 68 / 100 : value * 137 / 100;
        g.fill(x + Math.min(start, end), y + 10, x + Math.max(start, end), y + 13, color);
        if (axis)
            g.fill(x + 68, y + 9, x + 69, y + 14, PAPER);
    }
    @Override
    public void render(GuiGraphics g, int mx, int my, float partial) {
        var pop = SovereignStates.population();
        if (pop == null || minecraft.player == null) {
            onClose();
            return;
        }
        Profile p = pop.cards.get(uuid);
        g.fill(0, 0, width, height, 0xb5091420);
        int x = width / 2 - 156, y = height / 2 - 115;
        g.fill(x, y, x + 312, y + 230, 0xff112431);
        g.fill(x, y, x + 312, y + 33, 0xff1d3946);
        g.fill(x, y, x + 3, y + 33, TEAL);
        x += 10;
        if (!SovereignStates.ready() || p == null) {
            text(g, tr("loading"), x, y + 12, PAPER);
            return;
        }
        text(g, p.getName() + "  #" + p.getId(), x, y + 6, GOLD);
        text(g, tr(p.getJob()) + "   /   " + tr("years") + " " + p.getAge(), x, y + 19, PAPER);
        int b = x + 154;
        text(g, tr("title") + "    LOD " + p.getLod(), b, y + 6, TEAL);
        text(g, tr("task") + "   " + tr(p.getGoal()), b, y + 19, PAPER);
        text(g, tr("state") + "   " + (p.getNation().isEmpty() ? "—" : p.getNation()), x, y + 43, PAPER);
        text(g, tr("town") + "   " + (p.getTown().isEmpty() ? "—" : p.getTown()), x, y + 57, PAPER);
        text(g, tr("school") + "   " + p.getEducation(), b, y + 43, PAPER);
        text(g, tr("skills"), b, y + 57, TEAL);
        text(g, tr("needs"), x, y + 78, TEAL);
        for (int i = 0; i < 7; i++) meter(g, tr("n" + i), x, y + 93 + i * 18, p.getNeeds(i), false);
        for (int i = 0; i < 4; i++) meter(g, tr("s" + i), b, y + 69 + i * 17, p.getSkills(i), false);
        text(g, tr("politics"), b, y + 140, GOLD);
        for (int i = 0; i < 4; i++) meter(g, tr("a" + i), b, y + 153 + i * 17, p.getAxes(i), true);
    }
}

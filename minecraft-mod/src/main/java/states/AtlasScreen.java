package states;

import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Player;
import states.wire.Sovereign.Tile;

public final class AtlasScreen extends Screen {
    private static final int PAPER = 0xffeef3de, GOLD = 0xffffce72, SEA = 0xff68ddd0, INK = 0xff101f2a,
                             MUTED = 0xff94b3bc;
    private final String dim;
    private double cx, cz;
    private int sx, sz, mode;
    private int scale = 16;
    private boolean dragged;

    AtlasScreen(Player player) {
        super(Component.literal("Sovereign States"));
        dim = player.level().dimension().location().toString();
        cx = player.getX() / 16;
        cz = player.getZ() / 16;
        sx = (int) Math.floor(cx);
        sz = (int) Math.floor(cz);
    }

    private int mapWidth() {
        return width - Math.min(154, width * 2 / 5);
    }
    private int px(double x) {
        return (int) Math.floor((x - cx) * scale + mapWidth() / 2);
    }
    private int pz(double z) {
        return (int) Math.floor((z - cz) * scale + height / 2);
    }
    private int chunkX(double x) {
        return (int) Math.floor(cx + (x - mapWidth() / 2) / scale);
    }
    private int chunkZ(double z) {
        return (int) Math.floor(cz + (z - height / 2) / scale);
    }
    private Tile at(int x, int z) {
        return SovereignStates.tile(dim, x, z);
    }
    private String tr(String key) {
        return Component.translatable("atlas." + key).getString();
    }
    private void label(GuiGraphics g, String text, int x, int y, int color) {
        g.drawString(font, font.plainSubstrByWidth(text, Math.max(1, width - x - 5)), x, y, color, false);
    }

    @Override
    public Component getTitle() {
        var t = at(sx, sz);
        return Component.literal(tr("mode" + mode) + " " + scale + " " + sx + "," + sz
            + (t == null ? "" : " " + t.getName() + " " + t.getState()));
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }
    @Override
    public boolean mouseScrolled(double x, double y, double horizontal, double vertical) {
        if (x >= mapWidth() || vertical == 0)
            return false;
        int next = Math.clamp(scale + (vertical > 0 ? 4 : -4), 4, 56);
        cx += (x - mapWidth() / 2) * (1.0 / scale - 1.0 / next);
        cz += (y - height / 2) * (1.0 / scale - 1.0 / next);
        scale = next;
        return true;
    }
    @Override
    public boolean mouseClicked(double x, double y, int button) {
        dragged = false;
        if (button != 0)
            return false;
        if (x < mapWidth() && y < 24)
            mode = Math.min(3, (int) x * 4 / mapWidth());
        return true;
    }
    @Override
    public boolean mouseDragged(double x, double y, int button, double dx, double dy) {
        if (button != 0 || x >= mapWidth())
            return false;
        dragged = true;
        cx -= dx / scale;
        cz -= dy / scale;
        return true;
    }
    @Override
    public boolean mouseReleased(double x, double y, int button) {
        if (!dragged && button == 0 && x < mapWidth() && y >= 24 && y < height - 18) {
            sx = chunkX(x);
            sz = chunkZ(y);
        }
        return true;
    }

    private static final int[] REGIONS = {0xb37c45, 0x378987, 0x87649c, 0x6977ae};

    private int tint(Tile t) {
        if (t.getTerrain() == 2)
            return 0xff255374;
        if (t.getDisputed())
            return 0xffa55a54;
        int base = t.getCountry() == 0 ? 0x42635e : switch (mode) {
            case 1 ->
                switch (t.getIdeology()) {
                    case "Local" -> 0x659759;
                    case "Union" -> 0xb36355;
                    default -> 0x836aad;
                };
            case 3 -> t.getTown() != 0 ? 0xd28255 : 0x378987;
            case 2 -> REGIONS[(int) (t.getRegion() % 4)];
            default -> t.getColor();
        };
        int shade = Math.clamp(t.getHeight() - 64, -16, 32);
        return 0xff000000 | ((base & 0xfefefe) >> 1) + (0x252525 + shade * 0x010101);
    }
    private boolean border(Tile t, int x, int z) {
        var other = at(x, z);
        return other == null || other.getCountry() != t.getCountry()
            || mode == 2 && t.getMunicipality() != other.getMunicipality();
    }
    @Override
    public void removed() {
        var pop = SovereignStates.population();
        if (pop != null)
            pop.selected = 0;
    }
    @Override
    public void render(GuiGraphics g, int mx, int my, float partial) {
        var player = minecraft.player;
        if (player == null || !dim.equals(player.level().dimension().location().toString())) {
            onClose();
            return;
        }
        int w = mapWidth(), h = height;
        g.fill(0, 0, width, h, INK);
        g.enableScissor(0, 24, w, h - 18);
        for (int pass = 0; pass < 2; pass++) {
            for (int x = chunkX(0); x <= chunkX(w); x++)
                for (int z = chunkZ(24); z <= chunkZ(h - 18); z++) {
                    int a = px(x), b = pz(z), r = a + scale, f = b + scale;
                    var t = at(x, z);
                    if (pass == 0) {
                        if (t == null) {
                            if (x % 4 == 0 && z % 4 == 0) {
                                g.fill(a - 2, b, a + 3, b + 1, 0xff304351);
                                g.fill(a, b - 2, a + 1, b + 3, 0xff304351);
                            }
                            continue;
                        }
                        g.fill(a, b, r, f, tint(t));
                        g.renderOutline(a, b, scale, scale, 0x12091521);
                        int edge = t.getCountry() == 0 ? MUTED : GOLD;
                        if (border(t, x - 1, z))
                            g.fill(a, b, a + 1, f, edge);
                        if (border(t, x + 1, z))
                            g.fill(r - 1, b, r, f, edge);
                        if (border(t, x, z - 1))
                            g.fill(a, b, r, b + 1, edge);
                        if (border(t, x, z + 1))
                            g.fill(a, f - 1, r, f, edge);
                    } else if (t != null && t.getTown() != 0) {
                        int u = a + scale / 2, v = b + scale / 2;
                        boolean star = t.getTown() == t.getCapital();
                        int color = star ? GOLD : PAPER;
                        g.fill(u - 4, v - 4, u + 5, v + 5, INK);
                        g.fill(u - 2, v - 2, u + 3, v + 3, color);
                        if (star)
                            g.renderOutline(u - 6, v - 6, 13, 13, color);
                        if (scale >= 12) {
                            String name = font.plainSubstrByWidth(t.getName(), 100);
                            int left = u - font.width(name) / 2;
                            g.fill(left - 4, v - 22, left + font.width(name) + 4, v - 10, 0xe0122028);
                            label(g, name, left, v - 20, color);
                        }
                    }
                }
        }
        g.renderOutline(px(sx), pz(sz), scale, scale, PAPER);
        int u = px(player.getX() / 16), v = pz(player.getZ() / 16);
        for (int i = 0; i < 5; i++) g.fill(u - i, v - 5 + i * 2, u + i + 1, v - 3 + i * 2, SEA);
        g.disableScissor();
        for (int i = 0; i < 4; i++) {
            int left = i * w / 4, right = (i + 1) * w / 4;
            g.fill(left, 0, right, 24, i == mode ? 0xff264453 : INK);
            if (i == mode)
                g.fill(left, 22, right, 24, SEA);
            String name = font.plainSubstrByWidth(tr("mode" + i), right - left - 4);
            label(g, name, (left + right - font.width(name)) / 2, 8, i == mode ? PAPER : MUTED);
        }
        label(g, "N ↑   /   " + scale + " px   •   16 m", 7, h - 12, MUTED);
        g.fill(w, 0, width, h, 0xff182e39);
        g.fill(w, 0, w + 1, h, 0xff37505b);
        int a = w + 9;
        label(g, "SOVEREIGN  /  03", a, 8, GOLD);
        label(g, dim, a, 28, MUTED);
        label(g, "X " + sx + "   Z " + sz, a, 41, PAPER);
        var t = at(sx, sz);
        g.fill(a, 56, width - 8, 57, 0xff45616b);
        var pop = SovereignStates.population();
        if (pop != null)
            pop.selected = mode == 3 && t != null ? t.getMunicipality() : 0;
        if (mode == 3 && t != null && pop != null) {
            var c = pop.census;
            if (c == null || c.getDistrict() != t.getMunicipality())
                label(g, "—", a, 66, MUTED);
            else {
                label(g, CitizenScreen.tr("town") + "   " + c.getResidents(), a, 66, GOLD);
                label(g, tr("population") + "   " + c.getCountry(), a, 79, PAPER);
                label(g, "LOD 0/1   " + (c.getResidents() - c.getVirtual()), a, 92, SEA);
                label(g, "LOD 2      " + c.getVirtual(), a, 105, SEA);
                label(g, CitizenScreen.tr("school") + "   " + c.getEducated(), a, 118, PAPER);
                int y = 134;
                for (var entry : new java.util.TreeMap<>(c.getJobsMap()).entrySet()) {
                    if (y >= h - 50)
                        break;
                    label(g, CitizenScreen.tr(entry.getKey()) + "   " + entry.getValue(), a, y, MUTED);
                    y += 11;
                }
            }
        } else if (t == null)
            label(g, tr(SovereignStates.ready() ? "unknown" : "offline"), a, 66, MUTED);
        else {
            label(g,
                t.getDisputed()           ? tr("dispute")
                    : t.getCountry() == 0 ? tr("free")
                                          : t.getState() + " #" + t.getCountry(),
                a, 66, GOLD);
            if (t.getCountry() != 0) {
                label(g, tr(t.getPolity()), a, 80, PAPER);
                label(g, tr("idea") + "  " + t.getIdeology(), a, 94, PAPER);
                label(g, tr("capital") + "  " + t.getSeat(), a, 108, PAPER);
            }
            label(g, tr("region") + "  " + t.getRegion(), a, 127, MUTED);
            label(g, tr("district") + "  " + t.getMunicipality(), a, 140, MUTED);
            if (t.getTown() != 0) {
                label(g, t.getName() + " #" + t.getTown(), a, 158, SEA);
                label(g, t.getBlockX() + " / " + t.getBlockZ(), a, 172, PAPER);
            }
        }
        label(g, "▲  " + tr("you"), a, h - 42, SEA);
        label(g, "□  " + tr("capital"), a, h - 29, GOLD);
        label(g, "ESC   /   " + tr("close"), a, h - 13, MUTED);
    }
}

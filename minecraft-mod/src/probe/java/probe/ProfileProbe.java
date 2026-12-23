package probe;

import com.mojang.logging.LogUtils;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.CompletableFuture;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.AccessibilityOnboardingScreen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.world.Difficulty;
import net.minecraft.world.level.*;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.levelgen.WorldOptions;
import net.minecraft.world.level.levelgen.presets.WorldPresets;
import net.neoforged.fml.ModList;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.client.event.ClientTickEvent;
import net.neoforged.neoforge.common.NeoForge;

@Mod("profile_probe")
public final class ProfileProbe {
    private static final String NAME = "Dev Flat";
    private int phase;
    private final Society society = Files.exists(Path.of(".society")) ? new Society() : null;
    private final LoadProbe load = Files.exists(Path.of(".npc-load")) ? new LoadProbe() : null;
    private final boolean map = Files.exists(Path.of(".map-test"));
    private int step, action;
    private final boolean terrain = Files.exists(Path.of(".terrain"));
    private int travel;
    private void terrainTest(Minecraft c) {
        long left = (deadline - System.nanoTime()) / 1000000;
        var s = c.getSingleplayerServer();
        if (travel == 0 && left < 28000 || travel == 1 && left < 14000) {
            boolean away = travel++ == 0;
            s.execute(() -> {
                var player = s.getPlayerList().getPlayers().getFirst();
                var v = away ? village.offset(768, 0, 768) : village;
                player.teleportTo(v.getX() + 6.5, 125, v.getZ() + 6.5);
                LogUtils.getLogger().info("TRAVEL away={}", away);
            });
        }
    }

    private void snapshot(Minecraft c, String name) {
        net.minecraft.client.Screenshot.grab(c.gameDirectory, name + ".png", c.getMainRenderTarget(),
            msg -> LogUtils.getLogger().info("PORTRAIT {}", msg.getString()));
    }
    private BlockPos village;

    private void exercise(Minecraft client) {
        long left = (deadline - System.nanoTime()) / 1000000;
        var server = client.getSingleplayerServer();
        if (phase == 2 && step == 0 && travel == 0 && left < 34000) {
            travel++;
            client.player.connection.sendCommand("citizen");
        } else if (phase == 2 && step == 0 && travel == 1 && left < 31400) {
            if (client.screen == null || !client.screen.getClass().getName().equals("states.CitizenScreen"))
                throw new IllegalStateException("Citizen screen missing");
            snapshot(client, "citizen");
            travel++;
        } else if (phase == 2 && step == 0 && travel == 2 && left < 29900) {
            client.setScreen(null);
            travel++;
        } else if (phase == 2 && step == 0 && left < 23500) {
            step++;
            server.execute(() -> {
                var player = server.getPlayerList().getPlayers().getFirst();
                server.getCommands().performPrefixedCommand(
                    player.createCommandSourceStack(), "sovereign found Civic federal 338CD4 North Coast");
            });
        } else if (step == 1 && action < 3 && left < 19000 - action * 2800) {
            int move = action++;
            server.execute(() -> {
                var player = server.getPlayerList().getPlayers().getFirst();
                if (move == 0)
                    player.teleportTo(village.getX() + 104.5, -59, village.getZ() + 8.5);
                if (move == 2)
                    player.teleportTo(village.getX() + 39.5, -59, village.getZ() + 24.5);
                if (move == 2) {
                    server.getCommands().performPrefixedCommand(
                        player.createCommandSourceStack(), "sovereign apply 2");
                    server.getCommands().performPrefixedCommand(player.createCommandSourceStack(),
                        "sovereign admit 2 " + player.getGameProfile().getName());
                }
                server.getCommands().performPrefixedCommand(player.createCommandSourceStack(), switch (move) {
                    case 0 -> "sovereign settle East Haven";
                    case 1 -> "sovereign join 2";
                    default -> "sovereign here";
                });
            });
        } else if ((step == 1 && left < 10300 || step == 6 && phase == 4 && left < 4500)) {
            step++;
            client.player.connection.sendCommand("atlas");
        } else if ((step == 2 || step == 7) && left < (phase == 2 ? 8500 : 2800)) {
            var screen = client.screen;
            if (screen == null || !screen.getClass().getName().equals("states.AtlasScreen"))
                throw new IllegalStateException("Missing map " + screen);
            int x = (screen.width - Math.min(154, screen.width * 2 / 5)) / 2, y = screen.height / 2;
            screen.mouseScrolled(x, y, 0, 1);
            screen.mouseClicked(x - 40, y - 20, 0);
            screen.mouseReleased(x - 40, y - 20, 0);
            if (!screen.getTitle().getString().contains("20 9,11 Village 1 North Coast"))
                throw new IllegalStateException("Selection mismatch " + screen.getTitle());
            screen.mouseClicked(x, y, 0);
            screen.mouseDragged(x - 14, y + 12, 0, -14, 12);
            screen.mouseReleased(x - 14, y + 12, 0);
            step++;
        } else if ((step == 3 && left < 7000 || step == 4 && left < 4900 || step == 5 && left < 2800
                       || step == 8 && left < 1400)) {
            var screen = client.screen;
            String mode = switch (step) {
                case 4 -> "atlas.mode1";
                case 5 -> "atlas.mode2";
                default -> "atlas.mode0";
            };
            if (!screen.getTitle().getString().startsWith(net.minecraft.network.chat.Component.translatable(mode).getString()))
                throw new IllegalStateException(mode);
            LogUtils.getLogger().info("MAPTEST shot={} fps={}", step, client.getFps());
            net.minecraft.client.Screenshot.grab(client.gameDirectory, "atlas-" + step + ".png",
                client.getMainRenderTarget(),
                msg -> LogUtils.getLogger().info("MAPTEST {}", msg.getString()));
            if (step == 3 || step == 4 || step == 5) {
                int x = (screen.width - Math.min(154, screen.width * 2 / 5))
                    * (step == 3        ? 3
                            : step == 4 ? 5
                                        : 7)
                    / 8;
                screen.mouseClicked(x, 9, 0);
                screen.mouseReleased(x, 9, 0);
            }
            step++;
        } else if (phase == 2 && step == 6 && left < 1300 && travel == 3) {
            snapshot(client, "demography");
            travel++;
        }
    }
    private final boolean testPause = Files.exists(Path.of(".pause-test"));
    private int pauseStage;
    private long deadline;
    private CompletableFuture<Void> check;

    public ProfileProbe() {
        NeoForge.EVENT_BUS.addListener(this::tick);
        if (load != null)
            NeoForge.EVENT_BUS.addListener(load::tick);
        if (society != null) {
            System.setProperty("sovereign.yearTicks", "50");
            System.setProperty("sovereign.schoolTicks", "40");
            NeoForge.EVENT_BUS.addListener(society::run);
        }
    }

    private void tick(ClientTickEvent.Post event) {
        Minecraft client = Minecraft.getInstance();
        if (terrain && phase == 2 && check.isDone()) {
            check.join();
            terrainTest(client);
        }
        if (map && (phase == 2 || phase == 4) && check.isDone()) {
            check.join();
            exercise(client);
        }
        if (phase == 2 && testPause && pauseStage < 4) {
            long left = deadline - System.nanoTime();
            if (pauseStage == 0 && left < 10_000_000_000L) {
                pauseStage++;
                client.pauseGame(false);
            } else if (pauseStage == 1 && left < 8_000_000_000L || pauseStage == 2 && left < 7_000_000_000L) {
                if (!client.isPaused())
                    throw new IllegalStateException("Expected pause");
                pauseStage++;
                var server = client.getSingleplayerServer();
                server.execute(()
                                   -> server.getCommands().performPrefixedCommand(
                                       server.createCommandSourceStack(), "sovereign status"));
            } else if (pauseStage == 3 && left < 6_000_000_000L) {
                pauseStage++;
                client.setScreen(null);
            }
            return;
        }
        if (phase == 0 && client.getOverlay() == null
            && (client.screen instanceof TitleScreen
                || client.screen instanceof AccessibilityOnboardingScreen)) {
            boolean baseline = Files.exists(Path.of(".baseline"));
            var jar = baseline ? Path.of(".baseline")
                               : ModList.get().getModFileById("sovereign_states").getFile().getFilePath();
            if (!Files.isRegularFile(jar) || !Files.exists(Path.of(".isolated-probe"))
                || Files.exists(Path.of("saves", NAME)))
                throw new IllegalStateException("Unsafe profile");
            LogUtils.getLogger().info("PROBE packaged {}", jar);
            phase = 1;
            if (map || terrain || load != null || society != null)
                client.options.pauseOnLostFocus = false;
            if (map)
                client.getTutorial().setStep(net.minecraft.client.tutorial.TutorialSteps.NONE);
            var settings = new LevelSettings(NAME, GameType.CREATIVE, false, Difficulty.PEACEFUL, true,
                new GameRules(), WorldDataConfiguration.DEFAULT);
            client.createWorldOpenFlows().createFreshLevel(NAME, settings,
                new WorldOptions(42L, map || terrain || society != null, false),
                access
                -> access.registryOrThrow(Registries.WORLD_PRESET)
                    .getOrThrow(terrain ? WorldPresets.NORMAL : WorldPresets.FLAT)
                    .createWorldDimensions(),
                new TitleScreen());
        } else if ((phase == 1 || phase == 3) && client.player != null && client.level != null
            && client.screen == null && client.getSingleplayerServer() != null) {
            var server = client.getSingleplayerServer();
            boolean first = phase == 1;
            phase++;
            check = server.submit(() -> {
                var level = server.overworld();
                if (load != null && first)
                    load.started = true;
                if (society != null && first)
                    society.started = true;
                if ((map || terrain || society != null) && first) {
                    var v = level.findNearestMapStructure(
                        net.minecraft.tags.StructureTags.VILLAGE, BlockPos.ZERO, 4, false);
                    village = v;
                    if (v == null)
                        throw new IllegalStateException("No village");
                    LogUtils.getLogger().info("MAPTEST village {}", v);
                    server.getPlayerList().getPlayers().getFirst().teleportTo(
                        v.getX() + 3.5, terrain ? 125 : -54, v.getZ() + 3.5);
                }
                if (ModList.get().isLoaded("sovereign_states")) {
                    var commands = server.getCommands();
                    commands.performPrefixedCommand(server.createCommandSourceStack(), "sovereign stats");
                    commands.performPrefixedCommand(server.createCommandSourceStack(), "sovereign status");
                }
                var pos = new BlockPos(0, 70, 0);
                if (first)
                    level.setBlockAndUpdate(pos, Blocks.EMERALD_BLOCK.defaultBlockState());
                if (level.getSeed() != 42 || !level.getBlockState(pos).is(Blocks.EMERALD_BLOCK)) {
                    throw new IllegalStateException("World marker mismatch");
                }
                LogUtils.getLogger().info("PROBE marker {}", first ? "placed" : "restored");
            });
            deadline = System.nanoTime()
                + ((map || terrain || society != null) ? (first ? 44L : 8L)
                          : first                      ? 13L
                                                       : 3L)
                    * 1_000_000_000;
        } else if ((phase == 2 || phase == 4) && check.isDone()
            && (load != null && phase == 2 ? load.done : System.nanoTime() > deadline)) {
            check.join();
            var times = java.util.Arrays.stream(client.getSingleplayerServer().getTickTimesNanos())
                            .filter(t -> t > 0)
                            .sorted()
                            .toArray();
            LogUtils.getLogger().info("MSPT ns {}", java.util.Arrays.toString(times));
            phase++;
            if (society != null)
                society.started = false;
            client.level.disconnect();
            client.disconnect(new TitleScreen());
            if (!Files.isRegularFile(Path.of("saves", NAME, "level.dat")))
                throw new IllegalStateException(NAME);
            if (phase == 3) {
                client.createWorldOpenFlows().openWorld(
                    NAME, () -> { throw new IllegalStateException(NAME); });
            } else {
                LogUtils.getLogger().info("PROBE finished");
                client.stop();
            }
        }
    }
}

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
    private final boolean factory=Files.exists(Path.of(".factory"));
    private boolean bought;
    private int produced, offers, walletStage;
    private boolean startedMill, checkedMill, commanded;
    private BlockPos mill;
    private java.util.UUID warehouseId;
    private void terrainTest(Minecraft c) {
        long left = (deadline - System.nanoTime()) / 1000000;
        var s = c.getSingleplayerServer();
        if (!startedMill && left < (factory ? 39000 : 71000)) {
            startedMill = true;
            s.execute(() -> {
                var player = s.getPlayerList().getPlayers().getFirst();
                var level = s.overworld();
                mill = new BlockPos(village.getX()+4, 156, village.getZ()+4);
                if(factory){
                    level.setBlockAndUpdate(mill.below(),net.minecraft.core.registries.BuiltInRegistries.BLOCK.get(
                        net.minecraft.resources.ResourceLocation.parse("create:creative_motor")).defaultBlockState()
                        .setValue(net.minecraft.world.level.block.state.properties.BlockStateProperties.FACING,
                            net.minecraft.core.Direction.UP));
                    level.setBlockAndUpdate(mill.south().below(),Blocks.STONE.defaultBlockState());
                }
                level.setBlockAndUpdate(mill, net.minecraft.core.registries.BuiltInRegistries.BLOCK.get(
                    net.minecraft.resources.ResourceLocation.parse("create:millstone")).defaultBlockState());
                level.setBlockAndUpdate(mill.west(), Blocks.BARREL.defaultBlockState());
                var bin = (net.minecraft.world.level.block.entity.BarrelBlockEntity) level.getBlockEntity(mill.west());
                bin.setItem(0,new net.minecraft.world.item.ItemStack(net.minecraft.world.item.Items.WHEAT,2));
                if(factory) bin.setItem(2,new net.minecraft.world.item.ItemStack(net.minecraft.world.item.Items.BREAD,1));
                var worker = new net.minecraft.world.entity.npc.Villager(net.minecraft.world.entity.EntityType.VILLAGER,level);
                worker.setNoAi(true);
                worker.setNoGravity(true);
                worker.moveTo(mill.getX()+0.5,factory?156:157,mill.getZ()+(factory?1.5:3.5));
                level.addFreshEntity(worker);
                player.teleportTo(mill.getX()+0.5,157,mill.getZ()+0.5);
            });
        }
        if (startedMill && !commanded && left < (factory ? 30000 : 64000)) {
            commanded = true;
            s.execute(() -> {
                var player=s.getPlayerList().getPlayers().getFirst();
                var bin=(net.minecraft.world.level.block.entity.BarrelBlockEntity)s.overworld().getBlockEntity(mill.west());
                player.teleportTo(mill.getX()+0.5,157,mill.getZ()+0.5);
                if(factory){
                    for(String command : java.util.List.of("money issue 1 50","company register Test Mill",
                            "company deposit 1 2 40","company mill_shift 1 12"))
                        s.getCommands().performPrefixedCommand(player.createCommandSourceStack(), "sovereign "+command);
                    return;
                }
                s.getCommands().performPrefixedCommand(player.createCommandSourceStack(), "sovereign mill");
                if (!bin.getPersistentData().hasUUID("sovereign_store")) {
                    LogUtils.getLogger().error("STORE could not dispatch at {} creative={} nearby={}",
                        player.blockPosition(),player.isCreative(),s.overworld().getEntitiesOfClass(
                        net.minecraft.world.entity.npc.Villager.class,player.getBoundingBox().inflate(4)).size());
                    return;
                }
                warehouseId = bin.getPersistentData().getUUID("sovereign_store");
                LogUtils.getLogger().info("STORE reserved {}",warehouseId);
                s.getCommands().performPrefixedCommand(player.createCommandSourceStack(), "sovereign money issue 1 50");
            });
        }
        if(factory){
            if (walletStage == 0 && left < 4500) {
                walletStage++;
                c.player.connection.sendCommand("wallet");
            } else if (walletStage == 1 && left < 2500) {
                if (c.screen == null || !c.screen.getClass().getName().equals("states.WalletScreen"))
                    throw new IllegalStateException("Missing wallet");
                snapshot(c,"wallet");
                walletStage++;
            } else if (walletStage == 2 && left < 1000) {
                c.setScreen(null);
                walletStage++;
            }
            if(offers<2 && left<12000-offers*5000){
                int offer=offers++;
                s.execute(()->{
                    var player=s.getPlayerList().getPlayers().getFirst();
                    var bin=(net.minecraft.world.level.block.entity.BarrelBlockEntity)s.overworld().getBlockEntity(mill.west());
                    if(offer==0) produced=bin.getItem(1).getCount();
                    player.teleportTo(mill.getX()-0.5,157,mill.getZ()+0.5);
                    s.getCommands().performPrefixedCommand(player.createCommandSourceStack(),
                        offer==0?"sovereign company flour 1 1 6":"sovereign company bread 1 2 4");
                });
            }
            return;
        }
        if (!checkedMill && travel == 2 && left < 13000) {
            checkedMill = true;
            s.execute(() -> {
                var player = s.getPlayerList().getPlayers().getFirst();
                var level=s.overworld();
                if(!level.hasChunkAt(mill.west())) return;
                player.teleportTo(mill.getX()-0.5,157,mill.getZ()+0.5);
                s.getCommands().performPrefixedCommand(player.createCommandSourceStack(), "sovereign warehouse");
                var bin=(net.minecraft.world.level.block.entity.BarrelBlockEntity)level.getBlockEntity(mill.west());
                var tag=bin.getPersistentData();
                if(warehouseId!=null && warehouseId.equals(tag.getUUID("sovereign_store")) && !tag.contains("sovereign_order")
                    && bin.getItem(0).getCount()==2 && bin.getItem(1).isEmpty())
                    LogUtils.getLogger().info("STORE recovered {}",warehouseId);
            });
        }
        if (checkedMill && !bought && left < 10000) {
            bought = true;
            s.execute(() -> {
                var player=s.getPlayerList().getPlayers().getFirst();
                player.teleportTo(mill.getX()-0.5,157,mill.getZ()+0.5);
                s.getCommands().performPrefixedCommand(player.createCommandSourceStack(), "sovereign testbuy 1 20");
            });
        }
        if (travel == 0 && left < 59000 || travel == 1 && left < 20000) {
            boolean away = travel++ == 0;
            s.execute(() -> {
                var player = s.getPlayerList().getPlayers().getFirst();
                if (!away && !s.overworld().hasChunkAt(mill.west()))
                    LogUtils.getLogger().info("STORE unloaded {}",warehouseId);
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
            server.execute(() -> {
                var player = server.getPlayerList().getPlayers().getFirst();
                var source = player.createCommandSourceStack();
                for (String command : java.util.List.of("money issue 1 50", "company register Coast Mill",
                        "company deposit 1 2 40", "company pause 1", "company resume 1",
                        "company withdraw 1 3 10", "company info 1"))
                    server.getCommands().performPrefixedCommand(source, "sovereign " + command);
            });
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

    // Probe source set only. No fault injection in the packaged mod.
    private void saleFault(net.neoforged.neoforge.event.tick.ServerTickEvent.Pre event) {
        if (produced == 0 || !factory) return;
        var dir = Path.of("").toAbsolutePath();
        if (!dir.getFileName().toString().matches("profile-[A-Za-z0-9]{8}")
            || !Files.isRegularFile(dir.resolve(".isolated-probe"))) return;
        try {
            String phase = Files.readString(dir.resolve(".halt-sale")).strip();
            if (!java.util.Set.of("Funded","Reserved","Dispatched","Settled").contains(phase)) return;
            var bytes = Files.readAllBytes(dir.resolve("saves/Dev Flat/sovereign-core/state"));
            var root = com.google.gson.JsonParser.parseString(new String(bytes,9,bytes.length-9,
                java.nio.charset.StandardCharsets.UTF_8)).getAsJsonObject();
            var records = root.getAsJsonObject("meta").getAsJsonObject("trades").getAsJsonObject("records");
            if (!records.has("1")) return;
            var status = records.getAsJsonObject("1").get("phase");
            if (status.isJsonObject() ? !status.getAsJsonObject().has(phase) : !status.getAsString().equals(phase))
                return;
            var server = event.getServer();
            server.getPlayerList().saveAll();
            if (!server.saveEverything(false,true,true)) throw new IllegalStateException("save failed");
            System.out.printf("SALEHALT %s %d %d %d %d%n", phase, mill.getX()-1, mill.getY(), mill.getZ(), produced);
            System.out.flush();
            Runtime.getRuntime().halt(86);
        } catch (java.io.IOException e) {
            throw new java.io.UncheckedIOException(e);
        }
    }

    public ProfileProbe() {
        if (factory && Files.exists(Path.of(".halt-sale"))) NeoForge.EVENT_BUS.addListener(this::saleFault);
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
                if (terrain && !first) {
                    var p=server.getPlayerList().getPlayers().getFirst();
                    var bin=(net.minecraft.world.level.block.entity.BarrelBlockEntity)level.getBlockEntity(mill.west());
                    var flour=net.minecraft.core.registries.BuiltInRegistries.ITEM.get(
                        net.minecraft.resources.ResourceLocation.parse("create:wheat_flour"));
                    if(factory && bin!=null && bin.getItem(0).getCount()==1 && produced>0
                        && bin.getItem(1).getCount()==produced-1 && bin.getItem(2).isEmpty()
                        && p.getInventory().countItem(flour)==1
                        && bin.getPersistentData().getLong("sovereign_counter_delivery")==2)
                        LogUtils.getLogger().info("STORE verified delivery");
                    if (bin != null && bin.getItem(0).getCount()==1 && p.getInventory().countItem(net.minecraft.world.item.Items.WHEAT)==1
                        && bin.getPersistentData().getLong("sovereign_counter_delivery")==1)
                        LogUtils.getLogger().info("STORE verified delivery");
                }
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
                + ((map || terrain || society != null) ? (first ? (terrain && !factory ? 79L : 44L) : 8L)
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

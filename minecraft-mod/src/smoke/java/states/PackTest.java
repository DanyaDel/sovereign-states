package states;

import com.lycoris.loconautics.trainphysics.wheels.GhostWheelProfile;
import com.lycoris.loconautics.trainphysics.wheels.GhostWheelProfiles;
import com.simibubi.create.content.kinetics.base.KineticBlockEntity;
import dev.ryanhcode.sable.api.SubLevelAssemblyHelper;
import dev.ryanhcode.sable.companion.math.BoundingBox3i;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.gametest.framework.GameTest;
import net.minecraft.gametest.framework.GameTestHelper;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.world.level.block.Blocks;
import net.neoforged.fml.ModList;
import net.neoforged.neoforge.gametest.GameTestHolder;
import net.neoforged.neoforge.gametest.PrefixGameTestTemplate;

@GameTestHolder("sovereign_states")
@PrefixGameTestTemplate(false)
public class PackTest {
    @GameTest(template = "empty")
    public static void wheelProfiles(GameTestHelper test) {
        var tag = new CompoundTag();
        tag.putInt("TrainWheels", 2);
        for (String id : List.of("create:small_bogey", "create:large_bogey", "loconautics:boiler_bogey")) {
            var state = BuiltInRegistries.BLOCK.get(ResourceLocation.parse(id)).defaultBlockState();
            test.assertTrue(state.getBlockHolder().getData(GhostWheelProfiles.TYPE) != null, "Missing " + id);
            var limits = GhostWheelProfiles.limitsOf(state, null);
            test.assertTrue(
                limits.yaw() == 12.5 && limits.pitch() == 12.5 && limits.roll() == 5 && limits.damping() == 4,
                "Wrong limits for " + id);
            if (id.startsWith("loconautics:")) {
                var sized = GhostWheelProfiles.limitsOf(state, tag);
                test.assertTrue(sized.yaw() == 7 && sized.pitch() == 7 && sized.roll() == 4, "Size ignored");
            }
        }
        test.assertTrue(GhostWheelProfiles.limitsOf(Blocks.STONE.defaultBlockState(), null)
                            .equals(GhostWheelProfile.DEFAULT_LIMITS),
            "Wrong fallback");
        test.succeed();
    }

    @GameTest(template = "empty", timeoutTicks = 200)
    public static void smoke(GameTestHelper test) {
        for (String id : List.of("create", "sable", "aeronautics", "loconautics")) {
            test.assertTrue(ModList.get().isLoaded(id), "Missing " + id);
        }
        test.assertTrue(ModList.get().isLoaded("electroenergetics") != Boolean.getBoolean("probe.minimum"),
            "Unexpected Electro Energetics configuration");
        var shaft = BuiltInRegistries.BLOCK.get(ResourceLocation.parse("create:shaft"));
        var pos = new BlockPos(1, 2, 1);
        test.setBlock(pos, shaft);
        test.assertTrue(
            test.getBlockEntity(pos) instanceof KineticBlockEntity kinetic && kinetic.getSpeed() == 0,
            "Expected an idle Create shaft");
        var stone = new BlockPos(3, 2, 3);
        test.setBlock(stone, Blocks.STONE);
        var origin = test.absolutePos(stone);
        var blocks = List.of(origin);
        var sub = SubLevelAssemblyHelper.assembleBlocks(
            test.getLevel(), origin, blocks, BoundingBox3i.from(blocks));
        test.assertTrue(sub != null && sub.logicalPose() != null && sub.getUniqueId() != null
                && test.getLevel().isEmptyBlock(origin),
            "Sable assembly failed");
        test.succeedWhen(() -> test.assertTrue(SovereignStates.ready(), "Missing Rust pong"));
    }

    @GameTest(template = "empty", timeoutTicks = 6000)
    public static void mill(GameTestHelper test) {
        var mill = new BlockPos(2, 2, 2);
        test.setBlock(mill.below(),
            BuiltInRegistries.BLOCK.get(ResourceLocation.parse("create:creative_motor"))
                .defaultBlockState()
                .setValue(net.minecraft.world.level.block.state.properties.BlockStateProperties.FACING,
                    net.minecraft.core.Direction.UP));
        test.setBlock(mill, BuiltInRegistries.BLOCK.get(ResourceLocation.parse("create:millstone")));
        test.setBlock(mill.west(), Blocks.BARREL);
        test.setBlock(mill.south().below(), Blocks.STONE);
        var bin = (net.minecraft.world.Container) test.getBlockEntity(mill.west());
        bin.setItem(0, new net.minecraft.world.item.ItemStack(net.minecraft.world.item.Items.WHEAT, 2));
        var v = test.spawn(net.minecraft.world.entity.EntityType.VILLAGER, mill.south());
        v.setNoAi(true);
        var people = SovereignStates.population();
        // Exercise an independent workcell interrupted after pickup.
        var other = mill.east();
        test.setBlock(other, Blocks.BARREL);
        var interrupted = (net.minecraft.world.level.block.entity.BarrelBlockEntity) test.getBlockEntity(other);
        interrupted.setItem(0, new net.minecraft.world.item.ItemStack(net.minecraft.world.item.Items.WHEAT, 1));
        var pending = Warehouse.reserve(interrupted, v.getUUID());
        var grain = interrupted.removeItem(0, 1);
        pending.mark(1);
        pending.interrupt();
        pending.interrupt();
        test.assertTrue(interrupted.getItem(0).isEmpty() && grain.getCount() == 1
            && interrupted.getPersistentData().getInt("sovereign_stage") == -11
            && !interrupted.getPersistentData().contains("sovereign_order"), "interruption after pickup");
        interrupted.setItem(0, grain);
        var expired = Warehouse.reserve(interrupted, v.getUUID());
        Warehouse.expire(interrupted, test.getLevel().getGameTime() + 621);
        test.assertTrue(!expired.ready(), "stale order");
        var fresh = Warehouse.reserve(interrupted, v.getUUID());
        expired.interrupt();
        test.assertTrue(fresh.ready(), "stale cancellation cannot unlock new order");
        fresh.interrupt();
        var victim = test.spawn(net.minecraft.world.entity.EntityType.VILLAGER, mill.north());
        victim.setNoAi(true);
        var task = new Milling(victim, test.absolutePos(other.east()), Warehouse.reserve(interrupted, victim.getUUID()));
        victim.kill();
        test.assertTrue(task.tick() && !interrupted.getPersistentData().contains("sovereign_order"), "worker death");
        var lost = new Milling(v, test.absolutePos(other.east()), Warehouse.reserve(interrupted, v.getUUID()));
        test.assertTrue(lost.tick() && !interrupted.getPersistentData().contains("sovereign_order"), "missing mechanism");
        var removed = new Milling(v, test.absolutePos(other.east()), Warehouse.reserve(interrupted, v.getUUID()));
        interrupted.removeItem(0, 1); // Avoid a loose wheat stack merging with the following independent delivery.
        test.setBlock(other, Blocks.AIR);
        test.setBlock(other, Blocks.BARREL);
        test.assertTrue(removed.tick() && ((net.minecraft.world.Container)test.getBlockEntity(other)).isEmpty(),
            "replacement warehouse");
        var barrel = (net.minecraft.world.level.block.entity.BarrelBlockEntity) bin;
        var hold = Warehouse.reserve(barrel, v.getUUID());
        test.assertTrue(hold != null && hold.ready(), "reserve");
        test.assertTrue(Warehouse.reserve(barrel, v.getUUID()) == null, "overlap");
        var player = test.makeMockPlayer(net.minecraft.world.level.GameType.SURVIVAL);
        var menu = net.minecraft.world.inventory.ChestMenu.threeRows(1, player.getInventory(), barrel);
        menu.clicked(0, 1, net.minecraft.world.inventory.ClickType.PICKUP, player);
        test.assertTrue(menu.getCarried().getCount() == 1 && !hold.ready(), "player pickup must invalidate stock");
        hold.interrupt();
        test.assertTrue(bin.getItem(0).getCount() == 1, "cancel must not mint");
        menu.clicked(0, 0, net.minecraft.world.inventory.ClickType.PICKUP, player);
        test.assertTrue(menu.getCarried().isEmpty() && bin.getItem(0).getCount() == 2, "player return");
        menu.removed(player);
        test.assertTrue(people.mill(v, test.absolutePos(mill)), "dispatch");
        int point = Integer.parseInt(System.getenv().getOrDefault("SOVEREIGN_TEST_MILL_CRASH", "-1"));
        boolean crash = point >= 0;
        long[] killed = {0};
        test.succeedWhen(() -> {
            String stop = System.getenv("SOVEREIGN_TEST_HALT_STAGE");
            if (stop != null) {
                int target = Integer.parseInt(stop);
                test.assertTrue(barrel.getPersistentData().getInt("sovereign_stage") == target, "wait for JVM checkpoint");
                var dir = java.nio.file.Path.of("").toAbsolutePath();
                test.assertTrue(dir.getFileName().toString().matches("gametest-[a-f0-9-]{36}")
                    && java.nio.file.Files.isDirectory(dir.resolve("world/sovereign-core")), "isolated GameTest only");
                test.assertTrue(test.getLevel().getServer().saveEverything(false, true, true), "checkpoint");
                var pos = barrel.getBlockPos();
                System.out.printf("MILLHALT %d %d %d %d %s %s%n", target, pos.getX(), pos.getY(),
                    pos.getZ(), v.getStringUUID(), dir);
                System.out.flush();
                Runtime.getRuntime().halt(86);
            }
            if (crash && killed[0] == 0) {
                test.assertTrue(barrel.getPersistentData().getInt("sovereign_stage") == point, "wait for stage " + point + " tag=" + barrel.getPersistentData() + " worker=" + v.position());
                var children = ProcessHandle.current().children().filter(child -> {
                    var info = child.info();
                    var args = info.arguments().orElse(new String[0]);
                    return info.command().orElse("").equals(System.getProperty("sovereign.core"))
                        && args.length == 3 && args[1].equals("--managed")
                        && args[2].endsWith("sovereign-core");
                }).toList();
                test.assertTrue(children.size() == 1, "expected one managed test core");
                var child = children.getFirst();
                test.assertTrue(child.destroyForcibly(), "kill test core");
                killed[0] = child.pid();
                System.out.println("MILLTEST killed at " + point + " pid=" + killed[0]);
            }
            if (crash)
                test.assertTrue(ProcessHandle.of(killed[0]).isEmpty() && SovereignStates.ready(), "restart");
            test.assertTrue(bin.getItem(0).getCount() == 1, "pickup");
            test.assertTrue(
                bin.getItem(1).is(BuiltInRegistries.ITEM.get(ResourceLocation.parse("create:wheat_flour"))),
                "mill output");
            test.assertTrue(!barrel.getPersistentData().contains("sovereign_order")
                && barrel.getPersistentData().getInt("sovereign_stage") == 4, "receipt");
            var p = people.cards.get(v.getStringUUID());
            test.assertTrue(p != null && p.getDeliveries() == 1, "missing Rust delivery receipt");
        });
    }

    @GameTest(template = "empty", timeoutTicks = 1200)
    public static void gravel(GameTestHelper test) {
        mineral(test, net.minecraft.world.item.Items.COBBLESTONE, net.minecraft.world.item.Items.GRAVEL);
    }

    @GameTest(template = "empty", timeoutTicks = 1200)
    public static void redSand(GameTestHelper test) {
        mineral(test, net.minecraft.world.item.Items.TERRACOTTA, net.minecraft.world.item.Items.RED_SAND);
    }

    private static void mineral(GameTestHelper test, net.minecraft.world.item.Item input,
            net.minecraft.world.item.Item expected) {
        var mill = new BlockPos(2, 2, 2);
        test.setBlock(mill.below(),
            BuiltInRegistries.BLOCK.get(ResourceLocation.parse("create:creative_motor"))
                .defaultBlockState()
                .setValue(net.minecraft.world.level.block.state.properties.BlockStateProperties.FACING,
                    net.minecraft.core.Direction.UP));
        test.setBlock(mill, BuiltInRegistries.BLOCK.get(ResourceLocation.parse("create:millstone")));
        test.setBlock(mill.west(), Blocks.BARREL);
        test.setBlock(mill.south().below(), Blocks.STONE);
        var bin = (net.minecraft.world.Container) test.getBlockEntity(mill.west());
        bin.setItem(0, new net.minecraft.world.item.ItemStack(input, 1));
        var v = test.spawn(net.minecraft.world.entity.EntityType.VILLAGER, mill.south());
        v.setNoAi(true);
        var people = SovereignStates.population();
        test.assertTrue(people.mill(v, test.absolutePos(mill)), "dispatch mineral");
        test.succeedWhen(() -> {
            test.assertTrue(bin.getItem(0).isEmpty(), "raw stock");
            test.assertTrue(bin.getItem(1).is(expected) && bin.getItem(1).getCount() == 1, "output");
            test.assertTrue(v.getPersistentData().getLong("sovereign_deliveries") == 1, "receipt");
        });
    }
}

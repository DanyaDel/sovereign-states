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

    @GameTest(template = "empty", timeoutTicks = 600)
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
        test.assertTrue(people.mill(v, test.absolutePos(mill)), "dispatch");
        test.succeedWhen(() -> {
            test.assertTrue(bin.getItem(0).getCount() == 1, "pickup");
            test.assertTrue(
                bin.getItem(1).is(BuiltInRegistries.ITEM.get(ResourceLocation.parse("create:wheat_flour"))),
                "mill output");
            var p = people.cards.get(v.getStringUUID());
            test.assertTrue(p != null && p.getDeliveries() == 1, "missing Rust delivery receipt");
        });
    }
}

package probe;

import com.google.gson.JsonParser;
import java.nio.file.*;
import net.minecraft.core.BlockPos;
import net.minecraft.core.GlobalPos;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.ai.memory.MemoryModuleType;
import net.minecraft.world.entity.npc.*;
import net.minecraft.world.item.*;
import net.minecraft.world.level.block.*;
import net.minecraft.world.level.block.state.properties.BedPart;
import net.neoforged.neoforge.event.tick.ServerTickEvent;

// Only wired in a new, isolated world. Exercise the vanilla birth action with controlled inputs.
final class Society extends net.minecraft.world.entity.ai.behavior.VillagerMakeLove {
    private Villager librarian, other, traveller;
    private BlockPos island;
    private int age;
    volatile boolean started;
    private Villager create(ServerLevel l, int x) {
        var v = new Villager(EntityType.VILLAGER, l);
        v.setNoAi(true);
        v.moveTo(island.getX() + x + 0.5, 91, island.getZ() + 0.5, 0, 0);
        v.getInventory().setItem(0, new ItemStack(Items.BREAD, 32));
        if (!l.addFreshEntity(v))
            throw new IllegalStateException("missing parent");
        return v;
    }
    private long teacherId() {
        try {
            byte[] raw = Files.readAllBytes(Path.of("saves/Dev Flat/sovereign-core/state"));
            var data = JsonParser.parseString(
                new String(raw, 9, raw.length - 9, java.nio.charset.StandardCharsets.UTF_8));
            for (var row : data.getAsJsonObject().getAsJsonArray("rows")) {
                var r = row.getAsJsonArray().get(1).getAsJsonObject().getAsJsonObject("Resident");
                if (r != null && r.get("uuid").getAsString().equals(librarian.getStringUUID()))
                    return row.getAsJsonArray().get(0).getAsLong();
            }
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
        throw new IllegalStateException("missing teacher");
    }
    void run(ServerTickEvent.Post event) {
        if (!started)
            return;
        var server = event.getServer();
        var l = server.overworld();
        var player = server.getPlayerList().getPlayers().getFirst();
        switch (++age) {
            case 80 -> {
                island = new BlockPos(248, 90, 184);
                for (int x = -7; x <= 7; x++)
                    for (int z = -7; z <= 7; z++)
                        l.setBlockAndUpdate(island.offset(x, 0, z), Blocks.GRASS_BLOCK.defaultBlockState());
                l.setBlockAndUpdate(island.above(), Blocks.LECTERN.defaultBlockState());
                var foot = island.offset(2, 1, -2);
                var bed = Blocks.RED_BED.defaultBlockState().setValue(
                    BedBlock.FACING, net.minecraft.core.Direction.SOUTH);
                l.setBlock(foot, bed, 18);
                l.setBlock(foot.south(), bed.setValue(BedBlock.PART, BedPart.HEAD), 18);
                player.teleportTo(248.5, 92, 184.5);
            }
            case 165 -> {
                server.getCommands().performPrefixedCommand(
                    player.createCommandSourceStack(), "sovereign settle Cloudbank");
                librarian = create(l, 2);
                other = create(l, 3);
                traveller = create(l, -2);
                librarian.setVillagerData(
                    librarian.getVillagerData().setProfession(VillagerProfession.LIBRARIAN));
            }
            case 250 -> {
                server.getCommands().performPrefixedCommand(
                    player.createCommandSourceStack(), "sovereign school " + teacherId());
                librarian.getBrain().setMemory(MemoryModuleType.BREED_TARGET, other);
                if (!librarian.canBreed() || !other.canBreed())
                    throw new IllegalStateException("parents not ready");
                if (!l.getBlockState(librarian.blockPosition().below()).is(Blocks.GRASS_BLOCK))
                    throw new IllegalStateException("missing ground");
                librarian.setNoAi(false);
                librarian.setOnGround(true);
                var head = island.offset(2, 1, -1);
                var path = librarian.getNavigation().createPath(head, 1);
                com.mojang.logging.LogUtils.getLogger().info("FAMILY bed={} poi={} path={} distance={}",
                    l.getBlockState(head), l.getPoiManager().getType(head), path != null && path.canReach(),
                    librarian.distanceToSqr(other));
                tick(l, librarian, l.getGameTime());
                librarian.setNoAi(true);
                com.mojang.logging.LogUtils.getLogger().info("FAMILY cooldown {}", librarian.getAge());
            }
            case 300 -> {
                var home = new BlockPos(152, -59, 184);
                var bed = Blocks.BLUE_BED.defaultBlockState().setValue(
                    BedBlock.FACING, net.minecraft.core.Direction.NORTH);
                l.setBlockAndUpdate(home, bed);
                l.setBlockAndUpdate(home.north(), bed.setValue(BedBlock.PART, BedPart.HEAD));
                traveller.teleportTo(153.5, -59, 184.5);
                traveller.getBrain().setMemory(
                    MemoryModuleType.HOME, GlobalPos.of(l.dimension(), home.north()));
                player.teleportTo(155.5, -54, 184.5);
            }
            case 600 -> {
                other.kill();
                player.teleportTo(248.5, 92, 184.5);
            }
        }
    }
}

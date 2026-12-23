package states;

import java.util.concurrent.ArrayBlockingQueue;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.MinecraftServer;
import net.minecraft.tags.StructureTags;
import net.minecraft.world.level.levelgen.Heightmap;
import states.wire.Sovereign.Survey;

final class Exploration {
    final ArrayBlockingQueue<Survey> pending = new ArrayBlockingQueue<>(512);
    private int index;

    void scan(MinecraftServer server) {
        var players = server.getPlayerList().getPlayers();
        if (players.isEmpty()) return;
        for (int i = 0; i < 6 && pending.remainingCapacity() > 0; i++) {
            int n = index++ & Integer.MAX_VALUE;
            var player = players.get(n % players.size());
            var level = player.serverLevel();
            int offset = n / players.size() % 289;
            int x = player.chunkPosition().x + offset % 17 - 8;
            int z = player.chunkPosition().z + offset / 17 - 8;
            var chunk = level.getChunkSource().getChunkNow(x, z);
            if (chunk == null) continue;
            int h = chunk.getHeight(Heightmap.Types.MOTION_BLOCKING_NO_LEAVES, 8, 8);
            var pos = new BlockPos(x * 16 + 8, h, z * 16 + 8);
            var sample = Survey.newBuilder().setDim(level.dimension().location().toString())
                    .setHeight(h).setTerrain(chunk.getFluidState(pos).isEmpty() ? 1 : 2);
            var registry = level.registryAccess().registryOrThrow(Registries.STRUCTURE);
            for (var entry : chunk.getAllStarts().entrySet()) {
                var start = entry.getValue();
                if (start.isValid() && registry.wrapAsHolder(entry.getKey()).is(StructureTags.VILLAGE)) {
                    var center = start.getPieces().getFirst().getBoundingBox().getCenter();
                    if ((center.getX() >> 4) == x && (center.getZ() >> 4) == z) pos = center;
                    sample.setVillage(true);
                    break;
                }
            }
            pending.add(sample.setX(pos.getX()).setY(pos.getY()).setZ(pos.getZ()).build());
        }
    }
}

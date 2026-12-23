package probe;

import java.util.*;
import net.minecraft.server.MinecraftServer;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.npc.Villager;
import net.neoforged.neoforge.event.tick.ServerTickEvent;

final class LoadProbe {
    private final List<Villager> villagers = new ArrayList<>();
    private int index, ticks;
    private long nav, n, gc;
    volatile boolean done, started;
    private long gcTime() {
        return java.lang.management.ManagementFactory.getGarbageCollectorMXBeans()
            .stream()
            .mapToLong(java.lang.management.GarbageCollectorMXBean::getCollectionTime)
            .sum();
    }
    void tick(ServerTickEvent.Post event) {
        if (!started || done)
            return;
        MinecraftServer server = event.getServer();
        var level = server.overworld();
        int count = new int[] {25, 50, 100, 200, 500}[index];
        if (ticks == 0) {
            var player = server.getPlayerList().getPlayers().getFirst();
            while (villagers.size() < count) {
                int i = villagers.size();
                var v = new Villager(EntityType.VILLAGER, level);
                v.moveTo(player.getX() + i % 25 * 2 - 24, -60, player.getZ() + i / 25 * 2 - 20, 0, 0);
                if (!level.addFreshEntity(v))
                    throw new IllegalStateException("spawn");
                villagers.add(v);
            }
            gc = gcTime();
            nav = 0;
            n = 0;
        }
        for (int i = ticks % 80; i < count; i += 80) {
            var v = villagers.get(i);
            long start = System.nanoTime();
            v.getNavigation().moveTo(v.getX() + (ticks % 160 < 80 ? 3 : -3), v.getY(), v.getZ(), 0.55);
            nav += System.nanoTime() - start;
            n++;
        }
        if (++ticks < 150)
            return;
        long[] times = server.getTickTimesNanos().clone();
        Arrays.sort(times);
        long alive = villagers.stream().filter(Villager::isAlive).count();
        if (alive != count)
            throw new IllegalStateException("lost worker");
        String memory;
        try (var lines = java.nio.file.Files.lines(java.nio.file.Path.of("/proc/self/status"))) {
            memory = lines.filter(x -> x.startsWith("VmRSS") || x.startsWith("VmHWM")).toList().toString();
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
        com.mojang.logging.LogUtils.getLogger().info("NPCLOAD {} {} {} {} nav_ns={} calls={} gc_ms={} {}",
            count, times[49], times[94], times[98], nav / n, n, gcTime() - gc, memory);
        ticks = 0;
        done = ++index == 5 || times[94] > 50000000;
    }
}

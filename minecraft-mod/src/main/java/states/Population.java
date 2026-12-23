package states;

import java.util.*;
import java.util.concurrent.*;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.entity.*;
import net.minecraft.world.entity.ai.memory.MemoryModuleType;
import net.minecraft.world.entity.npc.Villager;
import net.minecraft.world.entity.schedule.Activity;
import net.neoforged.neoforge.event.entity.*;
import states.wire.Sovereign.*;

final class Population {
    volatile long selected;
    volatile Census census;
    private long nextCensus;
    private final List<Milling> mills = new ArrayList<>();
    boolean mill(Villager v, net.minecraft.core.BlockPos pos) {
        if (v.isBaby() || mills.size() >= 16
            || mills.stream().anyMatch(m -> m.worker == v || m.mill.equals(pos)))
            return false;
        mills.add(new Milling(v, pos));
        return true;
    }
    final ConcurrentMap<String, Profile> cards = new ConcurrentHashMap<>();
    private final Map<UUID, Mob> loaded = new LinkedHashMap<>();
    private final ArrayBlockingQueue<Presence> pending = new ArrayBlockingQueue<>(8192);
    private final List<Presence> flight = new ArrayList<>();
    private boolean yieldTiles;
    private final int lifespan = Integer.getInteger("sovereign.lifespan", 0);
    private static boolean eligible(Entity e) {
        return e instanceof Villager
            || (Boolean.getBoolean("sovereign.raiders")
                && e instanceof net.minecraft.world.entity.raid.Raider);
    }

    void bootstrap(MinecraftServer server) {
        for (var level : server.getAllLevels())
            for (var e : level.getAllEntities())
                if (eligible(e))
                    join((Mob) e, true);
    }

    static void birth(net.neoforged.neoforge.event.entity.living.BabyEntitySpawnEvent event) {
        if (event.getChild() instanceof Villager baby && !baby.level().isClientSide) {
            var tag = baby.getPersistentData();
            tag.putString("sovereign_parent_a", event.getParentA().getStringUUID());
            tag.putString("sovereign_parent_b", event.getParentB().getStringUUID());
        }
    }

    void join(Mob entity, boolean disk) {
        if (!eligible(entity) || !(entity.level() instanceof ServerLevel))
            return;
        // VillagerMakeLove adds the newborn without BabyEntitySpawnEvent on 1.21.1.
        if (!disk && entity instanceof Villager baby && baby.getAge() == -24000
            && !baby.getPersistentData().contains("sovereign_parent_a")) {
            for (var mob : loaded.values()) {
                if (!(mob instanceof Villager first) || first.level() != baby.level()
                    || first.getAge() != 6000 || first.distanceToSqr(baby) > 0.001)
                    continue;
                var mate = first.getBrain().getMemory(MemoryModuleType.BREED_TARGET).orElse(null);
                if (mate instanceof Villager second && second.getAge() == 6000
                    && second.distanceToSqr(first) <= 5) {
                    baby.getPersistentData().putString("sovereign_parent_a", first.getStringUUID());
                    baby.getPersistentData().putString("sovereign_parent_b", second.getStringUUID());
                    break;
                }
            }
        }
        if (loaded.put(entity.getUUID(), entity) != entity)
            emit(entity, disk ? Presence.Event.LOAD : Presence.Event.SPAWN);
    }

    void leave(Entity e) {
        if (!(e.level() instanceof ServerLevel) || !loaded.remove(e.getUUID(), e))
            return;
        var reason = e.getRemovalReason();
        emit((Mob) e, reason == null ? Presence.Event.UNLOAD : switch (reason) {
            case KILLED -> Presence.Event.DEATH;
            case DISCARDED -> Presence.Event.REMOVE;
            case CHANGED_DIMENSION -> Presence.Event.TRANSFER;
            default -> Presence.Event.UNLOAD;
        });
    }

    void tick(MinecraftServer server) {
        int now = server.getTickCount();
        mills.removeIf(m -> {
            if (!m.tick())
                return false;
            if (m.worker.isAlive())
                emit(m.worker, Presence.Event.UPDATE);
            return true;
        });
        for (var m : (lifespan >= 18 ? List.copyOf(loaded.values()) : loaded.values()))
            if ((now + m.getId()) % 40 == 0 && !m.isRemoved()) {
                boolean far = m.level().getNearestPlayer(m, 48) == null;
                if (!far || (now + m.getId()) % 160 == 0) {
                    emit(m, Presence.Event.UPDATE);
                    if (m instanceof Villager v) {
                        var profile = cards.get(m.getStringUUID());
                        if (profile != null && SovereignStates.ready() && lifespan >= 18
                            && profile.getAge() >= lifespan && !v.isBaby())
                            v.kill();
                        else if (!far)
                            guide(v, profile);
                    }
                }
            }
    }

    private void guide(Villager v, Profile card) {
        var brain = v.getBrain();
        if (card == null || card.getLod() != 0 || v.isSleeping() || v.isTrading() || v.isNoAi()
            || brain.hasMemoryValue(MemoryModuleType.WALK_TARGET)
            || brain.hasMemoryValue(MemoryModuleType.NEAREST_HOSTILE))
            return;
        var level = v.level();
        var memory = switch (card.getGoal()) {
            case "return" -> MemoryModuleType.HOME;
            case "visit" -> MemoryModuleType.JOB_SITE;
            case "social" -> MemoryModuleType.MEETING_POINT;
            default -> null;
        };
        net.minecraft.core.BlockPos target = null;
        if (memory != null)
            target = brain.getMemory(memory)
                         .filter(p -> p.dimension().equals(level.dimension()))
                         .map(p -> p.pos())
                         .orElse(null);
        if (card.getGoal().equals("food")) {
            for (var drop : level.getEntitiesOfClass(
                     net.minecraft.world.entity.item.ItemEntity.class, v.getBoundingBox().inflate(8)))
                if (drop.getItem().is(net.minecraft.world.item.Items.BREAD)) {
                    target = drop.blockPosition();
                    break;
                }
        }
        // HOME acquisition, sleep and actual work are vanilla scheduled behaviours.
        if (target != null && target.closerThan(v.blockPosition(), 32) && level.hasChunkAt(target))
            brain.setMemory(MemoryModuleType.WALK_TARGET,
                new net.minecraft.world.entity.ai.memory.WalkTarget(target, 0.5F, 1));
    }

    private void emit(Mob m, Presence.Event event) {
        var b = Presence.newBuilder()
                    .setRaider(m instanceof net.minecraft.world.entity.raid.Raider)
                    .setUuid(m.getStringUUID())
                    .setEvent(event)
                    .setDim(m.level().dimension().location().toString())
                    .setX(m.getBlockX())
                    .setY(m.getBlockY())
                    .setZ(m.getBlockZ())
                    .setHealth(m.getHealth())
                    .setBaby(m.isBaby());
        var tag = m.getPersistentData();
        b.setDeliveries(tag.getLong("sovereign_deliveries"));
        if (tag.contains("sovereign_parent_a"))
            b.addParents(tag.getString("sovereign_parent_a")).addParents(tag.getString("sovereign_parent_b"));
        if (event == Presence.Event.UPDATE)
            b.setDistant(m.level().getNearestPlayer(m, 48) == null);
        if (m instanceof Villager v)
            b.setJob(
                BuiltInRegistries.VILLAGER_PROFESSION.getKey(v.getVillagerData().getProfession()).toString());
        if (event == Presence.Event.UPDATE && m instanceof Villager v) {
            var brain = v.getBrain();
            b.setSleeping(v.isSleeping())
                .setHome(brain.hasMemoryValue(MemoryModuleType.HOME))
                .setDanger(brain.hasMemoryValue(MemoryModuleType.NEAREST_HOSTILE))
                .setFood(!v.wantsMoreFood())
                .setNearby(brain.getMemory(MemoryModuleType.NEAREST_LIVING_ENTITIES)
                        .stream()
                        .flatMap(Collection::stream)
                        .anyMatch(other -> other instanceof Villager))
                .setWorking(brain.getMemory(MemoryModuleType.LAST_WORKED_AT_POI)
                        .map(t -> v.level().getGameTime() - t < 80)
                        .orElse(false));
        }
        if (event == Presence.Event.UPDATE && pending.remainingCapacity() < 1024 && b.getDeliveries() == 0)
            return;
        if (!pending.offer(b.build()))
            com.mojang.logging.LogUtils.getLogger().error("Population backlog full: {}", event);
    }

    void batch(Sync.Builder b, boolean closing) {
        if (!closing && selected != 0 && System.nanoTime() > nextCensus && flight.isEmpty()) {
            b.setDistrict(selected);
            nextCensus = System.nanoTime() + 500000000L;
            return;
        }
        if (!closing && yieldTiles && flight.isEmpty()) {
            yieldTiles = false;
            return;
        }
        int size = b.buildPartial().getSerializedSize();
        if (flight.isEmpty())
            while (flight.size() < 6 && size < 2700) {
                var next = pending.poll();
                if (next == null)
                    break;
                flight.add(next);
                size += next.getSerializedSize() + 4;
            }
        b.addAllPeople(flight);
    }

    void accept(Stats stats) {
        if (stats.hasCensus())
            census = stats.getCensus();
        for (var p : stats.getProfilesList()) {
            if (p.getLod() == 2)
                cards.remove(p.getUuid());
            else
                cards.put(p.getUuid(), p);
        }
        yieldTiles = !flight.isEmpty();
        flight.clear();
    }
    boolean more() {
        return !pending.isEmpty();
    }
}

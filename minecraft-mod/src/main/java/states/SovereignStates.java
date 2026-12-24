package states;

import com.mojang.logging.LogUtils;
import java.io.IOException;
import java.nio.file.Path;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import net.minecraft.commands.Commands;
import net.minecraft.network.chat.Component;
import net.minecraft.server.MinecraftServer;
import net.minecraft.world.level.storage.LevelResource;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.RegisterCommandsEvent;
import net.neoforged.neoforge.event.level.LevelEvent;
import net.neoforged.neoforge.event.server.ServerStartedEvent;
import net.neoforged.neoforge.event.server.ServerStoppingEvent;
import net.neoforged.neoforge.event.tick.ServerTickEvent;
import org.slf4j.Logger;
import states.wire.Sovereign.Order;
import states.wire.Sovereign.Stats;
import states.wire.Sovereign.Sync;
import states.wire.Sovereign.Tile;

@Mod("sovereign_states")
public final class SovereignStates {
    private static final Logger LOG = LogUtils.getLogger();
    private static volatile Session active;

    private static final class Session {
        final CountDownLatch stop = new CountDownLatch(1);
        volatile boolean ready;
        volatile Sync sample;
        volatile Stats stats;
        volatile Statement statement;
        final AtomicBoolean save = new AtomicBoolean(true);
        final Path directory;
        final ConcurrentHashMap<String, ConcurrentHashMap<Long, Tile>> tiles = new ConcurrentHashMap<>();
        final ArrayBlockingQueue<Order> orders = new ArrayBlockingQueue<>(32);
        final ArrayBlockingQueue<Notice> notices = new ArrayBlockingQueue<>(32);
        volatile java.util.Map<String, Long> citizens = java.util.Map.of();
        final Counter counter = new Counter();
        final Population people = new Population();
        final Exploration exploration = new Exploration();

        final WorldIdentity identity;
        Session(Path path, WorldIdentity identity) {
            this.identity = identity;
            directory = path.resolve("sovereign-core");
        }

        void capture(MinecraftServer server) {
            var latest = stats;
            if (latest != null && latest.getGeneration() > identity.generation) {
                identity.generation = latest.getGeneration();
                identity.setDirty();
            }
            var next = Sync.newBuilder()
                           .setSeed(server.overworld().getSeed())
                           .setAcknowledged(identity.generation)
                           .setGameTick(server.overworld().getGameTime())
                           .setYearTicks(Math.max(0, Integer.getInteger("sovereign.yearTicks", 0)))
                           .setSchoolTicks(Math.max(0, Integer.getInteger("sovereign.schoolTicks", 0)))
                           .setLifespan(Math.max(0, Integer.getInteger("sovereign.lifespan", 0)))
                           .setPaused(server.isPaused() || server.tickRateManager().isFrozen());
            for (var player : server.getPlayerList().getPlayers()) {
                if (next.getPlayersCount() >= 64)
                    break;
                next.addPlayers(player.getUUID().toString());
            }
            var prior = sample;
            sample = next.build();
            if (prior != null && !prior.getPlayersList().equals(sample.getPlayersList()))
                save.set(true);
        }
    }

    private record Notice(String actor, String text, Order order, states.wire.Sovereign.SaleStatus status) {}

    static boolean purchase(net.minecraft.server.level.ServerPlayer p, long id, long price) {
        return purchase(p,id,price,0,0);
    }
    static boolean purchase(net.minecraft.server.level.ServerPlayer p,long id,long price,long firm,int slot) {
        return ready() && active.counter.start(p,id,price,firm,slot);
    }
    static boolean submit(Order order) {
        var s = active;
        return s != null && s.ready && s.orders.offer(order);
    }

    record Statement(String owner, states.wire.Sovereign.Wallet wallet, long tick) {}
    static Statement statement(String owner) {
        var current = active;
        var view = current == null || !current.ready ? null : current.statement;
        return view != null && view.owner().equals(owner) ? view : null;
    }

    static Long citizenship(String player) {
        var s = active;
        return s == null || !s.ready ? null : s.citizens.get(player);
    }

    static Population population() {
        var s = active;
        return s == null ? null : s.people;
    }

    static long key(int x, int z) {
        return ((long) x << 32) | (z & 0xffffffffL);
    }

    static Tile tile(String dim, int x, int z) {
        var s = active;
        var map = s == null || !s.ready ? null : s.tiles.get(dim);
        return map == null ? null : map.get(key(x, z));
    }

    static boolean ready() {
        var current = active;
        return current != null && current.ready;
    }

    public SovereignStates() {
        NeoForge.EVENT_BUS.addListener(this::start);
        NeoForge.EVENT_BUS.addListener(Population::birth);
        NeoForge.EVENT_BUS.addListener((net.neoforged.neoforge.event.entity.EntityJoinLevelEvent e) -> {
            var s = active;
            if (s != null && e.getEntity() instanceof net.minecraft.world.entity.Mob mob)
                s.people.join(mob, e.loadedFromDisk());
        });
        NeoForge.EVENT_BUS.addListener((net.neoforged.neoforge.event.entity.EntityLeaveLevelEvent e) -> {
            var s = active;
            if (s != null)
                s.people.leave(e.getEntity());
        });
        NeoForge.EVENT_BUS.addListener(this::stop);
        NeoForge.EVENT_BUS.addListener(this::tick);
        NeoForge.EVENT_BUS.addListener(this::save);
        NeoForge.EVENT_BUS.addListener(this::commands);
    }

    private void tick(ServerTickEvent.Post event) {
        var current = active;
        if (current != null) {
            current.capture(event.getServer());
            current.people.tick(event.getServer());
            current.counter.tick(event.getServer());
            current.exploration.scan(event.getServer());
            var reply = current.notices.poll();
            if (reply != null) {
                var player =
                    event.getServer().getPlayerList().getPlayer(java.util.UUID.fromString(reply.actor()));
                if (reply.order().hasSale()) current.counter.reply(player, reply.order(), reply.status());
                if (player != null)
                    player.sendSystemMessage(Component.literal(reply.text()));
            }
        }
    }

    private void save(LevelEvent.Save event) {
        var current = active;
        if (current != null && event.getLevel() instanceof net.minecraft.server.level.ServerLevel level
            && level == level.getServer().overworld()) {
            current.capture(level.getServer());
            current.save.set(true);
        }
    }

    private void commands(RegisterCommandsEvent event) {
        var root = Commands.literal("sovereign");
        TerritoryCommands.attach(root);
        for (String action : new String[] {"stats", "status"}) {
            root.then(Commands.literal(action).requires(source -> source.hasPermission(2)).executes(ctx -> {
                var current = active;
                var stats = current == null ? null : current.stats;
                String text = current == null || !current.ready || stats == null ? "Core offline"
                    : action.equals("stats")
                    ? "Citizens " + stats.getCitizens() + " players " + stats.getPlayers() + " settlements "
                        + stats.getSettlements() + " nations " + stats.getNations()
                    : "Tick " + stats.getTick() + " checkpoint " + stats.getCheckpoint() + " paused "
                        + stats.getPaused();
                ctx.getSource().sendSuccess(() -> Component.literal(text), false);
                return 1;
            }));
        }
        event.getDispatcher().register(root);
    }

    private void start(ServerStartedEvent event) {
        var path = event.getServer().getWorldPath(LevelResource.ROOT).toAbsolutePath().normalize();
        var world = WorldIdentity.get(event.getServer().overworld());
        var session = new Session(path, world);
        session.capture(event.getServer());
        active = session;
        session.people.bootstrap(event.getServer());
        Thread.ofPlatform().name("sovereign-ipc").start(() -> run(world.id.toString(), session));
    }

    private void stop(ServerStoppingEvent event) {
        var current = active;
        active = null;
        if (current != null) {
            current.capture(event.getServer());
            current.stop.countDown();
        }
    }

    private static void run(String world, Session session) {
        var installed = Path.of(System.getProperty("user.home"), ".local", "bin", "sovereign-core");
        var binary = Path.of(System.getProperty("sovereign.core", installed.toString()));
        try {
            for (int attempt = 0; session.stop.getCount() != 0; attempt++) {
                try (var link = new CoreLink(binary, world, session.directory)) {
                    monitor(link, world, session);
                } catch (IOException failure) {
                    if (attempt >= 2 || session.stop.getCount() == 0) {
                        LOG.error("Sovereign Core unavailable", failure);
                        return;
                    }
                    LOG.warn("Sovereign Core failed, restart {}", attempt + 1, failure);
                    if (session.stop.await(1L << attempt, TimeUnit.SECONDS))
                        return;
                    continue;
                } finally {
                    session.ready = false;
                }
                LOG.info("Sovereign Core stopped cleanly");
                return;
            }
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            LOG.warn("Sovereign IPC interrupted", interrupted);
        }
    }

    private static void monitor(CoreLink link, String world, Session session)
        throws IOException, InterruptedException {
        link.connect();
        link.ping();
        session.save.set(true);
        long calls = 0, nanos = 0, cursor = 0, observations = 0, wireBytes = 0;
        session.statement = null;
        session.tiles.clear();
        session.people.cards.clear();
        session.people.census = null;
        while (true) {
            boolean closing = session.stop.getCount() == 0;
            boolean save = closing || session.save.getAndSet(false);
            var batch = session.sample.toBuilder().setCursor(cursor).setCheckpoint(save);
            var order = session.orders.peek();
            if (order != null)
                batch.setOrder(order);
            session.people.batch(batch, closing);
            int bytes = batch.buildPartial().getSerializedSize();
            while (bytes < 3500 && batch.getSurveysCount() < 24) {
                var survey = session.exploration.pending.poll();
                if (survey == null)
                    break;
                batch.addSurveys(survey);
                bytes += survey.getSerializedSize() + 4;
            }
            var sample = batch.build();
            long before = System.nanoTime();
            Stats stats;
            try {
                stats = link.sync(sample);
            } catch (IOException disconnect) {
                session.ready = false;
                LOG.warn("Reconnecting to Sovereign Core", disconnect);
                link.connect();
                stats = link.sync(sample);
            }
            calls++;
            observations += sample.getPeopleCount();
            wireBytes += sample.getSerializedSize() + stats.getSerializedSize();
            nanos += System.nanoTime() - before;
            if (!stats.getCaughtUp()) {
                if (save)
                    session.save.set(true);
                if (closing)
                    throw new IOException("Checkpoint backlog");
                session.stop.await(50, TimeUnit.MILLISECONDS);
                continue;
            }
            if (stats.getTick() != sample.getGameTick()
                || (save && stats.getCheckpoint() != stats.getTick())) {
                throw new IOException("Stale checkpoint");
            }
            if (!session.ready)
                LOG.info("Sovereign Core protocol 1 handshake and pong OK pid={} world={} session={}",
                    link.pid(), world, link.sessionId());
            session.ready = true;
            session.stats = stats;
            session.people.accept(stats);
            if (order != null) {
                session.orders.remove();
                if (stats.hasWallet())
                    session.statement = new Statement(order.getActor(), stats.getWallet(), stats.getTick());
                LOG.info("Territory result {}", stats.getResult());
                if (!(stats.hasWallet() && order.getName().equals("wallet"))
                    && !session.notices.offer(new Notice(order.getActor(), stats.getResult(), order, stats.getSaleStatus())))
                    LOG.warn("Territory notification backlog");
            }
            var citizens = new java.util.HashMap<String, Long>();
            for (int i = 0; i < Math.min(sample.getPlayersCount(), stats.getCitizenshipCount()); i++)
                citizens.put(sample.getPlayers(i), stats.getCitizenship(i));
            session.citizens = citizens;
            for (var tile : stats.getTilesList()) {
                session.tiles.computeIfAbsent(tile.getDim(), ignored -> new ConcurrentHashMap<>())
                    .put(key(tile.getX(), tile.getZ()), tile);
                cursor = tile.getRevision();
            }
            if (save)
                LOG.info("Core checkpoint={} players={} citizens={}", stats.getCheckpoint(),
                    stats.getPlayers(), stats.getCitizens());
            if (closing && !session.people.more()) {
                LOG.info("Population events={} payload_bytes={}", observations, wireBytes);
                LOG.info("IPC calls={} mean_us={}", calls, nanos / calls / 1000);
                return;
            }
            session.stop.await(
                session.people.more() || cursor < stats.getRevision() ? 5 : 50, TimeUnit.MILLISECONDS);
        }
    }
}

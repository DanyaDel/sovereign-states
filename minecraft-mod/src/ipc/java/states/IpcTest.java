package states;

import java.nio.file.Path;
import states.wire.Sovereign.Sync;

public final class IpcTest {
    public static void main(String[] args) throws Exception {
        try (var link = new CoreLink(Path.of(args[0]), "test-world")) {
            link.connect();
            link.ping();
            var update = Sync.newBuilder().setGameTick(30).setPaused(true).setCheckpoint(true)
                    .addPlayers("11111111-2222-3333-4444-555555555555").build();
            var stats = link.sync(update);
            if (!stats.getPaused() || stats.getPlayers() != 1 || stats.getCitizens() != 1000
                    || stats.getCheckpoint() != 30) throw new AssertionError(stats);
            link.connect();
            if (!stats.equals(link.sync(update))) throw new AssertionError("duplicate update");
            if (link.sync(update.toBuilder().setPaused(false).setGameTick(40).build()).getTick() != 40)
                throw new AssertionError("resume");
            link.ping();
        }
        System.out.println("PASS handshake, pong, reconnect, pong, stop and exit");
    }
}

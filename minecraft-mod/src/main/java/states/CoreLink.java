package states;

import static states.wire.Sovereign.Frame.Kind.*;

import java.io.*;
import java.net.*;
import java.nio.channels.*;
import java.nio.file.*;
import java.nio.file.attribute.PosixFilePermissions;
import java.util.UUID;
import java.util.concurrent.TimeUnit;
import states.wire.Sovereign.Frame;
import states.wire.Sovereign.Sync;
import states.wire.Sovereign.Stats;
import states.wire.Sovereign.Frame.Kind;

final class CoreLink implements AutoCloseable {
    private final String world;
    private final String session = UUID.randomUUID().toString();
    private final Path directory;
    private final Path socket;
    private final Process process;
    private SocketChannel channel;
    private long request;

    CoreLink(Path executable, String world) throws IOException {
        this(executable,world,null);
    }

    CoreLink(Path executable, String world, Path save) throws IOException {
        this.world = world;
        directory = Files.createTempDirectory(Path.of("/tmp"), "sovereign-",
                PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")));
        socket = directory.resolve("core.sock");
        try {
            var builder = new ProcessBuilder(executable.toAbsolutePath().toString(), socket.toString(), "--managed");
            if (save != null) builder.command().add(save.toString());
            process = builder
                    .redirectError(ProcessBuilder.Redirect.INHERIT).start();
        } catch (IOException e) {
            Files.delete(directory);
            throw e;
        }
    }

    long pid() {
        return process.pid();
    }

    String sessionId() {
        return session;
    }

    void connect() throws IOException, InterruptedException {
        if (channel != null) channel.close();
        for (int i = 0; i < 100 && !Files.exists(socket) && process.isAlive(); i++) {
            Thread.sleep(20);
        }
        channel = SocketChannel.open(UnixDomainSocketAddress.of(socket));
        exchange(HELLO, READY);
    }

    void ping() throws IOException {
        exchange(PING, PONG);
    }

    private void exchange(Kind kind, Kind expected) throws IOException {
        exchange(kind, expected, null);
    }

    Stats sync(Sync sample) throws IOException {
        return exchange(SYNC, STATS, sample).getStats();
    }

    private Frame exchange(Kind kind, Kind expected, Sync sample) throws IOException {
        var current = channel;
        var watchdog = Thread.startVirtualThread(() -> {
            try {
                Thread.sleep(3000);
                current.close();
            } catch (InterruptedException done) {
                Thread.currentThread().interrupt();
            } catch (IOException e) {
                System.err.println("Socket timeout cleanup failed " + e);
            }
        });
        try {
            var builder = Frame.newBuilder().setVersion(1).setWorld(world).setSession(session)
                    .setRequest(++request).setKind(kind);
            if (sample != null) builder.setSync(sample);
            var frame = builder.build();
            if (frame.getSerializedSize() > 4096) throw new IOException("Oversized request");
            var out = new DataOutputStream(Channels.newOutputStream(current));
            out.writeInt(frame.getSerializedSize());
            frame.writeTo(out);
            var in = new DataInputStream(Channels.newInputStream(current));
            int size = in.readInt();
            if (size <= 0 || size > 4096) throw new IOException("Invalid frame size " + size);
            byte[] data = new byte[size];
            in.readFully(data);
            var response = Frame.parseFrom(data);
            if (response.hasStats() != (expected == STATS) || !response.toBuilder().clearStats().build()
                    .equals(frame.toBuilder().clearSync().setKind(expected).build())) {
                throw new IOException("Invalid response for " + kind);
            }
            return response;
        } finally {
            watchdog.interrupt();
        }
    }

    @Override
    public void close() throws IOException {
        try {
            if (!process.isAlive()) throw new IOException("Core exited with code " + process.exitValue());
            if (channel == null || !channel.isOpen()) throw new IOException("Missing core connection");
            exchange(STOP, STOPPED);
            if (!process.waitFor(3, TimeUnit.SECONDS) || process.exitValue() != 0) {
                throw new IOException("Core did not exit cleanly");
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new IOException(e);
        } finally {
            if (process.isAlive()) {
                process.destroyForcibly();
                process.onExit().orTimeout(3, TimeUnit.SECONDS).join();
            }
            if (channel != null) channel.close();
            Files.deleteIfExists(socket);
            Files.deleteIfExists(directory);
        }
    }
}

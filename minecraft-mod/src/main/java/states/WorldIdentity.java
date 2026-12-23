package states;

import java.util.UUID;
import net.minecraft.core.HolderLookup;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.world.level.saveddata.SavedData;

final class WorldIdentity extends SavedData {
    final UUID id;
    long generation;

    private WorldIdentity(UUID id) {
        this.id = id;
    }

    static WorldIdentity get(ServerLevel level) {
        var factory = new Factory<>(() -> {
            var identity = new WorldIdentity(UUID.randomUUID());
            identity.setDirty();
            return identity;
        }, (tag, lookup) -> {
            var result = new WorldIdentity(tag.getUUID("World"));
            result.generation = tag.getLong("Generation");
            return result;
        });
        return level.getDataStorage().computeIfAbsent(factory, "sovereign_world");
    }

    @Override
    public CompoundTag save(CompoundTag tag, HolderLookup.Provider lookup) {
        tag.putUUID("World", id);
        tag.putLong("Generation", generation);
        return tag;
    }
}

package states;

import java.util.UUID;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.block.entity.BarrelBlockEntity;

// Server thread only. Slots 0 and 1 belong to one work order at a time.
// Foreign containers can still modify contents, so recheck before each move.
final class Warehouse {
    private static final String STORE = "sovereign_store";
    private static final String LOCK = "sovereign_order";
    private static final String STAGE = "sovereign_stage";
    private final BarrelBlockEntity bin;
    private final UUID order = UUID.randomUUID();
    private final int initial, slot;
    private final net.minecraft.world.item.ItemStack original;

    private Warehouse(BarrelBlockEntity bin, UUID worker, int slot) {
        this.bin = bin;
        this.slot=slot;
        original=bin.getItem(slot).copy();
        initial=original.getCount();
        var tag = bin.getPersistentData();
        if (!tag.hasUUID(STORE))
            tag.putUUID(STORE, UUID.randomUUID());
        tag.putUUID(LOCK, order);
        tag.putUUID("sovereign_worker", worker);
        tag.putInt("sovereign_initial", initial);
        tag.putInt("sovereign_slot",slot);
        tag.putLong("sovereign_until", bin.getLevel().getGameTime() + 620);
        mark(0);
    }

    static Warehouse reserve(BarrelBlockEntity bin, UUID worker) {
        return reserve(bin,worker,0);
    }
    static Warehouse reserve(BarrelBlockEntity bin, UUID worker, int slot) {
        if (bin.isRemoved() || bin.getLevel() == null) return null;
        expire(bin, bin.getLevel().getGameTime());
        if (bin.getPersistentData().contains(LOCK)) return null;
        boolean eligible = switch(slot) {
            case 0 -> MillRecipe.forInput(bin.getItem(0)) != null && bin.getItem(1).isEmpty();
            case 1 -> net.minecraft.core.registries.BuiltInRegistries.ITEM.getKey(bin.getItem(1).getItem())
                        .toString().equals("create:wheat_flour");
            case 2 -> bin.getItem(2).is(Items.BREAD);
            default -> false;
        };
        return eligible ? new Warehouse(bin, worker,slot) : null;
    }

    // Lazy expiry also works when a chunk was unloaded or a session ended.
    static void expire(BarrelBlockEntity bin, long now) {
        var tag = bin.getPersistentData();
        long until = tag.getLong("sovereign_until");
        if (!tag.hasUUID(LOCK) || (until > now && until - now <= 620)) return;
        int stage = tag.getInt(STAGE);
        tag.putUUID("sovereign_last_order", tag.getUUID(LOCK));
        tag.putInt("sovereign_unresolved", stage);
        tag.remove(LOCK);
        tag.putInt(STAGE, -20);
        bin.setChanged();
    }

    boolean owns(BarrelBlockEntity current) {
        var tag = bin.getPersistentData();
        if (bin.getLevel() == null) return false;
        expire(bin, bin.getLevel().getGameTime());
        return bin == current && !bin.isRemoved() && tag.hasUUID(LOCK) && order.equals(tag.getUUID(LOCK));
    }

    MillRecipe recipe() {
        return java.util.Objects.requireNonNull(MillRecipe.forInput(original));
    }

    boolean ready() {
        return owns(bin) && net.minecraft.world.item.ItemStack.matches(original,bin.getItem(slot))
            && (slot != 0 || bin.getItem(1).isEmpty());
    }

    void mark(int stage) {
        if (!owns(bin)) return;
        var tag = bin.getPersistentData();
        tag.putInt(STAGE, stage);
        if (stage == 4 || stage < 0) {
            tag.putUUID("sovereign_last_order", order);
            tag.remove(LOCK);
        }
        bin.setChanged();
    }

    void interrupt() {
        if (!owns(bin)) return;
        // Preserve the interruption receipt without reissuing items or holding slots.
        int stage = bin.getPersistentData().getInt(STAGE);
        if (stage > 0) bin.getPersistentData().putInt("sovereign_unresolved", stage);
        if (stage >= 0) mark(stage == 0 ? -1 : -10 - stage);
    }
}

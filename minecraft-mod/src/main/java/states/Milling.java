package states;

import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.entity.npc.Villager;
import net.minecraft.world.level.block.entity.BarrelBlockEntity;
import net.neoforged.neoforge.capabilities.Capabilities;

// One authorised batch per workcell, barrel immediately west of mill.
final class Milling {
    final Villager worker;
    final BlockPos mill;
    private int stage, ticks, slot;
    private final Warehouse reservation;
    private final MillRecipe recipe;
    private final long shift;
    private final net.minecraft.world.level.Level origin;
    Milling(Villager worker, BlockPos mill, Warehouse reservation) {
        this(worker,mill,reservation,0);
    }
    Milling(Villager worker, BlockPos mill, Warehouse reservation, long shift) {
        this.shift=shift;
        this.reservation = reservation;
        recipe = reservation.recipe();
        origin = worker.level();
        this.worker = worker;
        this.mill = mill.immutable();
    }
    boolean tick() {
        boolean stop = advance();
        if (stop) reservation.interrupt();
        return stop;
    }
    private boolean advance() {
        var world = worker.level();
        var store = mill.west();
        if (world != origin || !worker.isAlive() || ++ticks > 600 || !world.hasChunkAt(mill) || !world.hasChunkAt(store)
            || !(world.getBlockEntity(store) instanceof BarrelBlockEntity bin) || !reservation.owns(bin)
            || !BuiltInRegistries.BLOCK.getKey(world.getBlockState(mill).getBlock())
                .toString()
                .equals("create:millstone"))
            return true;
        var machine = world.getCapability(Capabilities.ItemHandler.BLOCK, mill, Direction.UP);
        if (machine == null)
            return true;
        var inv = worker.getInventory();
        var dest = stage == 0 || stage == 3 ? store : mill;
        if (!dest.closerToCenterThan(worker.position(), 2.5)) {
            if (ticks % 20 == 1)
                worker.getNavigation().moveTo(dest.getX() + 0.5, dest.getY(), dest.getZ() + 1.5, 0.6);
            return false;
        }
        switch (stage) {
            case 0 -> {
                for (int i = 0; i < machine.getSlots(); i++)
                    if (!machine.getStackInSlot(i).isEmpty())
                        return true;
                if (!reservation.ready())
                    return true;
                while (slot < inv.getContainerSize() && !inv.getItem(slot).isEmpty()) slot++;
                if (slot == inv.getContainerSize())
                    return true;
                inv.setItem(slot, bin.removeItem(0, 1));
                bin.setChanged();
                reservation.mark(++stage);
            }
            case 1 -> {
                var grain = inv.getItem(slot);
                if (MillRecipe.forInput(grain) != recipe || grain.getCount() != 1)
                    return true;
                if (!machine.insertItem(0, grain, true).isEmpty())
                    return false;
                var leftover = machine.insertItem(0, inv.removeItem(slot, 1), false);
                inv.setItem(slot, leftover);
                if (leftover.isEmpty())
                    reservation.mark(++stage);
            }
            case 2 -> {
                if (!inv.getItem(slot).isEmpty())
                    return true;
                for (int i = 1; i < machine.getSlots(); i++) {
                    var item = machine.extractItem(i, 64, true);
                    if (recipe.accepts(item)) {
                        inv.setItem(slot, machine.extractItem(i, item.getCount(), false));
                        reservation.mark(++stage);
                        break;
                    }
                }
            }
            case 3 -> {
                if (!bin.getItem(1).isEmpty())
                    return false;
                if (!recipe.accepts(inv.getItem(slot)))
                    return true;
                bin.setItem(1, inv.removeItem(slot, 64));
                bin.setChanged();
                reservation.mark(4);
                var tag = worker.getPersistentData();
                if (shift != 0) {
                    tag.putLong("sovereign_completed", shift);
                    tag.putString("sovereign_output", BuiltInRegistries.ITEM.getKey(bin.getItem(1).getItem()).toString());
                    tag.putInt("sovereign_units", bin.getItem(1).getCount());
                }
                tag.putLong("sovereign_deliveries", tag.getLong("sovereign_deliveries") + 1);
                return true;
            }
        }
        return false;
    }
}

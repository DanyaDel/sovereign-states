package states;

import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.entity.npc.Villager;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.block.entity.BarrelBlockEntity;
import net.neoforged.neoforge.capabilities.Capabilities;

// One authorised batch per workcell, barrel immediately west of mill.
final class Milling {
    final Villager worker;
    final BlockPos mill;
    private int stage, ticks, slot;
    Milling(Villager worker, BlockPos mill) {
        this.worker = worker;
        this.mill = mill.immutable();
    }
    boolean tick() {
        var world = worker.level();
        var store = mill.west();
        if (!worker.isAlive() || ++ticks > 600 || !world.hasChunkAt(mill) || !world.hasChunkAt(store)
            || !(world.getBlockEntity(store) instanceof BarrelBlockEntity bin)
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
                if (!bin.getItem(0).is(Items.WHEAT) || !bin.getItem(1).isEmpty())
                    return true;
                while (slot < inv.getContainerSize() && !inv.getItem(slot).isEmpty()) slot++;
                if (slot == inv.getContainerSize())
                    return true;
                inv.setItem(slot, bin.removeItem(0, 1));
                bin.setChanged();
                stage++;
            }
            case 1 -> {
                var grain = inv.getItem(slot);
                if (!grain.is(Items.WHEAT) || grain.getCount() != 1)
                    return true;
                if (!machine.insertItem(0, grain, true).isEmpty())
                    return false;
                var leftover = machine.insertItem(0, inv.removeItem(slot, 1), false);
                inv.setItem(slot, leftover);
                if (leftover.isEmpty())
                    stage++;
            }
            case 2 -> {
                if (!inv.getItem(slot).isEmpty())
                    return true;
                for (int i = 1; i < machine.getSlots(); i++) {
                    var item = machine.extractItem(i, 64, true);
                    if (!item.isEmpty()
                        && BuiltInRegistries.ITEM.getKey(item.getItem())
                            .toString()
                            .equals("create:wheat_flour")) {
                        inv.setItem(slot, machine.extractItem(i, item.getCount(), false));
                        stage++;
                        break;
                    }
                }
            }
            case 3 -> {
                if (!bin.getItem(1).isEmpty())
                    return false;
                if (!BuiltInRegistries.ITEM.getKey(inv.getItem(slot).getItem())
                        .toString()
                        .equals("create:wheat_flour"))
                    return true;
                bin.setItem(1, inv.removeItem(slot, 64));
                bin.setChanged();
                var tag = worker.getPersistentData();
                tag.putLong("sovereign_deliveries", tag.getLong("sovereign_deliveries") + 1);
                return true;
            }
        }
        return false;
    }
}

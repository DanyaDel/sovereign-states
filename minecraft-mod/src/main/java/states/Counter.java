package states;

import java.util.UUID;
import net.minecraft.core.BlockPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.entity.npc.Villager;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.entity.BarrelBlockEntity;
import states.wire.Sovereign.CounterSale;
import states.wire.Sovereign.Order;
import states.wire.Sovereign.SaleStatus;

// One experimental counter per server. No client-supplied receipt or item.
final class Counter {
    private Warehouse lock;
    private Villager resident;
    private Order order;
    private ItemStack expected;
    private long until;

    boolean start(ServerPlayer p, long id, long price, long firm, int stock) {
        if (order != null || !p.isCreative() || !p.hasPermissions(2)) return false;
        BlockPos at = p.blockPosition().below();
        if (!(p.level().getBlockEntity(at) instanceof BarrelBlockEntity bin)) return false;
        if (stock == 0 && !bin.getItem(0).is(net.minecraft.world.item.Items.WHEAT)) return false;
        var candidates = p.level().getEntitiesOfClass(Villager.class, p.getBoundingBox().inflate(4),
            v -> v.isAlive() && !v.isBaby());
        if (candidates.size() != 1) return false;
        resident = candidates.getFirst();
        lock = Warehouse.reserve(bin, resident.getUUID(),stock);
        if (lock == null) return false;
        expected = bin.getItem(stock).copy();
        until = p.level().getGameTime() + 600;
        var sale = CounterSale.newBuilder().setOperatorCreative(true).setId(id).setFirm(firm).setSlot(stock)
            .setStore(bin.getPersistentData().getUUID("sovereign_store").toString())
            .setSeller(resident.getStringUUID()).setPrice(price)
            .setProduct(BuiltInRegistries.ITEM.getKey(expected.getItem()).toString());
        order = Order.newBuilder().setSale(sale).setOperation(UUID.randomUUID().toString())
            .setActor(p.getStringUUID()).setX(at.getX()).setY(at.getY()).setZ(at.getZ())
            .setDim(p.level().dimension().location().toString()).build();
        if (SovereignStates.submit(order)) return true;
        clear();
        return false;
    }

    private void clear() {
        lock.interrupt();
        order = null;
        resident = null;
        lock = null;
        expected = null;
    }

    void tick(MinecraftServer server) {
        if (order != null && server.overworld().getGameTime() >= until) clear();
    }

    private void send(CounterSale.Step step) {
        order = order.toBuilder().setSale(order.getSale().toBuilder().setStep(step)).build();
        if (!SovereignStates.submit(order)) clear();
    }

    void reply(ServerPlayer p, Order sent, SaleStatus status) {
        if (order == null || !order.equals(sent)) return;
        var step = order.getSale().getStep();
        if (step == CounterSale.Step.DELIVER || step == CounterSale.Step.ABORT
            || status == SaleStatus.REJECTED || status == SaleStatus.CANCELLED
            || status == SaleStatus.SETTLED || status == SaleStatus.REVIEW) {
            clear();
            return;
        }
        var at = new BlockPos(order.getX(), order.getY(), order.getZ());
        if (p == null || !p.isAlive() || !p.isCreative() || !p.hasPermissions(2)
            || !resident.isAlive() || resident.level() != p.level() || !at.closerToCenterThan(resident.position(), 6)
            || !at.closerToCenterThan(p.position(), 3) || !p.level().hasChunkAt(at)
            || !(p.level().getBlockEntity(at) instanceof BarrelBlockEntity bin)
            || !lock.owns(bin) || !lock.ready() || !ItemStack.matches(expected, bin.getItem(order.getSale().getSlot()))) {
            send(CounterSale.Step.ABORT);
            return;
        }
        if (step == CounterSale.Step.FUND && status == SaleStatus.FUNDED) send(CounterSale.Step.LOCK);
        else if (step == CounterSale.Step.LOCK && status == SaleStatus.RESERVED) send(CounterSale.Step.PICKUP);
        else if (step == CounterSale.Step.PICKUP && status == SaleStatus.DISPATCHED) {
            int slot = p.getInventory().getFreeSlot();
            boolean meal=order.getSale().getSlot()==2;
            if (!meal && slot < 0) {
                send(CounterSale.Step.ABORT);
                return;
            }
            var item = bin.removeItem(order.getSale().getSlot(), 1);
            if(meal) {
                // Consume one physical loaf on delivery. Do not retain a second virtual inventory.
                item.shrink(1);
            } else {
                p.getInventory().setItem(slot, item);
                p.getInventory().setChanged();
            }
            bin.getPersistentData().putLong("sovereign_counter_delivery", order.getSale().getId());
            lock.mark(4);
            send(CounterSale.Step.DELIVER);
        } else clear();
    }
}

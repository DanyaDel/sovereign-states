package states;

import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.commands.Commands;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.bus.api.SubscribeEvent;
import net.neoforged.fml.common.EventBusSubscriber;
import net.neoforged.neoforge.client.event.ClientTickEvent;
import net.neoforged.neoforge.client.event.RegisterClientCommandsEvent;
import net.neoforged.neoforge.client.event.RegisterKeyMappingsEvent;

@EventBusSubscriber(modid = "sovereign_states", value = Dist.CLIENT)
public final class MapKeys {
    private static final KeyMapping OPEN = new KeyMapping("key.sovereign.map", -1, "Sovereign States");

    @EventBusSubscriber(modid = "sovereign_states", value = Dist.CLIENT)
    public static final class Register {
        @SubscribeEvent
        public static void keys(RegisterKeyMappingsEvent event) {
            event.register(OPEN);
        }
    }

    @SubscribeEvent
    public static void tick(ClientTickEvent.Post event) {
        while (OPEN.consumeClick()) open();
    }

    @SubscribeEvent
    public static void commands(RegisterClientCommandsEvent event) {
        event.getDispatcher().register(Commands.literal("citizen").executes(ctx -> {
            var c = Minecraft.getInstance();
            if (c.player == null || c.getSingleplayerServer() == null)
                return 0;
            var target = c.level
                             .getEntitiesOfClass(net.minecraft.world.entity.npc.Villager.class,
                                 c.player.getBoundingBox().inflate(32))
                             .stream()
                             .min(java.util.Comparator.comparingDouble(v -> v.distanceToSqr(c.player)));
            target.ifPresent(v -> c.execute(() -> c.setScreen(new CitizenScreen(v.getStringUUID()))));
            return target.isPresent() ? 1 : 0;
        }));
        event.getDispatcher().register(Commands.literal("wallet").executes(ctx -> {
            var c = Minecraft.getInstance();
            if (c.player == null || c.getSingleplayerServer() == null) return 0;
            c.execute(() -> c.setScreen(new WalletScreen()));
            return 1;
        }));
        event.getDispatcher().register(Commands.literal("atlas").executes(ctx -> open()));
    }

    @SubscribeEvent
    public static void interact(
        net.neoforged.neoforge.event.entity.player.PlayerInteractEvent.EntityInteract event) {
        if (event.getLevel().isClientSide && event.getEntity().isShiftKeyDown()
            && event.getTarget() instanceof net.minecraft.world.entity.npc.Villager v
            && Minecraft.getInstance().getSingleplayerServer() != null) {
            event.setCanceled(true);
            event.setCancellationResult(net.minecraft.world.InteractionResult.SUCCESS);
            Minecraft.getInstance().setScreen(new CitizenScreen(v.getStringUUID()));
        }
    }

    private static int open() {
        var client = Minecraft.getInstance();
        if (client.player == null || client.getSingleplayerServer() == null)
            return 0;
        client.execute(() -> client.setScreen(new AtlasScreen(client.player)));
        return 1;
    }
}

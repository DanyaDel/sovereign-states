package states;

import com.mojang.logging.LogUtils;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.AccessibilityOnboardingScreen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.neoforged.api.distmarker.Dist;
import net.neoforged.bus.api.SubscribeEvent;
import net.neoforged.fml.common.EventBusSubscriber;
import net.neoforged.neoforge.client.event.ClientTickEvent;

@EventBusSubscriber(modid = "sovereign_states", value = Dist.CLIENT)
public final class ClientSmoke {
    @SubscribeEvent
    public static void onTick(ClientTickEvent.Post event) {
        Minecraft client = Minecraft.getInstance();
        if (client.getOverlay() == null && (client.screen instanceof TitleScreen
                || client.screen instanceof AccessibilityOnboardingScreen)) {
            LogUtils.getLogger().info("Client smoke passed at {}", client.screen.getClass().getName());
            client.stop();
        }
    }
}

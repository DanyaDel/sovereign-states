package states;

import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

// Verified primary outputs in Create 6.0.10. Create alone executes the recipe.
enum MillRecipe {
    FLOUR(Items.WHEAT, "create:wheat_flour"),
    GRAVEL(Items.COBBLESTONE, "minecraft:gravel"),
    RED_SAND(Items.TERRACOTTA, "minecraft:red_sand");

    private final Item input;
    private final String output;

    MillRecipe(Item input, String output) {
        this.input = input;
        this.output = output;
    }

    static MillRecipe forInput(ItemStack stack) {
        for (var recipe : values())
            if (stack.is(recipe.input)) return recipe;
        return null;
    }

    boolean accepts(ItemStack stack) {
        return !stack.isEmpty() && BuiltInRegistries.ITEM.getKey(stack.getItem()).toString().equals(output);
    }
}

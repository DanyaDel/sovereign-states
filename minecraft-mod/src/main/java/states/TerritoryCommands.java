package states;

import static com.mojang.brigadier.arguments.StringArgumentType.getString;

import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.network.chat.Component;
import states.wire.Sovereign.Order;

final class TerritoryCommands {
    static void attach(LiteralArgumentBuilder<CommandSourceStack> root) {
        root.then(Commands.literal("mill").requires(s -> s.hasPermission(2)).executes(ctx -> {
            var p = ctx.getSource().getPlayerOrException();
            if (!p.isCreative() || !SovereignStates.ready())
                return 0;
            var villagers = p.level().getEntitiesOfClass(
                net.minecraft.world.entity.npc.Villager.class, p.getBoundingBox().inflate(4));
            for (var v : villagers)
                if (SovereignStates.population().mill(v, p.blockPosition().below()))
                    return 1;
            return 0;
        }));
        root.then(Commands.literal("apply").then(
            Commands.argument("nation", com.mojang.brigadier.arguments.LongArgumentType.longArg(1))
                .executes(ctx
                    -> submit(ctx.getSource(),
                        Order.newBuilder().setApply(true).setJoin(ctx.getArgument("nation", Long.class))))));
        root.then(Commands.literal("admit")
                .requires(s -> s.hasPermission(2))
                .then(Commands.argument("nation", com.mojang.brigadier.arguments.LongArgumentType.longArg(1))
                        .then(Commands
                                .argument("player", net.minecraft.commands.arguments.EntityArgument.player())
                                .executes(ctx
                                    -> submit(ctx.getSource(),
                                        Order.newBuilder()
                                            .setAdmit(true)
                                            .setJoin(ctx.getArgument("nation", Long.class))
                                            .setApplicant(net.minecraft.commands.arguments.EntityArgument
                                                    .getPlayer(ctx, "player")
                                                    .getStringUUID()))))));
        root.then(Commands.literal("school")
                .requires(s -> s.hasPermission(2))
                .then(Commands.argument("teacher", com.mojang.brigadier.arguments.LongArgumentType.longArg(1))
                        .executes(ctx -> {
                            var p = ctx.getSource().getPlayerOrException();
                            if (!p.level()
                                    .getBlockState(p.blockPosition().below())
                                    .is(net.minecraft.world.level.block.Blocks.LECTERN)
                                && !p.level()
                                    .getBlockState(p.blockPosition())
                                    .is(net.minecraft.world.level.block.Blocks.LECTERN)) {
                                ctx.getSource().sendFailure(Component.literal("Stand on a lectern"));
                                return 0;
                            }
                            return submit(ctx.getSource(),
                                Order.newBuilder().setTeacher(ctx.getArgument("teacher", Long.class)));
                        })));
        root.then(Commands.literal("here").executes(ctx -> {
            var p = ctx.getSource().getPlayerOrException();
            var t = SovereignStates.tile(
                p.level().dimension().location().toString(), p.chunkPosition().x, p.chunkPosition().z);
            Long nation = SovereignStates.citizenship(p.getStringUUID());
            p.sendSystemMessage(Component.literal(
                (t == null ? "Unsurveyed"
                           : "Jurisdiction #" + t.getJurisdiction() + " " + t.getState() + " / "
                            + t.getIdeology() + " / district #" + t.getMunicipality())
                + " | Citizenship "
                + (nation == null     ? "pending"
                        : nation == 0 ? "none"
                                      : "#" + nation)));
            return 1;
        }));
        root.then(Commands.literal("settle").then(Commands.argument("name", StringArgumentType.greedyString())
                .executes(ctx
                    -> submit(ctx.getSource(),
                        Order.newBuilder().setSettle(true).setName(getString(ctx, "name"))))));
        root.then(Commands.literal("join")
                .requires(s -> s.hasPermission(2))
                .then(Commands.argument("id", com.mojang.brigadier.arguments.LongArgumentType.longArg(1))
                        .executes(ctx
                            -> submit(ctx.getSource(),
                                Order.newBuilder().setJoin(ctx.getArgument("id", Long.class))))));
        root.then(Commands.literal("found")
                .requires(s -> s.hasPermission(2))
                .then(Commands.argument("ideology", StringArgumentType.word())
                        .then(Commands.argument("polity", StringArgumentType.word())
                                .then(Commands.argument("rgb", StringArgumentType.word())
                                        .then(Commands.argument("name", StringArgumentType.greedyString())
                                                .executes(ctx -> {
                                                    var rgb = getString(ctx, "rgb");
                                                    if (!rgb.matches("[0-9a-fA-F]{6}")) {
                                                        ctx.getSource().sendFailure(
                                                            Component.literal("RGB: RRGGBB"));
                                                        return 0;
                                                    }
                                                    return submit(ctx.getSource(),
                                                        Order.newBuilder()
                                                            .setColor(Integer.parseInt(rgb, 16))
                                                            .setName(getString(ctx, "name"))
                                                            .setIdeology(getString(ctx, "ideology"))
                                                            .setPolity(getString(ctx, "polity")));
                                                }))))));
    }

    private static int submit(CommandSourceStack source, Order.Builder order) throws CommandSyntaxException {
        var p = source.getPlayerOrException();
        var request = order.setOperation(java.util.UUID.randomUUID().toString())
                          .setActor(p.getStringUUID())
                          .setDim(p.level().dimension().location().toString())
                          .setX(p.getBlockX())
                          .setY(p.getBlockY())
                          .setZ(p.getBlockZ())
                          .build();
        if ((!request.getSettle() && !request.getApply() && (!source.hasPermission(2) || !p.isCreative()))
            || p.isSpectator() || request.getSerializedSize() > 512 || !SovereignStates.submit(request)) {
            source.sendFailure(Component.literal("Check permissions, request size and Core availability"));
            return 0;
        }
        return 1;
    }
}

package states;

import static com.mojang.brigadier.arguments.StringArgumentType.getString;

import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.network.chat.Component;
import states.wire.Sovereign.Order;
import states.wire.Sovereign.CompanyCommand;
import states.wire.Sovereign.Money;
import com.mojang.brigadier.arguments.LongArgumentType;
import net.minecraft.commands.arguments.EntityArgument;

final class TerritoryCommands {
    static void attach(LiteralArgumentBuilder<CommandSourceStack> root) {
        root.then(Commands.literal("warehouse").requires(s -> s.hasPermission(2)).executes(ctx -> {
            var p = ctx.getSource().getPlayerOrException();
            if (!(p.level().getBlockEntity(p.blockPosition().below())
                    instanceof net.minecraft.world.level.block.entity.BarrelBlockEntity bin)) return 0;
            Warehouse.expire(bin, p.level().getGameTime());
            var tag = bin.getPersistentData();
            p.sendSystemMessage(Component.literal("Warehouse stage " + tag.getInt("sovereign_stage")
                + " locked " + tag.contains("sovereign_order") + " interrupted "
                + tag.getInt("sovereign_unresolved") + " input " + bin.getItem(0).getCount()
                + " output " + bin.getItem(1).getCount()));
            return 1;
        }));
        root.then(Commands.literal("testbuy").requires(s -> s.hasPermission(2))
            .then(Commands.argument("id", LongArgumentType.longArg(1))
                .then(Commands.argument("price", LongArgumentType.longArg(1))
                    .executes(c -> SovereignStates.purchase(c.getSource().getPlayerOrException(),
                        c.getArgument("id", Long.class), c.getArgument("price", Long.class)) ? 1 : 0))));
        var company = Commands.literal("company");
        for (String item : new String[]{"flour","bread"}) {
            company.then(Commands.literal(item).requires(s -> s.hasPermission(2))
                .then(Commands.argument("firm",LongArgumentType.longArg(1))
                    .then(Commands.argument("order",LongArgumentType.longArg(1))
                        .then(Commands.argument("price",LongArgumentType.longArg(1))
                            .executes(c -> SovereignStates.purchase(c.getSource().getPlayerOrException(),
                                c.getArgument("order",Long.class),c.getArgument("price",Long.class),
                                c.getArgument("firm",Long.class),item.equals("bread")?2:1) ? 1:0)))));
        }
        company.then(Commands.literal("register").then(Commands.argument("name", StringArgumentType.greedyString())
            .executes(c -> submit(c.getSource(), Order.newBuilder().setName(getString(c, "name"))
                .setCompany(CompanyCommand.getDefaultInstance())))));
        company.then(Commands.literal("mill_shift").requires(s -> s.hasPermission(2))
            .then(Commands.argument("company",LongArgumentType.longArg(1))
                .then(Commands.argument("wage",LongArgumentType.longArg(1)).executes(c -> {
                    var p=c.getSource().getPlayerOrException();
                    var at=p.blockPosition().below();
                    var level=p.level();
                    if (!p.isCreative() || !level.hasChunkAt(at.west())
                        || !net.minecraft.core.registries.BuiltInRegistries.BLOCK.getKey(level.getBlockState(at).getBlock())
                            .toString().equals("create:millstone")
                        || !(level.getBlockEntity(at.west()) instanceof net.minecraft.world.level.block.entity.BarrelBlockEntity bin)
                        || MillRecipe.forInput(bin.getItem(0)) == null || !bin.getItem(1).isEmpty()) return 0;
                    var tag=bin.getPersistentData();
                    Warehouse.expire(bin, level.getGameTime());
                    if(tag.contains("sovereign_order")) return 0;
                    if (!tag.hasUUID("sovereign_store")) {
                        tag.putUUID("sovereign_store",java.util.UUID.randomUUID());
                        bin.setChanged();
                    }
                    return submit(c.getSource(),Order.newBuilder().setCompany(CompanyCommand.newBuilder()
                        .setMillInput(net.minecraft.core.registries.BuiltInRegistries.ITEM.getKey(bin.getItem(0).getItem()).toString())
                        .setAction(CompanyCommand.Action.MILL_SHIFT).setId(c.getArgument("company",Long.class))
                        .setAmount(c.getArgument("wage",Long.class)).setStore(tag.getUUID("sovereign_store").toString())));
                }))));
        for (var action : CompanyCommand.Action.values()) {
            if (action == CompanyCommand.Action.MILL_SHIFT || action == CompanyCommand.Action.UNRECOGNIZED || action == CompanyCommand.Action.REGISTER) continue;
            var id = Commands.argument("company", LongArgumentType.longArg(1));
            if (action == CompanyCommand.Action.DEPOSIT || action == CompanyCommand.Action.WITHDRAW) {
                id.then(Commands.argument("tx", LongArgumentType.longArg(1))
                    .then(Commands.argument("amount", LongArgumentType.longArg(1)).executes(c ->
                        submit(c.getSource(), Order.newBuilder().setCompany(CompanyCommand.newBuilder()
                            .setAction(action).setId(c.getArgument("company", Long.class))
                            .setTransaction(c.getArgument("tx", Long.class))
                            .setAmount(c.getArgument("amount", Long.class)))))));
            } else {
                id.executes(c -> submit(c.getSource(), Order.newBuilder().setCompany(CompanyCommand.newBuilder()
                    .setAction(action).setId(c.getArgument("company", Long.class)))));
            }
            company.then(Commands.literal(action.name().toLowerCase(java.util.Locale.ROOT)).then(id));
        }
        root.then(company);
        var money = Commands.literal("money");
        money.then(Commands.literal("statement").executes(c -> submit(c.getSource(),
            Order.newBuilder().setName("wallet").setMoney(Money.getDefaultInstance()))));
        money.then(Commands.literal("balance").executes(c -> submit(c.getSource(),
            Order.newBuilder().setMoney(Money.getDefaultInstance()))));
        for (var action : new Money.Action[]{Money.Action.ISSUE, Money.Action.BURN,
                 Money.Action.PAY, Money.Action.HOLD}) {
            var cmd = Commands.literal(action.name().toLowerCase(java.util.Locale.ROOT));
            boolean admin = action == Money.Action.ISSUE || action == Money.Action.BURN;
            if (admin) cmd.requires(s -> s.hasPermission(2));
            var amount = Commands.argument("amount", LongArgumentType.longArg(1)).executes(c -> {
                var m = Money.newBuilder().setAction(action).setAmount(c.getArgument("amount", Long.class));
                long id = c.getArgument("id", Long.class);
                if (action == Money.Action.HOLD) m.setReservation(id);
                else m.setTransaction(id);
                if (!admin) m.setRecipient(EntityArgument.getPlayer(c, "recipient").getStringUUID());
                return submit(c.getSource(), Order.newBuilder().setMoney(m));
            });
            var id = Commands.argument("id", LongArgumentType.longArg(1));
            if (admin) id.then(amount);
            else id.then(Commands.argument("recipient", EntityArgument.player()).then(amount));
            money.then(cmd.then(id));
        }
        for (var action : new Money.Action[]{Money.Action.INSPECT_TRADE, Money.Action.CONFIRM_DELIVERY,
                Money.Action.WAIVE_PAYMENT}) {
            money.then(Commands.literal(action.name().toLowerCase(java.util.Locale.ROOT))
                .then(Commands.argument("trade", LongArgumentType.longArg(1))
                    .executes(c -> submit(c.getSource(), Order.newBuilder().setMoney(Money.newBuilder()
                        .setAction(action).setReservation(c.getArgument("trade", Long.class)))))));
        }
        money.then(Commands.literal("cancel").then(Commands.argument("hold", LongArgumentType.longArg(1))
            .executes(c -> submit(c.getSource(), Order.newBuilder().setMoney(Money.newBuilder()
                .setAction(Money.Action.CANCEL).setReservation(c.getArgument("hold", Long.class)))))));
        money.then(Commands.literal("capture").then(Commands.argument("hold", LongArgumentType.longArg(1))
            .then(Commands.argument("id", LongArgumentType.longArg(1))
                .executes(c -> submit(c.getSource(), Order.newBuilder().setMoney(Money.newBuilder()
                    .setAction(Money.Action.CAPTURE).setReservation(c.getArgument("hold", Long.class))
                    .setTransaction(c.getArgument("id", Long.class))))))));
        root.then(money);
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
        if (order.hasMoney()) {
            boolean admin = source.hasPermission(2) && p.isCreative();
            var action = order.getMoney().getAction();
            if ((action == Money.Action.ISSUE || action == Money.Action.BURN) && !admin) return 0;
            order.getMoneyBuilder().setOperatorCreative(admin);
        }
        var request = order.setOperation(java.util.UUID.randomUUID().toString())
                          .setActor(p.getStringUUID())
                          .setDim(p.level().dimension().location().toString())
                          .setX(p.getBlockX())
                          .setY(p.getBlockY())
                          .setZ(p.getBlockZ())
                          .build();
        if ((!request.hasCompany() && !request.hasMoney() && !request.getSettle() && !request.getApply() && (!source.hasPermission(2) || !p.isCreative()))
            || p.isSpectator() || request.getSerializedSize() > 512 || !SovereignStates.submit(request)) {
            source.sendFailure(Component.literal("Check permissions, request size and Core availability"));
            return 0;
        }
        return 1;
    }
}

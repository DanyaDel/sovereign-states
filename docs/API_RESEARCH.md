# Исследование API · 0.0 · 22.12.2026

Цель — Minecraft Java 1.21.1, Java 21, официальные имена Mojang. Изучены [MDK](https://github.com/NeoForgeMDKs/MDK-1.21.1-ModDevGradle), [исходники NeoForge 21.1.268](https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.268/neoforge-21.1.268-sources.jar) и патчи userdev. ModDevGradle 2.0.151, Gradle 9.2.1. Идентификатор загрузчика в зависимостях — neoforge. Мод sovereign_states использует @Mod и NeoForge.EVENT_BUS.addListener для ServerStartedEvent и ServerStoppingEvent. GameTestHolder регистрирует GameTest, PrefixGameTestTemplate(false) отключает префикс класса. Мод намеренно ограничен проверяемой версией NeoForge.

## Состав

Для каждого файла сверены Modrinth version_file по SHA-1, META-INF/neoforge.mods.toml, вложенные JAR и публичные сигнатуры javap. [Контрольные суммы](../devpack/sha256sums) идентифицируют конкретные файлы. Минимумы ниже заявлены авторами. Нижние границы отдельно не запускались.

| Файл и mod ID | NeoForge от | Требования и поставка |
|---|---|---|
| [Create 6.0.10](https://modrinth.com/version/UjX6dr61) create | 21.1.219 | Flywheel [1.0.0,2.0), Ponder ≥1.0.82. Внутри Flywheel 1.0.6, Ponder 1.0.82+mc1.21.1 и Registrate MC1.21-1.3.0+67 |
| [Sable 2.0.6](https://modrinth.com/version/fg9dTRz9) sable | 21.1.228 | При наличии Create [6.0.10,6.1.0), Flywheel ≥1.0.6. Внутри sable_rapier 2.0.6, sablecompanion 1.6.0 и veil 4.3.2 |
| [Aeronautics 1.3.3](https://modrinth.com/version/demX2roU) aeronautics_bundled | 21.1.247 | Внутри aeronautics, offroad, simulated 1.3.3. Требуют Create ≥6.0.10, Sable [2.0.0,3.0.0). Первые два требуют simulated ≥1.3.3, тот требует Flywheel ≥1.0.6 |
| [Loconautics 0.1.4BETA](https://modrinth.com/version/UFlwCsft) loconautics | 21.1 | Create ≥6.0, Sable ≥2.0.5, simulated ≥1.3. Опциональны railways, createbigcannons, burnt, veil и computercraft |
| [Electro Energetics 1.21.1-1.1.4](https://modrinth.com/version/ZMfRgLy5) electroenergetics | 21.1.174 | Create [6.0.7,6.1.0), встроен sablecompanion 1.6.0 |

Вложенные минимумы NeoForge у Flywheel 21.1.66, Ponder 21.1.206, Sable Companion 21.1.80 и Veil 21.1.1. Veil включает glsl-processor 0.2.3 и molang-compiler 3.1.1.19. Сборка требует минимум 21.1.247 по декларациям. Контрольные точки обновления — двойная поставка Companion (Sable исключает версии выше 1.6.0), нативная физика Rapier, mixin и рендер Veil. Sable исключает ScalableLux и Sodium ниже 0.8.12-alpha.2+mc1.21.1. Veil исключает Rubidium, Embeddium и Celeritas. Create исключает Radium и Palladium. Другие моды Prism в тест не включены.

## Границы API

- [Create, Git-Hash из JAR](https://github.com/Creators-of-Create/Create/blob/ac0c444d9828da3453ae8cc65338e8de063286fb/src/main/java/com/simibubi/create/content/kinetics/base/KineticBlockEntity.java). KineticBlockEntity.getSpeed() возвращает float, включая ноль при перегрузке или заморозке. getTheoreticalSpeed() читает поле скорости. calculateStressApplied() не измеряет выпуск товаров. В com.simibubi.create.content.schematics.SchematicPrinter доступны boolean shouldPlaceCurrent(Level) и boolean advanceCurrentPos(). Это внутренние классы. Для строительства нужны проверка прав, резерв материалов, исполнение на сервере и проверка результата.
- [Sable, тег NeoForge 2.0.6](https://github.com/ryanhcode/sable/blob/ad8b4d377741fbd923f4d863b2cf9e462daff9a6/common/src/main/java/dev/ryanhcode/sable/api/SubLevelAssemblyHelper.java). SubLevelAssemblyHelper.assembleBlocks(ServerLevel, BlockPos, Iterable<BlockPos>, BoundingBox3ic) выделяет ServerSubLevel и переносит блоки в plot. SubLevel.logicalPose() и getUniqueId() дают позу и UUID. Нужен активный контейнер уровня. Вызывать только в контролируемой области.
- [Aeronautics](https://github.com/Creators-of-Aeronautics/Simulated-Project). Во вложенном aeronautics класс dev.eriksonn.aeronautics.content.blocks.propeller.small.smart_propeller.SmartPropellerBlockEntity содержит double getConfigThrust(), double getConfigAirflow(), float getHingeAngle(Direction.Axis, float). Конфигурация тяги не гарантирует фактическую силу. Автопилот, стыковка и аварийная посадка не подтверждены.
- [Loconautics](https://github.com/Lyccoriis/Create-Loconautics). com.lycoris.loconautics.content.analogcontroller.AnalogControllerBlockEntity предоставляет double cruiseSpeed(), int getSteerInput(), boolean isScheduleControlled(). Управление составом, станции, сцепки и погрузка требуют отдельных опытов.
- [Electro Energetics](https://github.com/george8188625/Create-Electro-Energetics). com.george_vi.electroenergetics.content.electric_motor.ElectricMotorBlockEntity содержит float getGeneratedSpeed() и float calculateAddedStressCapacity(). Учёт энергии, сетевые потери и тарифы этими методами не проверяются.

У последних трёх проектов точный тег по номеру не найден. Источник сигнатур — байткод релиза. Публичность метода не гарантирует стабильность. При обновлении сохранять предыдущий список файлов, сравнивать javap и запускать тесты до перехода на новые версии.

## Распространение

По вложенным лицензиям Create и Aeronautics разделяют MIT для кода и All Rights Reserved для ресурсов. Loconautics указывает такое же разделение в TOML. Electro Energetics указывает MIT. У Sable [PolyForm Shield 1.0.0](https://polyformproject.org/licenses/shield/1.0.0/) с ограничением конкурирующего использования. У Veil заявлена LGPLv3. Условия вложенных библиотек проверяются отдельно до публикации. В репозитории храним ссылки и хеши, сторонние моды и их ресурсы не распространяем.

## Loconautics 0.1.4BETA · проверка 23.12.2026

В data/loconautics/data_maps/block/ghost_wheel.json находятся 48 записей. Из них 14 принадлежат railways, 31 — create_bb. Эти пространства имён отсутствуют в фиксированном наборе. Загрузчик сообщает ERROR отдельно для каждой неразрешённой ссылки. В полном и минимальном профилях отсутствуют те же 45 блоков. Ресурсы JAR не редактировались.

Байткод com.lycoris.loconautics.trainphysics.wheels.GhostWheelProfiles.limitsOf(BlockState, CompoundTag) читает Holder.getData(TYPE), при отсутствии профиля возвращает GhostWheelProfile.DEFAULT_LIMITS, при наличии размера читает параметр из NBT. [GameTest](../minecraft-mod/src/smoke/java/states/PackTest.java) требует ненулевые данные всех трёх оставшихся профилей. Для create:small_bogey, create:large_bogey и loconautics:boiler_bogey подтверждены yaw/pitch/roll 12.5/12.5/5 и damping 4. Для TrainWheels=2 у boiler_bogey получены 7/7/4. Проверен fallback на камне.

Итог — недоступны сопоставления с отсутствующими блоками. Остальная карта загружается и обработчик размеров работает. Испытание не проверяет движение поезда, сцепки, физическую устойчивость и совместимость с установленными Railways или create_bb. Добавлять моды только ради очистки журнала оснований нет.

## 0.1.0 · сверка по JAR NeoForge 21.1.268

Проверены сигнатуры SavedData.Factory, DimensionDataStorage.computeIfAbsent, MinecraftServer.getTickTimesNanos и isPaused, события ServerTickEvent.Post, LevelEvent.Save и RegisterCommandsEvent. WorldIdentity записывает UUID в отдельный SavedData. Probe снимает массив длительностей завершённых тиков из встроенного сервера. Выборки и ограничения описаны в PERFORMANCE.md. Версии модов 0.0.1 сохранены.

### Обследование 1.21.1 / NeoForge 21.1.268
Проверено javap и компиляцией. ServerLevel.isVillage и getPoiManager отражают активность POI, жители могут уйти, а рабочие места исчезнуть. Для стабильной регистрации используем ChunkAccess.getAllStarts, StructureTags.VILLAGE и первую часть валидной структуры. Якорь в стартовом чанке (при выходе центра за его пределы используем центр чанка). Самодельные деревни без структуры требуют ручной регистрации. Сервер рассматривает до 6 позиций за тик в квадрате 17×17 вокруг игроков через getChunkNow. Карта показывает обследование загруженной окрестности, без проверки прямой видимости. Высота и жидкость берутся в центре чанка. Новый мир пуст, старые синтетические записи 0.1 не проецируются на карту.

### Population
В бинарнике NeoForge 21.1.268 проверены EntityJoinLevelEvent.loadedFromDisk, EntityLeaveLevelEvent, Entity.RemovalReason, BabyEntitySpawnEvent, Villager.getBrain. Адаптер читает HOME, JOB_SITE, MEETING_POINT, LAST_WORKED_AT_POI, NEAREST_HOSTILE и WALK_TARGET. Для поиска жилья оставляем ванильную регистрацию POI, новое место не резервируем вручную. Механизм Brain и расписание работы продолжают действовать. При отсутствии цели маршрута LOD 0 может задать WalkTarget в пределах 32 блоков. В режиме ожидания внешние действия не имитируются.

Raider.registerGoals, canJoinRaid, getCurrentRaid и hasActiveRaid проверены через javap. Наблюдение разбойников включается свойством JVM -Dsovereign.raiders=true. Адаптер не вмешивается в цели боя, лидерство, принадлежность к рейду и ванильную враждебность.

### Помол в Create 6.0.10
В JAR проверены MillstoneBlock.hasShaftTowards (DOWN), MillstoneBlockEntity.MillstoneInventoryHandler, capability блока и data/create/recipe/milling/wheat.json. Одна пшеница даёт wheat_flour, возможны дополнительные мука и семена. Только разрешённое рабочее место в creative, бочка западнее жернова, вход в слоте 0, выход в 1. Команда /sovereign mill при стоянии на жернове выбирает взрослого жителя поблизости. Обработку выполняет сам Create. Перенос использует реальный слот инвентаря жителя. Лимит 600 тиков, при прерывании содержимое остаётся у текущего физического владельца. Семена остаются в выходном инвентаре, для нового задания его надо освободить.

Уточнение по рождению. В javap -p -c для VillagerMakeLove.breed в 1.21.1 вызова BabyEntitySpawnEvent нет. После getBreedOffspring родителям ставится возраст 6000, ребёнку −24000, затем он добавляется на позиции первого родителя. Адаптер проверяет эти признаки и BREED_TARGET первого родителя при появлении в загруженном мире. При недостаточных данных ребёнок получает собственный ID без предположений о родстве. Для модов, отправляющих BabyEntitySpawnEvent, обрабатывается также это событие.

GroundPathNavigation.canUpdatePath требует контакт с землёй, жидкость или транспорт. В изолированной проверке семьи взрослые находятся на проверенных блоках травы. Для расчёта пути к изголовью перед ванильным поведением тест активирует ИИ и устанавливает флаг контакта с поверхностью. Для обычных сущностей мод эти флаги не изменяет.

## 0.4.0 · Millstone

В локальном create-1.21.1-6.0.10.jar проверены data/create/recipe/milling/{wheat,cobblestone,terracotta}.json. Для пшеницы processing_time равен 150, базовый выход составляет одну муку, дополнительно возможны две муки и семена с шансом 0,25 для каждого дополнительного результата. Булыжник даёт один гравий при processing_time 250, терракота даёт один красный песок при 200. Эти значения не задают длительность смены в игровых тиках. Выход считывается через ItemHandler. Семена остаются в механизме и могут потребовать извлечения перед новым запуском.

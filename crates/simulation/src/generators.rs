//! Generators use up energy cells, and determine who owns their sector. They may also have some upgrades, which need goods of
//! their own. What these upgrades do is up to whoever asks for [SectorUpgrades](common::sector_upgrades::SectorUpgrades).

use bevy::app::{App, Plugin};
use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::{
    Commands, Entity, FixedUpdate, Has, IntoScheduleConfigs, MessageReader, MessageWriter, Query,
    Res, With, warn,
};
use common::commands::{
    ChangeGeneratorUpgradesCommand, GeneratorUpgradeChange, SupplyGeneratorCommand,
};
use common::components::shipyard::Shipyard;
use common::components::{Generator, InSector, Owner, SectorContents, Station, UpgradeState};
use common::constants::MILLISECONDS_PER_MINUTE;
use common::energy_demand::EnergyDemand;
use common::events::{
    GeneratorWasSuppliedEvent, InventoryForProductionChangedEvent, StationModulesChangedEvent,
};
use common::simulation_time::{Milliseconds, SimulationTime};
use common::system_sets::SimulationSystems;
use common::types::entity_wrappers::SectorEntity;
use common::upgrade_rules::UpgradeRules;
use economy::{BuyOrders, Inventory, TradeOrder};
use game_data::{ENERGY_CELL_ITEM_ID, ItemId, ItemManifest};
use std::collections::{BTreeMap, BTreeSet};

pub struct GeneratorPlugin;
impl Plugin for GeneratorPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<GeneratorWasSuppliedEvent>()
            .add_message::<SupplyGeneratorCommand>()
            .add_message::<ChangeGeneratorUpgradesCommand>()
            .add_message::<StationModulesChangedEvent>()
            .add_message::<InventoryForProductionChangedEvent>()
            .add_systems(
                FixedUpdate,
                (
                    change_suppliers,
                    change_upgrades,
                    update_storage,
                    claim_sectors,
                    consume_energy_cells,
                    run_upgrades,
                )
                    .chain()
                    .in_set(GeneratorSystems)
                    .in_set(SimulationSystems::Production),
            );
    }
}

/// Decides who owns which sector. Part of [SimulationSystems::Production], and needs to be done before stations start
/// to work on anything.
#[derive(bevy::prelude::SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct GeneratorSystems;

fn change_suppliers(
    mut messages: MessageReader<SupplyGeneratorCommand>,
    mut generators: Query<(&mut Generator, Option<&Owner>)>,
) {
    for message in messages.read() {
        let Ok((mut generator, owner)) = generators.get_mut(message.generator.into()) else {
            continue;
        };
        if owner.is_some_and(|x| x.faction_id != message.faction) {
            continue;
        }
        if message.is_enabled {
            generator.suppliers.insert(message.faction);
        } else {
            generator.suppliers.remove(&message.faction);
        }
    }
}

/// Goods which were already delivered stay inside the generator, in case the same upgrade is added again.
fn change_upgrades(
    mut messages: MessageReader<ChangeGeneratorUpgradesCommand>,
    mut generators: Query<(
        &mut Generator,
        &InSector<Generator>,
        &Owner,
        &mut Inventory,
        &mut BuyOrders,
    )>,
    rules: UpgradeRules,
    demand: EnergyDemand,
) {
    for message in messages.read() {
        let Ok((mut generator, sector, owner, mut inventory, mut buy_orders)) =
            generators.get_mut(message.generator.into())
        else {
            continue;
        };
        if owner.faction_id != message.faction {
            continue;
        }
        let sector = sector.sector();
        match message.change {
            GeneratorUpgradeChange::Add { upgrade, ore } => {
                let installed = &generator.upgrades;
                let result = rules.check(sector, installed, &upgrade);
                let result = result.and(rules.check_ore(sector, installed, &upgrade, ore));
                if let Err(error) = result {
                    warn!("Unable to add an upgrade to a generator: {error}");
                    continue;
                }
                generator.upgrades.add(upgrade, ore);
            }
            GeneratorUpgradeChange::Remove { upgrade } => generator.upgrades.remove(&upgrade),
        }
        demand.update_storage(sector, &generator, false, &mut inventory, &mut buy_orders);
    }
}

/// Every new module makes the generator of its sector need more energy cells, and most of its upgrades as well.
fn update_storage(
    mut changed_stations: MessageReader<StationModulesChangedEvent>,
    stations: Query<&InSector<Station>>,
    sectors: Query<&SectorContents<Generator>>,
    mut generators: Query<(&Generator, &mut Inventory, &mut BuyOrders, Has<Owner>)>,
    demand: EnergyDemand,
) {
    for message in changed_stations.read() {
        let Ok(sector) = stations.get(message.station.into()).map(|x| x.sector()) else {
            continue;
        };
        for generator in sectors.get(sector.into()).iter().flat_map(|x| x.iter()) {
            if let Ok((generator, mut inventory, mut buy_orders, has_owner)) =
                generators.get_mut(generator.into())
            {
                demand.update_storage(
                    sector,
                    generator,
                    !has_owner,
                    &mut inventory,
                    &mut buy_orders,
                );
            }
        }
    }
}

/// Whoever delivers energy cells to a dormant generator owns the sector from now on, including all the stations inside.
fn claim_sectors(
    mut commands: Commands,
    mut events: MessageReader<GeneratorWasSuppliedEvent>,
    simulation_time: Res<SimulationTime>,
    mut generators: Query<(&mut Generator, &InSector<Generator>, Option<&Owner>)>,
    stations_in_sectors: Query<&SectorContents<Station>>,
    mut stations: Query<(&Station, &Owner, Option<&mut Shipyard>)>,
    mut inventory_update_writer: MessageWriter<InventoryForProductionChangedEvent>,
) {
    let mut already_claimed = EntityHashSet::default();
    for event in events.read() {
        let Ok((mut generator, sector, owner)) = generators.get_mut(event.generator.into()) else {
            continue;
        };
        if owner.is_some() || !already_claimed.insert(event.generator.into()) {
            continue;
        }

        // The first energy cell is used up right away
        generator.cell_lasts_until = simulation_time.now().into();
        // Everybody else has lost the race
        generator.suppliers = BTreeSet::from([event.faction]);

        let sector = Entity::from(sector.sector());
        for entity in [sector, event.generator.into()] {
            let faction_id = event.faction;
            commands.entity(entity).insert(Owner { faction_id });
        }

        let mut stations_in_sector: Vec<_> = stations_in_sectors
            .get(sector)
            .iter()
            .flat_map(|x| x.iter())
            .filter_map(|x| Some((stations.get(x.into()).ok()?.0.id, Entity::from(x))))
            .collect();
        stations_in_sector.sort_unstable();
        for (_, entity) in stations_in_sector {
            let Ok((_, owner, shipyard)) = stations.get_mut(entity) else {
                continue;
            };
            if owner.faction_id != event.faction {
                let faction_id = event.faction;
                commands.entity(entity).insert(Owner { faction_id });
                if let Some(mut shipyard) = shipyard {
                    // Nobody else gets to use the ship templates of the previous owner
                    shipyard.queue.clear();
                }
            }
            // Everything has been waiting for this
            inventory_update_writer.write(InventoryForProductionChangedEvent::new(entity));
        }
    }
}

/// As soon as a generator would need another energy cell but doesn't have any left, its sector becomes neutral.
#[allow(clippy::type_complexity)]
fn consume_energy_cells(
    mut commands: Commands,
    simulation_time: Res<SimulationTime>,
    items: Res<ItemManifest>,
    demand: EnergyDemand,
    mut generators: Query<
        (
            Entity,
            &mut Generator,
            &InSector<Generator>,
            &mut Inventory,
            &mut BuyOrders,
        ),
        With<Owner>,
    >,
) {
    let now = simulation_time.now();
    for (entity, mut generator, sector, mut inventory, mut buy_orders) in &mut generators {
        if now.has_not_passed(generator.cell_lasts_until) {
            continue;
        }

        let sector: SectorEntity = sector.sector();
        let duration = demand.duration_per_cell(sector);
        while now.has_passed(generator.cell_lasts_until) {
            if inventory.available_right_now(&ENERGY_CELL_ITEM_ID) == 0 {
                for entity in [entity, sector.into()] {
                    commands.entity(entity).remove::<Owner>();
                }
                break;
            }
            inventory.remove_item(ENERGY_CELL_ITEM_ID, 1, &items);
            generator.cell_lasts_until.add_milliseconds(duration);
        }
        buy_orders.update(&inventory, &items);
    }
}

/// Uses up the goods of all upgrades, and stops those which don't have any left.
///
/// Goods work in the same way as energy cells: The next one is needed once the previous one is used up. Upgrades with the same
/// good share it, and whatever is only needed by those which aren't running stays where it is.
#[allow(clippy::type_complexity)]
fn run_upgrades(
    simulation_time: Res<SimulationTime>,
    items: Res<ItemManifest>,
    demand: EnergyDemand,
    mut generators: Query<(
        &mut Generator,
        &InSector<Generator>,
        &mut Inventory,
        &mut BuyOrders,
        Has<Owner>,
    )>,
) {
    let now = simulation_time.now();
    for (mut generator, sector, mut inventory, mut buy_orders, has_owner) in &mut generators {
        if generator.upgrades.installed.is_empty() {
            // Otherwise, adding one again would use up goods for the time in between
            if !generator.upgrades.goods_last_until.is_empty() {
                let goods_last_until = &mut generator.upgrades.goods_last_until;
                goods_last_until.retain(|_, x| now.has_not_passed(*x));
            }
            continue;
        }
        let sector = sector.sector();
        let modules = demand.modules_in(sector);
        let upgrades = &mut generator.upgrades;
        let goods_last_until = &mut upgrades.goods_last_until;

        let mut needed = BTreeMap::<ItemId, u32>::new();
        let mut has_changed = false;
        for upgrade in &mut upgrades.installed {
            let goods = demand.goods_per_minute(upgrade, modules);
            let is_available = |item: &ItemId| {
                let in_use = goods_last_until.get(item);
                in_use.is_some_and(|x| now.has_not_passed(*x))
                    || inventory.available_right_now(item) > 0
            };
            let is_running = has_owner && goods.iter().all(|(item, _)| is_available(item));
            let state = match (is_running, upgrade.state) {
                (true, _) => UpgradeState::Running,
                (false, UpgradeState::WaitingForGoods) => UpgradeState::WaitingForGoods,
                (false, _) => UpgradeState::Stopped,
            };
            has_changed |= state != upgrade.state;
            upgrade.state = state;
            for (item, amount) in goods.into_iter().filter(|_| is_running) {
                *needed.entry(item).or_default() += amount;
            }
        }

        // Whoever needs them next starts with a new one
        goods_last_until.retain(|item, x| needed.contains_key(item) || now.has_not_passed(*x));
        for (item, per_minute) in needed {
            let duration = MILLISECONDS_PER_MINUTE / Milliseconds::from(per_minute.max(1));
            let lasts_until = goods_last_until.entry(item).or_insert(now.into());
            while now.has_passed(*lasts_until) && inventory.available_right_now(&item) > 0 {
                inventory.remove_item(item, 1, &items);
                lasts_until.add_milliseconds(duration.max(1));
                has_changed = true;
            }
        }

        // It also starts or stops to need something if somebody claims the sector, or loses it
        let wants_goods = (buy_orders.orders.keys()).any(|x| *x != ENERGY_CELL_ITEM_ID);
        if has_changed || wants_goods != has_owner {
            demand.update_storage(
                sector,
                &generator,
                !has_owner,
                &mut inventory,
                &mut buy_orders,
            );
        }
    }
}

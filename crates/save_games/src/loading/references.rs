//! Entities reference each other all the time. That's why everything needs to exist first, before these can be restored.

use super::LoadingState;
use crate::tasks::create_task;
use bevy::ecs::entity::EntityHashSet;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Entity, Has, MessageWriter, NextState, Query, Res, ResMut, Resource, State, With,
    warn,
};
use common::commands::SendSignalCommand;
use common::components::interaction_queue::InteractionQueue;
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::task_queue::{QueuedTask, TaskQueue};
use common::components::{
    CargoCrate, ConstructionSite, DockingBay, Generator, InSector, IsDocked, Owner, Ship, Wreck,
};
use common::energy_demand::EnergyDemand;
use common::session_data::ShipConfigurationManifest;
use common::types::entity_id_map::AllEntityIdMaps;
use common::types::entity_wrappers::ShipEntity;
use common::types::persistent_entity_id::{
    PersistentCelestialId, PersistentEntityId, PersistentShipId, PersistentStationId,
};
use common::types::ship_tasks::*;
use economy::{BuyOrders, ExchangeWareData, Inventory, SellOrders, TradeIntent, TradeOrder};
use game_data::{ENERGY_CELL_ITEM_ID, ItemManifest};
use hexx::Hex;
use persistence::data::{
    DockingBaySaveData, GeneratorSaveData, InteractionQueueSaveData, InventorySaveData,
    QueuedTaskSaveData, SerializedBuyOrder, SerializedSellOrder,
};

/// Collects everything that needs to be restored once all entities have been spawned.
#[derive(Resource, Default)]
pub(crate) struct PendingReferences {
    pub ships: Vec<PendingShip>,
    pub inventories: Vec<(PersistentEntityId, InventorySaveData)>,
    /// If there's no amount of energy cells specified, they are full.
    pub generators: Vec<(Hex, GeneratorSaveData)>,
    pub docking_bays: Vec<(PersistentEntityId, DockingBaySaveData)>,
    pub interaction_queues: Vec<(PersistentCelestialId, InteractionQueueSaveData)>,
    pub trades: Vec<PendingTrades>,
}

pub(crate) struct PendingShip {
    pub entity: ShipEntity,
    pub docked_at: Option<PersistentEntityId>,
    pub active_task: Option<QueuedTaskSaveData>,
    pub queued_tasks: Vec<QueuedTaskSaveData>,
}

pub(crate) struct PendingTrades {
    pub station: PersistentStationId,
    pub buys: Option<SerializedBuyOrder>,
    pub sells: Option<SerializedSellOrder>,
}

type InventoryQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Inventory,
        Option<&'static mut BuyOrders>,
        Option<&'static mut SellOrders>,
        Has<CargoCrate>,
        Has<Wreck>,
    ),
>;

#[derive(SystemParam)]
pub(crate) struct RestoreReferencesArgs<'w, 's> {
    commands: Commands<'w, 's>,
    ids: AllEntityIdMaps<'w>,
    items: Res<'w, ItemManifest>,
    energy_demand: EnergyDemand<'w, 's>,
    generators: Query<'w, 's, (&'static Generator, Has<Owner>)>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
    ships: Query<'w, 's, &'static Ship>,
    inventories: InventoryQuery<'w, 's>,
    docking_bays: Query<'w, 's, &'static mut DockingBay>,
    interaction_queues: Query<'w, 's, &'static mut InteractionQueue>,
    construction_sites: Query<'w, 's, &'static mut ConstructionSite>,
}

pub(crate) fn restore_references(
    mut pending: ResMut<PendingReferences>,
    state: Res<State<LoadingState>>,
    mut next_state: ResMut<NextState<LoadingState>>,
    mut args: RestoreReferencesArgs,
) {
    let pending = std::mem::take(&mut *pending);

    for (id, data) in &pending.docking_bays {
        args.restore_docking_bay(id, data);
    }
    for (id, data) in &pending.interaction_queues {
        args.restore_interaction_queue(id, data);
    }
    for (id, data) in &pending.inventories {
        args.restore_inventory(id, data);
    }
    for (sector, data) in &pending.generators {
        args.restore_generator(sector, data);
    }

    let mut planned_trades = Vec::new();
    for ship in pending.ships {
        args.restore_ship(ship, &mut planned_trades);
    }
    args.restore_planned_trades(planned_trades);
    args.restore_orders(&pending.trades);

    next_state.set(state.next());
}

struct PlannedTrade {
    ship: ShipEntity,
    /// None if the ship just wants to get rid of it.
    target: Option<Entity>,
    /// From the point of view of the ship.
    data: ExchangeWareData,
}

impl RestoreReferencesArgs<'_, '_> {
    fn find(&self, id: &PersistentEntityId) -> Option<Entity> {
        let entity = self.ids.get_entity(id);
        if entity.is_none() {
            warn!("The save data contains a reference to {id:?}, which doesn't exist!");
        }
        entity.map(Into::into)
    }

    fn find_ships(&self, ids: &[PersistentShipId]) -> Vec<ShipEntity> {
        ids.iter()
            .filter_map(|id| self.find(&id.into()))
            .map(ShipEntity::from)
            .collect()
    }

    fn restore_docking_bay(&mut self, id: &PersistentEntityId, data: &DockingBaySaveData) {
        let dock_queue = self.find_ships(&data.dock_queue);
        let undock_queue = self.find_ships(&data.undock_queue);
        let inbound = self.find_ships(&data.inbound);
        let outbound = self.find_ships(&data.outbound);

        if let Some(entity) = self.find(id)
            && let Ok(mut docking_bay) = self.docking_bays.get_mut(entity)
        {
            docking_bay.restore_queues(dock_queue, undock_queue, inbound, outbound);
        }
    }

    fn restore_interaction_queue(
        &mut self,
        id: &PersistentCelestialId,
        data: &InteractionQueueSaveData,
    ) {
        let interacting = self.find_ships(&data.interacting);
        let waiting = self.find_ships(&data.waiting);
        if let Some(entity) = self.find(&id.into())
            && let Ok(mut queue) = self.interaction_queues.get_mut(entity)
        {
            queue.restore(interacting, waiting);
        }
    }

    fn restore_inventory(&mut self, id: &PersistentEntityId, data: &InventorySaveData) {
        if let Some(entity) = self.find(id)
            && let Ok((mut inventory, ..)) = self.inventories.get_mut(entity)
        {
            for (item, amount) in &data.items {
                inventory.add_item(*item, *amount, &self.items);
            }
        }
    }

    /// How much generators need and store depends on all the stations in their sector.
    fn restore_generator(&mut self, sector: &Hex, data: &GeneratorSaveData) {
        let Some(sector_entity) = self.ids.sectors.get_entity(sector) else {
            return;
        };
        if let Some(entity) = self.ids.generators.get_entity(sector)
            && let Ok((generator, has_owner)) = self.generators.get(entity.into())
            && let Ok((mut inventory, Some(mut buy_orders), ..)) =
                self.inventories.get_mut(entity.into())
        {
            let demand = &self.energy_demand;
            let energy_cells = data
                .energy_cells
                .unwrap_or_else(|| demand.storage_for(*sector_entity, &generator.upgrades));
            inventory.add_item(ENERGY_CELL_ITEM_ID, energy_cells, &self.items);
            for (item, amount) in &data.goods {
                inventory.add_item(*item, *amount, &self.items);
            }
            demand.update_storage(
                *sector_entity,
                generator,
                !has_owner,
                &mut inventory,
                &mut buy_orders,
            );
        }
    }

    fn restore_ship(&mut self, data: PendingShip, planned_trades: &mut Vec<PlannedTrade>) {
        let ship = data.entity;
        let restore_task = |x: QueuedTaskSaveData| QueuedTask {
            id: x.id,
            kind: create_task(x.task, &self.ids),
        };
        let task_queue = TaskQueue::new(
            data.active_task.map(restore_task),
            data.queued_tasks.into_iter().map(restore_task).collect(),
        );
        let active_task = task_queue.active_task().map(|x| &x.kind);

        for task in task_queue.kinds() {
            if let Some(data) = task.planned_exchange() {
                let target = match task {
                    TaskKind::ExchangeWares { data } => Some(data.target.into()),
                    TaskKind::TransferItems { data } => Some(data.target.into()),
                    _ => None,
                };
                planned_trades.push(PlannedTrade { ship, target, data });
            }
        }

        match active_task {
            Some(TaskKind::UseGate { .. }) => {
                // Ships aren't part of any sector whilst they are on their way to the next one.
                self.commands.entity(ship.into()).remove::<InSector<Ship>>();
            }
            Some(TaskKind::Construct { data }) => {
                let build_power = self
                    .ships
                    .get(ship.into())
                    .ok()
                    .and_then(|x| self.ship_configurations.get_by_id(&x.config_id()))
                    .and_then(|x| x.computed_stats.build_power);
                if let Some(build_power) = build_power
                    && let Ok(mut site) = self.construction_sites.get_mut(data.target.into())
                {
                    site.register_ship(ship, build_power);
                }
            }
            _ => {}
        }

        let docked_at = data.docked_at.and_then(|x| self.ids.get_entity(&x));
        let mut entity_commands = self.commands.entity(ship.into());
        if let Some(docked_at) = docked_at {
            entity_commands.insert(IsDocked::new(docked_at));
            if let Ok(mut docking_bay) = self.docking_bays.get_mut(docked_at.into()) {
                docking_bay.restore_docked_ship(ship);
            }
        }
        if let Some(active_task) = active_task {
            active_task.add_task_to_entity(&mut entity_commands);
        }
        entity_commands.insert(task_queue);
    }

    /// All incoming goods need to be known first, as ships might be planning to sell what they are about to buy.
    fn restore_planned_trades(&mut self, trades: Vec<PlannedTrade>) {
        for restored_intent in [TradeIntent::Buy, TradeIntent::Sell] {
            for PlannedTrade { ship, target, data } in &trades {
                let target = target.map(|x| (x, data.intent().inverted()));
                for (entity, intent) in [Some((ship.into(), data.intent())), target]
                    .into_iter()
                    .flatten()
                {
                    if intent == restored_intent
                        && let Ok((mut inventory, ..)) = self.inventories.get_mut(entity)
                    {
                        inventory.create_order(data.item_id(), intent, data.amount(), &self.items);
                    }
                }
            }
        }
    }

    /// Prices and amounts depend on what's stored and planned, so this has to be the very last step.
    fn restore_orders(&mut self, trades: &[PendingTrades]) {
        for trade in trades {
            let Some(station) = self.find(&trade.station.into()) else {
                continue;
            };
            let Ok((_, Some(mut buy_orders), Some(mut sell_orders), ..)) =
                self.inventories.get_mut(station)
            else {
                continue;
            };

            for data in trade.buys.iter().flat_map(|x| &x.orders) {
                if let Some(order) = buy_orders.orders_mut().get_mut(&data.item_id) {
                    order.buy_up_to = data.buy_up_to.unwrap_or(order.buy_up_to);
                    order.price_setting = data.price_setting.unwrap_or(order.price_setting);
                }
            }
            for data in trade.sells.iter().flat_map(|x| &x.orders) {
                if let Some(order) = sell_orders.orders_mut().get_mut(&data.item_id) {
                    order.keep_at_least = data.keep_at_least.unwrap_or(order.keep_at_least);
                    order.price_setting = data.price_setting.unwrap_or(order.price_setting);
                }
            }
        }

        for (inventory, buy_orders, sell_orders, is_cargo_crate, is_wreck) in &mut self.inventories
        {
            if let Some(mut buy_orders) = buy_orders {
                buy_orders.update(&inventory, &self.items);
            }
            if let Some(mut sell_orders) = sell_orders {
                if is_cargo_crate || is_wreck {
                    sell_orders.give_away(&inventory, &self.items);
                } else {
                    sell_orders.update(&inventory, &self.items);
                }
            }
        }
    }
}

/// Signals are sent one tick before they are received, so they are lost if the universe is saved in between.
/// We know that this must have happened to all ships which aren't waiting in line anymore.
pub(crate) fn resend_signals(
    waiting_ships: Query<Entity, With<ShipTask<AwaitingSignal>>>,
    docking_bays: Query<&DockingBay>,
    interaction_queues: Query<&InteractionQueue>,
    mut signal_writer: MessageWriter<SendSignalCommand>,
) {
    // There might be thousands of ships within a single queue
    let ships_in_queues: EntityHashSet = docking_bays
        .iter()
        .flat_map(|x| x.dock_queue().chain(x.undock_queue()))
        .chain(interaction_queues.iter().flat_map(|x| x.waiting_queue()))
        .map(Entity::from)
        .collect();

    for entity in &waiting_ships {
        if !ships_in_queues.contains(&entity) {
            signal_writer.write(SendSignalCommand {
                entity: entity.into(),
            });
        }
    }
}

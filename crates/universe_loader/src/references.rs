//! Entities reference each other all the time. That's why everything needs to exist first, before these can be restored.

use crate::LoadingState;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{
    Commands, Entity, MessageWriter, NextState, Query, Res, ResMut, Resource, State, Visibility,
    warn,
};
use common::components::interaction_queue::InteractionQueue;
use common::components::ship_task::ShipTask;
use common::components::task_kind::TaskKind;
use common::components::task_queue::TaskQueue;
use common::components::{ConstructionSite, DockingBay, IsDocked, Sector, Ship};
use common::events::send_signal_event::SendSignalEvent;
use common::session_data::ShipConfigurationManifest;
use common::simulation_transform::SimulationScale;
use common::types::entity_id_map::AllEntityIdMaps;
use common::types::entity_wrappers::{SectorEntity, ShipEntity, TypedEntity};
use common::types::gate_traversal_state::GateTraversalState;
use common::types::persistent_entity_id::{
    PersistentCelestialId, PersistentEntityId, PersistentShipId, PersistentStationId,
};
use common::types::sector_position::SectorPosition;
use common::types::ship_tasks::*;
use economy::{BuyOrders, ExchangeWareData, Inventory, SellOrders, TradeIntent, TradeOrder};
use game_data::ItemManifest;
use hexx::Hex;
use persistence::data::{
    DockingBaySaveData, ExchangeWareSaveData, GateTraversalSaveData, InteractionQueueSaveData,
    InventorySaveData, RequestAccessGoalSaveData, SerializedBuyOrder, SerializedSellOrder,
    TaskSaveData,
};

/// Collects everything that needs to be restored once all entities have been spawned.
#[derive(Resource, Default)]
pub(crate) struct PendingReferences {
    pub ships: Vec<PendingShip>,
    pub inventories: Vec<(PersistentEntityId, InventorySaveData)>,
    pub docking_bays: Vec<(PersistentEntityId, DockingBaySaveData)>,
    pub interaction_queues: Vec<(PersistentCelestialId, InteractionQueueSaveData)>,
    pub trades: Vec<PendingTrades>,
}

pub(crate) struct PendingShip {
    pub entity: ShipEntity,
    pub scale: f32,
    pub docked_at: Option<PersistentEntityId>,
    pub active_task: Option<TaskSaveData>,
    pub queued_tasks: Vec<TaskSaveData>,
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
    ),
>;

#[derive(SystemParam)]
pub(crate) struct RestoreReferencesArgs<'w, 's> {
    commands: Commands<'w, 's>,
    ids: AllEntityIdMaps<'w>,
    items: Res<'w, ItemManifest>,
    ship_configurations: Res<'w, ShipConfigurationManifest>,
    ships: Query<'w, 's, &'static Ship>,
    sectors: Query<'w, 's, &'static mut Sector>,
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

    let mut planned_trades = Vec::new();
    for ship in pending.ships {
        args.restore_ship(ship, &mut planned_trades);
    }
    args.restore_planned_trades(planned_trades);
    args.restore_orders(&pending.trades);

    next_state.set(state.next());
}

/// Anything that's gone won't be found by any query, just like all the other entities which have been destroyed.
fn unwrap_or_destroyed(entity: Option<impl Into<Entity>>) -> Entity {
    entity.map_or(Entity::PLACEHOLDER, Into::into)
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
        let waiting = self.find_ships(&data.waiting);
        if let Some(entity) = self.find(&id.into())
            && let Ok(mut queue) = self.interaction_queues.get_mut(entity)
        {
            queue.restore(data.currently_interacting, waiting);
        }
    }

    fn restore_inventory(&mut self, id: &PersistentEntityId, data: &InventorySaveData) {
        if let Some(entity) = self.find(id)
            && let Ok((mut inventory, _, _)) = self.inventories.get_mut(entity)
        {
            for (item, amount) in &data.items {
                inventory.add_item(*item, *amount, &self.items);
            }
        }
    }

    fn restore_ship(
        &mut self,
        data: PendingShip,
        planned_trades: &mut Vec<(ShipEntity, ExchangeWares)>,
    ) {
        let ship = data.entity;
        let active_task = data.active_task.map(|x| self.create_task(x));
        let queued_tasks: Vec<_> = data
            .queued_tasks
            .into_iter()
            .map(|x| self.create_task(x))
            .collect();

        for task in active_task.iter().chain(&queued_tasks) {
            if let TaskKind::ExchangeWares { data } = task {
                planned_trades.push((ship, data.clone()));
            }
        }

        match &active_task {
            Some(TaskKind::UseGate { data }) => {
                // Ships aren't part of any sector whilst they are on their way to the next one.
                if let Ok(mut sector) = self.sectors.get_mut(data.exit_sector.into()) {
                    sector.remove_ship(&mut self.commands, ship);
                }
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
            entity_commands.insert((IsDocked::new(docked_at), Visibility::Hidden));
            if let Ok(mut docking_bay) = self.docking_bays.get_mut(docked_at.into()) {
                docking_bay.restore_docked_ship(ship);
            }
        }
        if let Some(active_task) = &active_task {
            active_task.add_task_to_entity(&mut entity_commands);
        }
        entity_commands.insert((
            SimulationScale::from(data.scale),
            TaskQueue::new(active_task, queued_tasks.into()),
        ));
    }

    /// All incoming goods need to be known first, as ships might be planning to sell what they are about to buy.
    fn restore_planned_trades(&mut self, trades: Vec<(ShipEntity, ExchangeWares)>) {
        for restored_intent in [TradeIntent::Buy, TradeIntent::Sell] {
            for (ship, task) in &trades {
                let data = &task.exchange_data;
                for (entity, intent) in [
                    (Entity::from(ship), data.intent()),
                    (Entity::from(task.target), data.intent().inverted()),
                ] {
                    if intent == restored_intent
                        && let Ok((mut inventory, _, _)) = self.inventories.get_mut(entity)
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
            let Ok((_, Some(mut buy_orders), Some(mut sell_orders))) =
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

        for (inventory, buy_orders, sell_orders) in &mut self.inventories {
            if let Some(mut buy_orders) = buy_orders {
                buy_orders.update(&inventory, &self.items);
            }
            if let Some(mut sell_orders) = sell_orders {
                sell_orders.update(&inventory, &self.items);
            }
        }
    }

    fn find_target(&self, id: Option<PersistentEntityId>) -> TypedEntity {
        id.and_then(|x| self.ids.get_entity(&x))
            .unwrap_or(TypedEntity::AnyWithInventory(Entity::PLACEHOLDER))
    }

    fn find_sector(&self, coordinate: &Hex) -> SectorEntity {
        unwrap_or_destroyed(self.ids.sectors.get_entity(coordinate)).into()
    }

    fn create_task(&self, task: TaskSaveData) -> TaskKind {
        match task {
            TaskSaveData::AwaitingSignal { from, goal } => AwaitingSignal {
                from: self.find_target(from),
                goal: create_goal(goal),
            }
            .into(),
            TaskSaveData::Construct { target } => Construct {
                target: unwrap_or_destroyed(
                    target.and_then(|x| self.ids.construction_sites.get_entity(&x)),
                )
                .into(),
            }
            .into(),
            TaskSaveData::DockAtEntity { target } => DockAtEntity {
                target: self.find_target(target),
            }
            .into(),
            TaskSaveData::ExchangeWares {
                target,
                data,
                finishes_at,
            } => ExchangeWares {
                finishes_at,
                target: self.find_target(target),
                exchange_data: match data {
                    ExchangeWareSaveData::Buy(item, amount) => ExchangeWareData::Buy(item, amount),
                    ExchangeWareSaveData::Sell(item, amount) => {
                        ExchangeWareData::Sell(item, amount)
                    }
                },
            }
            .into(),
            TaskSaveData::HarvestGas {
                target,
                gas,
                next_update,
            } => HarvestGas {
                target: unwrap_or_destroyed(
                    target.and_then(|x| self.ids.celestials.get_entity(&x)),
                )
                .into(),
                gas,
                next_update,
            }
            .into(),
            TaskSaveData::MineAsteroid {
                target,
                next_update,
            } => MineAsteroid {
                target: unwrap_or_destroyed(target.and_then(|x| self.ids.asteroids.get_entity(&x)))
                    .into(),
                next_update,
            }
            .into(),
            TaskSaveData::MoveToEntity {
                target,
                stop_at_target,
                desired_distance_to_target,
            } => MoveToEntity {
                target: self.find_target(target),
                stop_at_target,
                desired_distance_to_target,
            }
            .into(),
            TaskSaveData::MoveToPosition { position } => {
                let sector = self.find_sector(&position.sector);
                let sector_position = self
                    .sectors
                    .get(sector.into())
                    .map_or(Default::default(), |x| x.world_pos);
                MoveToPosition {
                    sector_position: SectorPosition {
                        sector,
                        local_position: position.local_position,
                    },
                    global_position: sector_position + position.local_position,
                }
                .into()
            }
            TaskSaveData::MoveToSector { sector } => MoveToSector {
                sector: self.find_sector(&sector),
            }
            .into(),
            TaskSaveData::RequestAccess { target, goal } => RequestAccess {
                target: self.find_target(target),
                goal: create_goal(goal),
            }
            .into(),
            TaskSaveData::Undock {
                from,
                start_position,
            } => Undock {
                from: self.find_target(from),
                start_position,
            }
            .into(),
            TaskSaveData::UseGate {
                enter_gate,
                exit_sector,
                progress,
                traversal_state,
            } => UseGate {
                progress,
                traversal_state: match traversal_state {
                    GateTraversalSaveData::JustCreated => GateTraversalState::JustCreated,
                    GateTraversalSaveData::BlendingIntoMotion { origin } => {
                        GateTraversalState::BlendingIntoMotion { origin }
                    }
                    GateTraversalSaveData::TraversingLine => GateTraversalState::TraversingLine,
                },
                enter_gate: unwrap_or_destroyed(
                    enter_gate.and_then(|x| self.ids.gates.get_entity(&x)),
                )
                .into(),
                exit_sector: self.find_sector(&exit_sector),
            }
            .into(),
        }
    }
}

fn create_goal(goal: RequestAccessGoalSaveData) -> RequestAccessGoal {
    match goal {
        RequestAccessGoalSaveData::Docking => RequestAccessGoal::Docking,
        RequestAccessGoalSaveData::Undocking => RequestAccessGoal::Undocking,
        RequestAccessGoalSaveData::PlanetOrbit => RequestAccessGoal::PlanetOrbit,
    }
}

/// Signals are sent one tick before they are received, so they are lost if the universe is saved in between.
/// We know that this must have happened to all ships which aren't waiting in line anymore.
pub(crate) fn resend_signals(
    waiting_ships: Query<(Entity, &ShipTask<AwaitingSignal>)>,
    docking_bays: Query<&DockingBay>,
    interaction_queues: Query<&InteractionQueue>,
    mut signal_writer: MessageWriter<SendSignalEvent>,
) {
    for (entity, task) in &waiting_ships {
        let ship = ShipEntity::from(entity);
        let is_waiting = match task.goal {
            RequestAccessGoal::Docking | RequestAccessGoal::Undocking => docking_bays
                .get(task.from.into())
                .is_ok_and(|x| x.is_waiting(&ship)),
            RequestAccessGoal::PlanetOrbit => interaction_queues
                .get(task.from.into())
                .is_ok_and(|x| x.is_waiting(&ship)),
        };

        if !is_waiting {
            signal_writer.write(SendSignalEvent { entity: ship });
        }
    }
}

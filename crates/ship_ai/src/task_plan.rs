use crate::task_creation::{TaskCreationError, TaskCreationErrorReason};
use bevy::ecs::system::SystemParam;
use bevy::math::Vec2;
use bevy::prelude::{BevyError, Entity, Query, With};
use common::components::task_kind::TaskKind;
use common::components::{DockingBay, InSector, IsDocked, Sector};
use common::constants;
use common::constants::BevyResult;
use common::simulation_transform::SimulationTransform;
use common::types::entity_wrappers::{SectorEntity, ShipEntity, TypedEntity};
use common::types::ship_tasks::{
    DockAtEntity, MoveToEntity, RequestAccess, RequestAccessGoal, Undock, UseGate,
};
use economy::{ExchangeWareData, Inventory, TradeIntent};
use game_data::ItemId;
use std::collections::VecDeque;

/// Where a ship is, or where it is going to be once it has executed some tasks.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct ShipState {
    pub sector: SectorEntity,
    /// The global position of the ship.
    pub position: Vec2,
    pub docked_at: Option<TypedEntity>,
}

impl ShipState {
    pub fn is_docked_at(&self, target: TypedEntity) -> bool {
        // The same entity might be wrapped inside different enum variants
        self.docked_at
            .is_some_and(|x| Entity::from(x) == Entity::from(target))
    }
}

/// A collection of system parameters necessary to do all generalized precondition checks and pathfinding
#[derive(SystemParam)]
pub(crate) struct TaskPlanner<'w, 's> {
    in_sector: Query<'w, 's, &'static InSector>,
    is_docked: Query<'w, 's, &'static IsDocked>,
    all_sectors: Query<'w, 's, &'static Sector>,
    all_transforms: Query<'w, 's, &'static SimulationTransform>,
    docking_bays: Query<'w, 's, (), With<DockingBay>>,
}

impl TaskPlanner<'_, '_> {
    /// Predicts the state of the ship after it has executed all the provided tasks.
    pub fn state_after_tasks<'a>(
        &self,
        ship: Entity,
        tasks: impl Iterator<Item = &'a TaskKind>,
    ) -> Result<ShipState, BevyError> {
        let error =
            || TaskCreationError::into_bevy_error(ship, TaskCreationErrorReason::OwnEntityNotFound);

        // Ships which are travelling through a gate aren't inside any sector right now.
        let mut sector = self.in_sector.get(ship).ok().map(|x| x.sector);
        let mut position = self.position(ship).ok_or_else(error)?;
        let mut docked_at = self.is_docked.get(ship).ok().map(|x| x.at);

        for task in tasks {
            match task {
                TaskKind::DockAtEntity { data } => {
                    docked_at = Some(data.target);
                    position = self.position(data.target).unwrap_or(position);
                }
                TaskKind::Undock { data } => {
                    docked_at = None;
                    position = self.position(data.from).unwrap_or(position);
                }
                TaskKind::MoveToEntity { data } => {
                    position = self.position(data.target).unwrap_or(position);
                }
                TaskKind::MoveToPosition { data } => {
                    sector = Some(data.sector_position.sector);
                    position = data.global_position;
                }
                TaskKind::MoveToSector { data } => {
                    sector = Some(data.sector);
                }
                TaskKind::UseGate { data } => {
                    sector = Some(data.exit_sector);
                    position = self.gate_exit_position(data).unwrap_or(position);
                }
                // The ship doesn't move whilst doing any of these.
                TaskKind::AwaitingSignal { .. }
                | TaskKind::Construct { .. }
                | TaskKind::ExchangeWares { .. }
                | TaskKind::HarvestGas { .. }
                | TaskKind::MineAsteroid { .. }
                | TaskKind::RequestAccess { .. } => {}
            }
        }

        Ok(ShipState {
            sector: sector.ok_or_else(error)?,
            position,
            docked_at,
        })
    }

    fn position(&self, entity: impl Into<Entity>) -> Option<Vec2> {
        self.all_transforms
            .get(entity.into())
            .ok()
            .map(|x| x.translation)
    }

    fn gate_exit_position(&self, data: &UseGate) -> Option<Vec2> {
        let exit_gate = self
            .all_sectors
            .get(data.exit_sector.into())
            .ok()?
            .gates
            .values()
            .find(|x| x.to == data.enter_gate)?
            .from;

        self.position(exit_gate)
    }
}

/// Used to collect all the tasks which are necessary to achieve something, including preconditions such as
/// undocking or travelling to a different sector.
pub(crate) struct TaskPlan<'a, 'w, 's> {
    planner: &'a TaskPlanner<'w, 's>,
    ship: Entity,
    /// The state of our ship after all the tasks which have been planned so far.
    state: ShipState,
    tasks: VecDeque<TaskKind>,
    /// Everything the ship is going to buy and sell once it's done with this plan, see [Self::followed_by].
    later_trades: Vec<ExchangeWareData>,
}

impl<'a, 'w, 's> TaskPlan<'a, 'w, 's> {
    pub fn new(planner: &'a TaskPlanner<'w, 's>, ship: Entity, state: ShipState) -> Self {
        Self {
            planner,
            ship,
            state,
            tasks: VecDeque::new(),
            later_trades: Vec::new(),
        }
    }

    /// Needs to be called if the ship already has other tasks which are going to be executed after this plan.
    pub fn followed_by<'t>(mut self, later_tasks: impl IntoIterator<Item = &'t TaskKind>) -> Self {
        self.later_trades = later_tasks
            .into_iter()
            .filter_map(|task| match task {
                TaskKind::ExchangeWares { data } => Some(data.exchange_data),
                _ => None,
            })
            .collect();
        self
    }

    pub fn into_tasks(self) -> VecDeque<TaskKind> {
        self.tasks
    }

    pub fn error(&self, reason: TaskCreationErrorReason) -> BevyError {
        TaskCreationError::into_bevy_error(self.ship, reason)
    }

    pub fn ship(&self) -> ShipEntity {
        self.ship.into()
    }

    /// The sector in which the provided entity is right now.
    pub fn sector_of(&self, entity: TypedEntity) -> Result<SectorEntity, BevyError> {
        self.planner
            .in_sector
            .get(entity.into())
            .map(|x| x.sector)
            .map_err(|_| self.error(TaskCreationErrorReason::TargetNotFound))
    }

    /// How much our ship is able to sell at this point of its schedule.
    /// This includes everything it's going to buy until then, but nothing that's needed to fulfill any later sales.
    pub fn amount_available_for_sale(&self, inventory: &Inventory, item_id: ItemId) -> u32 {
        // The inventory only knows how much is left over in the end, so we have to go back in time from there.
        let mut amount = inventory.amount_available_for_sale(&item_id);
        let mut lowest_amount = amount;

        for trade in self.later_trades.iter().rev() {
            if trade.item_id() != item_id {
                continue;
            }
            match trade.intent() {
                TradeIntent::Buy => amount = amount.saturating_sub(trade.amount()),
                TradeIntent::Sell => amount += trade.amount(),
            }
            lowest_amount = lowest_amount.min(amount);
        }

        lowest_amount
    }

    /// Adds a task without any preconditions.
    pub fn push(&mut self, task: impl Into<TaskKind>) {
        self.tasks.push_back(task.into());
    }

    /// Adds all the necessary tasks to leave whatever we are docked at.
    pub fn undock_if_necessary(&mut self) {
        // TODO: We also need to kick out docked idle ships in case something else *needs* to dock for another task
        let Some(docked_at) = self.state.docked_at.take() else {
            return;
        };

        self.push(RequestAccess {
            target: docked_at,
            goal: RequestAccessGoal::Undocking,
        });
        self.push(Undock {
            start_position: None,
            from: docked_at,
        });
    }

    /// Adds all the necessary tasks to dock at the provided entity.
    pub fn dock_at(&mut self, target: TypedEntity) -> BevyResult {
        if self.state.is_docked_at(target) {
            // Nothing to do, yay!
            return Ok(());
        }
        if !self.planner.docking_bays.contains(target.into()) {
            return Err(self.error(TaskCreationErrorReason::TargetHasNoDockingBay));
        }

        self.move_to_entity(target)?;
        self.push(RequestAccess {
            target,
            goal: RequestAccessGoal::Docking,
        });
        self.push(DockAtEntity { target });
        self.state.docked_at = Some(target);

        Ok(())
    }

    /// Adds all the necessary tasks to stop right next to the provided entity.
    pub fn move_to_entity(&mut self, target: TypedEntity) -> BevyResult {
        let sector = self.sector_of(target)?;
        let position = self
            .planner
            .position(target)
            .ok_or_else(|| self.error(TaskCreationErrorReason::TargetNotFound))?;

        self.move_to_sector(sector, Some(position))?;

        // TODO: MoveToEntity needs it's own subtask if it's not stationary, so we can listen for sector changes
        self.push(MoveToEntity {
            target,
            stop_at_target: true,
            desired_distance_to_target: constants::DOCKING_DISTANCE_TO_STATION,
        });
        self.state.position = position;

        Ok(())
    }

    /// Adds all the necessary tasks to move to a specific sector.
    ///
    /// - If target_position is None, the first path that's found will be used - though it might not be the fastest path to the far end of the sector.
    /// - If target_position is Some, this method won't add an extra MoveTo to said position, but will look for faster routes through other gates.
    ///   It needs to be a **global** position, though ideally all of this will eventually shift to sector space.
    pub fn move_to_sector(
        &mut self,
        target_sector: SectorEntity,
        target_position: Option<Vec2>,
    ) -> BevyResult {
        self.undock_if_necessary();

        let path = pathfinding::find_path(
            &self.planner.all_sectors,
            &self.planner.all_transforms,
            self.state.sector,
            self.state.position,
            target_sector,
            target_position,
        )
        .ok_or_else(|| self.error(TaskCreationErrorReason::NoPathToTarget))?;

        for x in path {
            self.push(MoveToEntity {
                target: x.gate_pair.from.into(),
                stop_at_target: false,
                desired_distance_to_target: 0.0,
            });
            self.push(UseGate::new(x.gate_pair.from, x.exit_sector));
            self.state.sector = x.exit_sector;
            self.state.position = self
                .planner
                .position(x.gate_pair.to)
                .unwrap_or(self.state.position);
        }

        Ok(())
    }

    /// Adds all the necessary tasks to go back to a previous state in which the ship is able to continue with the `remaining_tasks`.
    pub fn return_to_state(
        &mut self,
        previous: &ShipState,
        remaining_tasks: &mut VecDeque<TaskKind>,
    ) -> BevyResult {
        if remaining_tasks.is_empty() {
            return Ok(());
        }

        if let Some(docked_at) = previous.docked_at {
            if self.state.is_docked_at(docked_at) {
                return Ok(());
            }

            if starts_with_undocking(remaining_tasks) {
                // No need to dock just to leave again right away
                remaining_tasks.drain(..2);
            } else {
                return self.dock_at(docked_at);
            }
        }

        self.move_to_sector(previous.sector, None)
    }
}

fn starts_with_undocking(tasks: &VecDeque<TaskKind>) -> bool {
    matches!(
        (tasks.front(), tasks.get(1)),
        (
            Some(TaskKind::RequestAccess {
                data: RequestAccess {
                    goal: RequestAccessGoal::Undocking,
                    ..
                }
            }),
            Some(TaskKind::Undock { .. })
        )
    )
}

use crate::requested_task::RequestedTask;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Message, MessageWriter, Res, ResMut, Resource};
use common::commands::{GeneratorUpgradeChange, ShipOrderChange, TaskInsertionMode};
use common::components::{EvilGateSettings, LocalPlayerFaction, Owner, StationIcon};
use common::session_data::ship_configs::ShipTemplateChange;
use common::session_data::{FleetId, FleetOrder, FleetSupplies, ShipTemplateId};
use common::types::local_hex_position::LocalHexPosition;
use common::types::module_plan::ModuleChanges;
use common::types::persistent_entity_id::{
    PersistentCelestialId, PersistentEvilGateId, PersistentFactionId, PersistentGateId,
    PersistentShipId, PersistentStationId,
};
use common::types::ship_role::ShipRole;
use common::types::task_id::TaskId;
use game_data::ItemId;
use hexx::Hex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Everything a player can do to the universe.
/// Only uses persistent ids, so it means the same thing on every machine.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum PlayerCommand {
    /// Ships which aren't able to do this will ignore it.
    GiveTask {
        ships: Vec<PersistentShipId>,
        task: RequestedTask,
        insertion_mode: TaskInsertionMode,
    },
    /// Everything after the cancelled task will be cancelled as well.
    CancelTask {
        ship: PersistentShipId,
        task: TaskId,
    },
    /// Everything the ships are going to do after that stays the same.
    ///
    /// Ships which are already done with the task, or which can't get there, will ignore it.
    MoveWaypoints {
        waypoints: Vec<Waypoint>,
        position: LocalHexPosition,
    },
    /// Unlike [Self::CancelTask], this doesn't affect any other tasks.
    RemoveWaypoints {
        waypoints: Vec<Waypoint>,
    },
    /// Ships that aren't equipped for this will ignore it.
    ChangeRole {
        ship: PersistentShipId,
        role: ShipRole,
        /// Whether the ship should drop everything it's doing, or finish that first.
        cancel_tasks: bool,
    },
    /// Ships that aren't equipped for a fight will ignore it. Everyone else drops whatever they are doing.
    CreateFleet {
        name: String,
        ships: Vec<PersistentShipId>,
    },
    /// Same as above, but the fleet already exists. To leave it, use [Self::ChangeRole].
    JoinFleet {
        fleet: FleetId,
        ships: Vec<PersistentShipId>,
    },
    RenameFleet {
        fleet: FleetId,
        name: String,
    },
    /// Fleets only go after their enemies, and don't escort them.
    GiveFleetOrder {
        fleet: FleetId,
        order: FleetOrder,
        insertion_mode: TaskInsertionMode,
    },
    /// Every order has its own id, see [QueuedFleetOrder](common::session_data::QueuedFleetOrder).
    CancelFleetOrder {
        fleet: FleetId,
        order: u32,
    },
    /// Forgets all orders. The fleet stays where it is.
    StopFleet {
        fleet: FleetId,
    },
    /// Everyone who's damaged or doesn't have all of their ammunition flies to a station, and the others wait for them.
    ResupplyFleet {
        fleet: FleetId,
    },
    /// Decides when ships are allowed to leave their fleet for a while.
    ChangeFleetSupplies {
        fleet: FleetId,
        supplies: FleetSupplies,
    },
    /// Decides how many ships of every template should be a part of this fleet. Only armed ones are possible.
    PlanFleet {
        fleet: FleetId,
        ships: BTreeMap<ShipTemplateId, u32>,
    },
    /// Its ships stay where they are and wait for orders.
    DisbandFleet {
        fleet: FleetId,
    },
    /// Builds new modules and tears down old ones, all at once. If both of them are of the same
    /// [ModuleKind](game_data::ModuleKind), the old ones stay until the new ones are finished.
    ///
    /// Whatever they were made of is lost. Stations have to keep at least one storage and one docking module.
    ChangeModules {
        station: PersistentStationId,
        changes: ModuleChanges,
    },
    /// Changes what a station looks like on the map. All of its icons have to be inside its outline.
    ChangeStationIcon {
        station: PersistentStationId,
        icon: StationIcon,
    },
    /// Decides which ships are going to be built. The station needs to have a shipyard.
    ChangeShipOrders {
        station: PersistentStationId,
        change: ShipOrderChange,
    },
    /// Whether a shipyard replaces missing ships of our fleets whenever there's nothing else to do.
    SupplyFleets {
        station: PersistentStationId,
        is_enabled: bool,
    },
    /// Decides what our ships look like. New ones can be ordered right away.
    ChangeShipTemplate(ShipTemplateChange),
    /// Whether the workers of a station get something they want: food, utilities, or entertainment.
    /// If not, the station doesn't buy it for them, and they don't use up what's already there.
    SupplyWorkforce {
        station: PersistentStationId,
        item: ItemId,
        is_enabled: bool,
    },
    /// Whether our traders deliver energy cells and goods for upgrades to the generator of this sector on their own.
    /// If it's dormant, they claim the sector that way.
    SupplyGenerator {
        sector: Hex,
        is_enabled: bool,
    },
    /// Adds an upgrade to the generator of one of our sectors, or removes one.
    ChangeGeneratorUpgrades {
        sector: Hex,
        change: GeneratorUpgradeChange,
    },
    /// Whether our traders deliver goods to a closed gate on their own.
    SupplyGate {
        gate: PersistentGateId,
        is_enabled: bool,
    },
    /// Only possible once all the goods have been delivered, and there's no way to close it again.
    OpenGate {
        gate: PersistentGateId,
    },
    /// Creates a new station that's owned by the player. That's only possible in our own sectors.
    ///
    /// It's empty until somebody uses [Self::ChangeModules].
    PlaceStation {
        position: LocalHexPosition,
        name: String,
    },
    /// Settles on a planet that's still free, by placing the construction site for a spaceport.
    /// That's only possible in our own sectors.
    FoundColony {
        planet: PersistentCelestialId,
    },
    RenameStation {
        station: PersistentStationId,
        name: String,
    },
    /// Only possible as long as there's nothing in there and nothing is planned either.
    RemoveEmptyStation {
        station: PersistentStationId,
    },
    /// The ship drops all of its cargo right where it is right now, and forgets about everything it was about to do.
    /// Not possible inside a station or a gate.
    JettisonCargo {
        ship: PersistentShipId,
    },
    /// The ship is gone afterwards, together with most of its cargo.
    DestroyShip {
        ship: PersistentShipId,
    },
    /// Creates an [EvilGate](common::components::EvilGate). That's only possible in sectors without an owner.
    /// Everyone may use this and the next two, because they are only meant for development.
    PlaceEvilGate {
        position: LocalHexPosition,
    },
    ChangeEvilGate {
        gate: PersistentEvilGateId,
        settings: EvilGateSettings,
    },
    /// All evil ships in the sector of this gate attack somebody, no matter what they were doing before.
    LaunchInvasion {
        gate: PersistentEvilGateId,
    },
    SetPaused(bool),
}

/// A position to which a ship was told to fly.
///
/// If multiple ships get the same order, all of them have a waypoint of their own at the same position.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Waypoint {
    pub ship: PersistentShipId,
    /// The [RequestedTask::MoveToPosition] of this ship.
    pub task: TaskId,
}

/// Something one of the players wants to do. Use the [PlayerCommandWriter] to send commands of the local player.
#[derive(Message, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IssuedPlayerCommand {
    /// Who wants to do this? They can only command whatever they own.
    pub faction: PersistentFactionId,
    pub command: PlayerCommand,
}

/// Collects the commands of the local player instead of executing them, for as long as this resource exists.
///
/// In multiplayer, only the host decides when something is executed. Everyone else sends their commands there first.
#[derive(Resource, Default)]
pub struct CommandOutbox(pub Vec<PlayerCommand>);

/// Knows which commands of the local player haven't been executed yet.
///
/// That happens during the next tick, which won't be anytime soon if the game is paused. In multiplayer, they also have
/// to get to the host and back. Until then, the UI is supposed to look as if it has already happened.
#[derive(Resource, Default)]
pub struct PendingCommands {
    /// Sending something only needs shared access, so systems are able to look at the pending ones at the same time.
    sent: AtomicU64,
    executed: u64,
}

/// Identifies one of the commands of the local player.
#[derive(Copy, Clone, Debug, PartialEq, PartialOrd)]
pub struct SentCommand(u64);

impl PendingCommands {
    fn add(&self) -> SentCommand {
        SentCommand(self.sent.fetch_add(1, Ordering::Relaxed) + 1)
    }

    pub fn contains(&self, command: SentCommand) -> bool {
        command.0 > self.executed
    }

    /// The oldest ones are always executed first.
    pub fn mark_as_executed(&mut self, amount: u64) {
        self.executed = (self.executed + amount).min(*self.sent.get_mut());
    }

    /// There's nothing left to wait for, either because all of them have been executed, or because that won't happen anymore.
    pub fn clear(&mut self) {
        self.executed = *self.sent.get_mut();
    }
}

/// Sends commands in the name of the local player.
#[derive(SystemParam)]
pub struct PlayerCommandWriter<'w> {
    faction: Res<'w, LocalPlayerFaction>,
    writer: MessageWriter<'w, IssuedPlayerCommand>,
    outbox: Option<ResMut<'w, CommandOutbox>>,
    pending: Res<'w, PendingCommands>,
}

impl PlayerCommandWriter<'_> {
    pub fn send(&mut self, command: PlayerCommand) -> SentCommand {
        if let Some(outbox) = &mut self.outbox {
            outbox.0.push(command);
        } else {
            self.writer.write(IssuedPlayerCommand {
                faction: self.faction.faction_id,
                command,
            });
        }
        self.pending.add()
    }

    /// Whether the command still has to be executed, see [PendingCommands].
    pub fn is_pending(&self, command: SentCommand) -> bool {
        self.pending.contains(command)
    }

    /// Whoever these commands belong to.
    pub fn faction(&self) -> PersistentFactionId {
        self.faction.faction_id
    }

    /// Whether the local player is allowed to do anything with entities that belong to this owner.
    /// Everything else would be ignored anyway, so there's no need to display any buttons for it.
    pub fn owns(&self, owner: &Owner) -> bool {
        self.faction.owns(owner)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn commands_are_pending_until_they_are_executed() {
        let mut pending = PendingCommands::default();
        let first = pending.add();
        let second = pending.add();
        assert!(pending.contains(first) && pending.contains(second));

        pending.mark_as_executed(1);
        assert!(!pending.contains(first) && pending.contains(second));

        pending.clear();
        assert!(!pending.contains(second));

        // Somebody else has counted more of them than we did, for example because we've just loaded another universe
        pending.mark_as_executed(5);
        assert!(pending.contains(pending.add()));
    }
}

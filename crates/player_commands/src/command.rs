use bevy::ecs::system::SystemParam;
use bevy::prelude::{Message, MessageWriter, Res};
use common::components::{LocalPlayerFaction, Owner};
use common::events::BuildOrderChange;
use common::events::task_events::TaskInsertionMode;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{
    PersistentFactionId, PersistentShipId, PersistentStationId,
};
use game_data::ConstructableModuleId;
use persistence::data::TaskSaveData;
use serde::{Deserialize, Serialize};

/// Everything a player can do to the universe.
/// Only uses persistent ids, so it means the same thing on every machine.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum PlayerCommand {
    /// Ships will also do everything that's necessary to get there, just like with
    /// [InsertTaskIntoQueueCommand](common::events::task_events::InsertTaskIntoQueueCommand).
    GiveTask {
        ships: Vec<PersistentShipId>,
        task: TaskSaveData,
        insertion_mode: TaskInsertionMode,
    },
    /// Everything after the cancelled task will be cancelled as well.
    CancelTask {
        ship: PersistentShipId,
        task: CancelledTask,
    },
    ChangeBuildOrder {
        station: PersistentStationId,
        change: BuildOrderChange,
    },
    /// Creates a new station that's owned by the player.
    PlaceConstructionSite {
        position: LocalHexPosition,
        name: String,
        build_order: Vec<ConstructableModuleId>,
    },
    /// The ship is gone afterwards, together with all of its cargo.
    DestroyShip {
        ship: PersistentShipId,
    },
    SetPaused(bool),
}

/// Which one of the tasks inside a [TaskQueue](common::components::task_queue::TaskQueue) should be cancelled?
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum CancelledTask {
    Active,
    Queued { index: usize },
}

/// Something one of the players wants to do. Use the [PlayerCommandWriter] to send commands of the local player.
#[derive(Message, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlayerCommandMessage {
    /// Who wants to do this? They can only command whatever they own.
    pub faction: PersistentFactionId,
    pub command: PlayerCommand,
}

/// Sends commands in the name of the local player.
#[derive(SystemParam)]
pub struct PlayerCommandWriter<'w> {
    faction: Res<'w, LocalPlayerFaction>,
    writer: MessageWriter<'w, PlayerCommandMessage>,
}

impl PlayerCommandWriter<'_> {
    pub fn send(&mut self, command: PlayerCommand) {
        self.writer.write(PlayerCommandMessage {
            faction: self.faction.faction_id,
            command,
        });
    }

    /// Whether the local player is allowed to do anything with entities that belong to this owner.
    /// Everything else would be ignored anyway, so there's no need to display any buttons for it.
    pub fn owns(&self, owner: &Owner) -> bool {
        self.faction.owns(owner)
    }
}

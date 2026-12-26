//! Lets multiple players share the same universe.

mod checksum;
mod client;
mod connection;
mod host;
mod player_name;
mod protocol;
mod status;
mod tick_limit;
mod version;

pub use client::{Client, OutOfSyncDirectory};
pub use connection::{DEFAULT_PORT, MultiplayerCommand, parse_address};
pub use host::Host;
pub use player_name::{MAX_NAME_LENGTH, PlayerName};
pub use status::{JoinedPlayer, MultiplayerStatus, PlayerId, PlayerState, Players, RemovedPlayer};
pub use version::GameVersion;

use bevy::app::{App, Plugin};
use bevy_renet::{RenetClientPlugin, RenetServerPlugin};

/// Does nothing until there's a [MultiplayerCommand].
pub struct MultiplayerPlugin {
    /// Everybody else needs to have the same one.
    pub version: GameVersion,
}

impl Plugin for MultiplayerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.version.clone())
            .init_resource::<PlayerName>()
            .add_plugins((
                RenetServerPlugin,
                RenetClientPlugin,
                connection::ConnectionPlugin,
                host::HostPlugin,
                client::ClientPlugin,
                status::StatusPlugin,
            ));
    }
}

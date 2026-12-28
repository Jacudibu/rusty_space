//! Lets multiple players share the same universe.

mod checksum;
mod client;
mod host;
mod protocol;
mod tick_limit;

pub use client::{Client, OutOfSyncDirectory};
pub use host::Host;

use bevy::app::{App, Plugin};
use bevy_renet::{RenetClientPlugin, RenetServerPlugin};

/// Does nothing until there's a [Host] or a [Client].
pub struct MultiplayerPlugin;
impl Plugin for MultiplayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            RenetServerPlugin,
            RenetClientPlugin,
            host::HostPlugin,
            client::ClientPlugin,
        ));
    }
}

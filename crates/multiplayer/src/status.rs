use crate::client::Client;
use crate::host::{Host, update_players};
use bevy::app::{App, Last, Plugin};
use bevy::prelude::{
    DetectChangesMut, IntoScheduleConfigs, Res, ResMut, Resource, SystemCondition, resource_exists,
};
use bevy_renet::renet::ClientId;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};

pub(crate) struct StatusPlugin;
impl Plugin for StatusPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(MultiplayerStatus::Offline(None))
            .add_systems(
                Last,
                update_status
                    .after(update_players)
                    .run_if(resource_exists::<Host>.or_else(resource_exists::<Client>)),
            );
    }
}

/// What's going on right now, for everyone who wants to display it.
#[derive(Resource, Clone, Debug, PartialEq)]
pub enum MultiplayerStatus {
    /// Nobody else is here. If that isn't what the player wanted, there's also a reason.
    Offline(Option<String>),
    /// Others are able to join us.
    Hosting {
        port: u16,
        /// Where others can find us if they are in the same network.
        local_ip: Option<IpAddr>,
        players: Players,
        removed: Vec<RemovedPlayer>,
    },
    /// Waits for an answer of the host.
    Connecting(SocketAddr),
    /// The universe is on its way to us. The progress goes up to 1.0.
    Downloading { progress: f32 },
    /// We are in the universe of somebody else.
    Playing { players: Players },
}

impl MultiplayerStatus {
    /// Whether we've joined somebody else, or are about to do so.
    pub fn is_client(&self) -> bool {
        matches!(
            self,
            Self::Connecting(_) | Self::Downloading { .. } | Self::Playing { .. }
        )
    }
}

/// Different every time somebody joins, even if it's still the same person.
pub type PlayerId = ClientId;

/// Everyone who's playing, and what the others should know about them.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Players {
    /// The name of the host.
    pub host: String,
    /// Everybody else, in the order in which they've joined.
    pub joined: Vec<JoinedPlayer>,
    /// Which one of them we are. If we are the host, that's nobody.
    pub own_id: Option<PlayerId>,
    /// The name of whoever has paused the game, for as long as it is. They might have left since then.
    pub paused_by: Option<String>,
}

impl Players {
    /// Everything stands still because of them.
    pub fn waiting_for(&self) -> impl Iterator<Item = &JoinedPlayer> {
        let players = self.joined.iter();
        players.filter(|x| x.state != PlayerState::Plays)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct JoinedPlayer {
    pub id: PlayerId,
    pub name: String,
    /// How many milliseconds it takes until there's an answer from the other side.
    /// Unknown until the first one has arrived.
    pub latency: Option<u32>,
    pub state: PlayerState,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub enum PlayerState {
    /// Doesn't have the universe yet.
    Joins,
    Plays,
    /// Their computer or their connection is too slow.
    FallsBehind,
}

/// Isn't able to join again until the host changes their mind.
#[derive(Clone, Debug, PartialEq)]
pub struct RemovedPlayer {
    pub id: PlayerId,
    pub name: String,
}

fn update_status(
    host: Option<Res<Host>>,
    client: Option<Res<Client>>,
    mut status: ResMut<MultiplayerStatus>,
) {
    if let Some(client) = client {
        if let Some(new_status) = client.status() {
            status.set_if_neq(new_status);
        }
    } else if let Some(host) = host
        && let MultiplayerStatus::Hosting { port, local_ip, .. } = *status
    {
        status.set_if_neq(MultiplayerStatus::Hosting {
            port,
            local_ip,
            players: host.players().clone(),
            removed: host.removed_players(),
        });
    }
}

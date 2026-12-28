use crate::client::Client;
use crate::host::Host;
use bevy::app::{App, Last, Plugin};
use bevy::prelude::{
    DetectChangesMut, IntoScheduleConfigs, Res, ResMut, Resource, SystemCondition, resource_exists,
};
use common::simulation_time::SimulationTime;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};

pub(crate) struct StatusPlugin;
impl Plugin for StatusPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(MultiplayerStatus::Offline(None))
            .add_systems(
                Last,
                update_status.run_if(resource_exists::<Host>.or_else(resource_exists::<Client>)),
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

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct Players {
    /// How many there are, including the host and ourselves.
    pub total: u32,
    /// Everything stands still because of that many of them. They are either joining, or their computer is too slow.
    pub waiting_for: u32,
}

impl Players {
    pub const ONLY_HOST: Self = Self {
        total: 1,
        waiting_for: 0,
    };
}

impl Default for Players {
    fn default() -> Self {
        Self::ONLY_HOST
    }
}

fn update_status(
    host: Option<Res<Host>>,
    client: Option<Res<Client>>,
    time: Res<SimulationTime>,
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
            players: host.players(time.tick()),
        });
    }
}

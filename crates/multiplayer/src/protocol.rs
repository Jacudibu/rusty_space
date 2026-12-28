//! Everything that's sent between the host and the clients.

use crate::status::Players;
use crate::version::GameVersion;
use bevy::log::error;
use bevy_renet::renet::ClientId;
use bevy_renet::renet::{
    Bytes, ChannelConfig, ConnectionConfig, DefaultChannel, RenetClient, RenetServer, SendType,
};
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use persistence::data::UniverseSaveData;
use player_commands::{IssuedPlayerCommand, PlayerCommand};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::time::Duration;

/// Messages neither get lost nor overtake each other, because their order is what keeps all universes the same.
const CHANNEL: DefaultChannel = DefaultChannel::ReliableOrdered;

/// The host loses the connection if there's more than that on its way to a client.
/// Even 200,000 ships only need a few megabytes, and there might be a lot of ticks after that.
const MAX_BYTES_ON_THEIR_WAY: usize = 64 * 1024 * 1024;

/// How much is sent to a single client, each time after waiting for [SEND_INTERVAL].
/// Together, that's 9 MBit/s. If it were more than their connection is able to handle, most of it would get lost.
const BYTES_PER_INTERVAL: u64 = 16 * 1024;

/// Usually that's once per frame, but not everyone has the same frame rate.
pub(crate) const SEND_INTERVAL: Duration = Duration::from_millis(15);

/// Universes are sent in parts, so that clients know how much is left.
const UNIVERSE_PART_SIZE: usize = 16 * 1024;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub(crate) enum ToHost {
    /// Has to be the first message. The host might have a completely different version of the game,
    /// so this one always has to stay at the top, and should never change.
    Hello(GameVersion),
    /// Right after that. The host only listens to this if both of them use the same version.
    Join { name: String },
    /// The universe has been loaded, so the next tick may start.
    UniverseLoaded,
    /// Something the player wants to do. The host knows on its own to which faction they belong.
    Command(PlayerCommand),
    /// The client is done with this tick.
    TickCompleted(u32),
    /// The universe of this client is a different one, so it needs a new copy.
    OutOfSync,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub(crate) enum ToClient {
    /// Tells the client why it isn't able to join. Just like [ToHost::Hello], this should never change.
    Refused(String),
    /// The next part of a compressed universe. It's complete as soon as nothing remains.
    UniversePart { data: Vec<u8>, remaining_bytes: u32 },
    /// How many commands of this client are a part of the next tick. Only sent if there are any.
    OwnCommands(u32),
    /// Everything that's necessary to calculate the next tick.
    Tick(TickData),
    /// There aren't any ticks while the game is paused, so it isn't possible to do this with a regular command.
    SetPaused(bool),
    /// Sent whenever something about them has changed.
    Players(Players),
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Default)]
pub(crate) struct TickData {
    /// These are executed at the start of the tick, in exactly this order.
    pub commands: Vec<IssuedPlayerCommand>,
    /// What the universe of the host looked like right before that. Not part of every tick.
    pub checksum: Option<u64>,
}

pub(crate) fn connection_config() -> ConnectionConfig {
    let channels = |max_memory_usage_bytes| {
        let mut channels = DefaultChannel::config();
        for channel in &mut channels {
            if channel.channel_id == u8::from(CHANNEL) {
                *channel = ChannelConfig {
                    channel_id: channel.channel_id,
                    max_memory_usage_bytes,
                    send_type: SendType::ReliableOrdered {
                        // Clients have to wait for whatever got lost, so this shouldn't take too long
                        resend_time: Duration::from_millis(150),
                    },
                };
            }
        }
        channels
    };
    ConnectionConfig {
        available_bytes_per_tick: BYTES_PER_INTERVAL,
        server_channels_config: channels(MAX_BYTES_ON_THEIR_WAY),
        client_channels_config: channels(1024 * 1024),
    }
}

fn encode(message: &impl Serialize) -> Option<Bytes> {
    postcard::to_stdvec(message)
        .inspect_err(|x| error!("Unable to send a message: {x}"))
        .ok()
        .map(Into::into)
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    match postcard::take_from_bytes(bytes) {
        Ok((message, [])) => Ok(message),
        Ok(_) => Err("There's something left at the end".into()),
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) fn send_to_host(client: &mut RenetClient, message: &ToHost) {
    if let Some(bytes) = encode(message) {
        client.send_message(CHANNEL, bytes);
    }
}

/// Same message for all of them.
pub(crate) fn send_to_clients(
    server: &mut RenetServer,
    clients: impl IntoIterator<Item = ClientId>,
    message: &ToClient,
) {
    let mut encoded = None;
    for client in clients {
        if encoded.is_none() {
            encoded = encode(message);
        }
        if let Some(bytes) = &encoded {
            server.send_message(client, CHANNEL, bytes.clone());
        }
    }
}

pub(crate) fn receive_from_host(client: &mut RenetClient) -> Option<Result<ToClient, String>> {
    client.receive_message(CHANNEL).map(|x| decode(&x))
}

pub(crate) fn receive_from_client(
    server: &mut RenetServer,
    client: ClientId,
) -> Option<Result<ToHost, String>> {
    let bytes = server.receive_message(client, CHANNEL);
    bytes.map(|x| decode(&x))
}

/// Turns the universe into messages. 20,000 ships fit into less than one megabyte, which is a lot smaller than a save file.
pub(crate) fn split_universe(data: &UniverseSaveData) -> Result<Vec<ToClient>, String> {
    let encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
    let compressed = postcard::to_io(data, encoder)
        .map_err(|x| x.to_string())?
        .finish()
        .map_err(|x| x.to_string())?;

    let mut remaining_bytes = compressed.len();
    let parts = compressed.chunks(UNIVERSE_PART_SIZE).map(|part| {
        remaining_bytes -= part.len();
        ToClient::UniversePart {
            data: part.to_vec(),
            remaining_bytes: remaining_bytes as u32,
        }
    });
    Ok(parts.collect())
}

/// The opposite of [split_universe], once all of its parts have been put together again.
pub(crate) fn decompress_universe(compressed: &[u8]) -> Result<UniverseSaveData, String> {
    let mut data = Vec::new();
    DeflateDecoder::new(compressed)
        .read_to_end(&mut data)
        .map_err(|x| x.to_string())?;
    decode(&data)
}

#[cfg(test)]
mod test {
    use super::*;

    /// Otherwise, nobody would be able to tell players that they have different versions.
    #[test]
    fn first_messages_never_change() {
        let version = GameVersion {
            name: "1.0".into(),
            game_data: 5,
        };
        let hello = encode(&ToHost::Hello(version)).unwrap();
        assert_eq!([0, 3, b'1', b'.', b'0', 5], *hello);

        let refused = encode(&ToClient::Refused("No".into())).unwrap();
        assert_eq!([0, 2, b'N', b'o'], *refused);
    }
}

//! Exchanges packets with other computers.

use crate::client::Client;
use crate::host::{Host, HostSystems};
use crate::protocol::SEND_INTERVAL;
use crate::status::{MultiplayerStatus, PlayerId};
use bevy::app::{App, Last, Plugin, PostUpdate};
use bevy::log::info;
use bevy::prelude::{IntoScheduleConfigs, Message, Messages, State, World};
use bevy::time::common_conditions::on_real_timer;
use bevy_renet::netcode::{
    ClientAuthentication, ConnectToken, NETCODE_KEY_BYTES, NetcodeClientPlugin,
    NetcodeClientTransport, NetcodeDisconnectReason, NetcodeServerPlugin, NetcodeServerTransport,
    ServerAuthentication, ServerConfig, generate_random_bytes,
};
use bevy_renet::renet::ClientId;
use bevy_renet::{RenetClient, RenetSend, RenetServer};
use common::states::ApplicationState;
use socket2::{Domain, Protocol, Socket, Type};
use std::error::Error;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::Duration;

/// Systems usually don't choose numbers this low whenever a program doesn't care about its port.
pub const DEFAULT_PORT: u16 = 24550;

/// Packets of other programs are ignored. This isn't the version of the game, as nobody would get an explanation then.
const PROTOCOL_ID: u64 = u64::from_le_bytes(*b"rustyspc");

/// Somebody who doesn't answer for that long isn't there anymore.
const TIMEOUT_IN_SECONDS: i32 = 15;

const MAX_CLIENTS: usize = 64;

/// Packets are encrypted, but everyone knows the key. There aren't any secrets in them, and anybody is allowed to join.
const KEY: [u8; NETCODE_KEY_BYTES] = [0; NETCODE_KEY_BYTES];

pub(crate) struct ConnectionPlugin;
impl Plugin for ConnectionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((NetcodeServerPlugin, NetcodeClientPlugin))
            .add_message::<MultiplayerCommand>()
            .configure_sets(PostUpdate, RenetSend.run_if(on_real_timer(SEND_INTERVAL)))
            .add_systems(
                Last,
                execute_commands
                    // They might not be the host anymore after that
                    .before(HostSystems)
                    .run_if(ApplicationState::is_not_loading),
            );
    }
}

/// The result ends up in [MultiplayerStatus].
#[derive(Message, Clone, Debug, PartialEq)]
pub enum MultiplayerCommand {
    /// Lets others join the current universe, so there has to be one. The system chooses a port if it's zero.
    Host { port: u16 },
    /// Replaces the current universe with the one of somebody else. Also works from within the main menu.
    Join(SocketAddr),
    /// Stops hosting, or leaves the universe of somebody else.
    Leave,
    /// Only the host is able to do that. They can't join again until there's a [Self::LetBackIn].
    Remove(PlayerId),
    /// Whoever has been removed may join again.
    LetBackIn(PlayerId),
}

/// Players may leave out the port.
pub fn parse_address(text: &str) -> Result<SocketAddr, String> {
    let text = text.trim();
    if let Ok(address) = text.parse() {
        return Ok(address);
    }
    match text.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(ip) => Ok(SocketAddr::new(ip, DEFAULT_PORT)),
        Err(_) => Err(format!("'{text}' is not an IP address.")),
    }
}

fn execute_commands(world: &mut World) {
    let mut messages = world.resource_mut::<Messages<MultiplayerCommand>>();
    let commands: Vec<_> = messages.drain().collect();

    for command in commands {
        let is_offline = matches!(
            world.resource::<MultiplayerStatus>(),
            MultiplayerStatus::Offline(_)
        );
        let result = match command {
            MultiplayerCommand::Leave => {
                leave(world);
                continue;
            }
            MultiplayerCommand::Remove(id) => {
                Host::remove_player(world, id);
                continue;
            }
            MultiplayerCommand::LetBackIn(id) => {
                if let Some(mut host) = world.get_resource_mut::<Host>() {
                    host.let_back_in(id);
                }
                continue;
            }
            _ if !is_offline => {
                info!("Ignoring {command:?}, there's already another game.");
                continue;
            }
            MultiplayerCommand::Host { .. } if !is_in_game(world) => {
                info!("Ignoring {command:?}, there's nothing to join.");
                continue;
            }
            MultiplayerCommand::Host { port } => {
                host(world, port).map_err(|x| format!("Unable to use port {port}: {x}"))
            }
            MultiplayerCommand::Join(address) => {
                join(world, address).map_err(|x| format!("Unable to connect to {address}: {x}"))
            }
        };
        let status = result.unwrap_or_else(|problem| MultiplayerStatus::Offline(Some(problem)));
        info!("{status:?}");
        world.insert_resource(status);
    }
}

fn is_in_game(world: &World) -> bool {
    let state = world.resource::<State<ApplicationState>>();
    state.get() == &ApplicationState::InGame
}

fn host(world: &mut World, port: u16) -> io::Result<MultiplayerStatus> {
    let socket = create_host_socket(port)?;
    let port = socket.local_addr()?.port();
    let config = ServerConfig {
        current_time: Duration::ZERO,
        max_clients: MAX_CLIENTS,
        protocol_id: PROTOCOL_ID,
        // Only used to check something that we've turned off
        public_addresses: Vec::new(),
        authentication: ServerAuthentication::Unsecure,
    };
    let transport = NetcodeServerTransport::new(config, socket)?;
    Host::start(world);
    world.insert_resource(transport);
    Ok(MultiplayerStatus::Hosting {
        port,
        local_ip: find_local_ip(),
        players: world.resource::<Host>().players().clone(),
        removed: Vec::new(),
    })
}

/// Where somebody comes from. Without accounts, that's the only way to recognize them the next time.
///
/// Everyone behind the same router might have the same one.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct Origin(IpAddr);

impl Origin {
    pub(crate) fn find(
        transport: Option<&NetcodeServerTransport>,
        client: ClientId,
    ) -> Option<Self> {
        let address = transport?.client_addr(client)?;
        Some(address.ip().into())
    }
}

impl From<IpAddr> for Origin {
    fn from(ip: IpAddr) -> Self {
        // Our socket turns IPv4 addresses into IPv6 ones
        Self(match ip.to_canonical() {
            IpAddr::V4(ip) => ip.into(),
            IpAddr::V6(ip) => {
                // The first half belongs to the network. Computers regularly choose a new second one.
                let network = ip.to_bits() & (u128::MAX << 64);
                Ipv6Addr::from_bits(network).into()
            }
        })
    }
}

/// Accepts IPv6 as well as IPv4, unless the system only knows the latter.
fn create_host_socket(port: u16) -> io::Result<UdpSocket> {
    let bind_to_both = || {
        let socket = Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::UDP))?;
        // Every system has a different default for this one
        socket.set_only_v6(false)?;
        socket.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)).into())?;
        Ok(socket.into())
    };
    bind_to_both().or_else(|_: io::Error| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)))
}

fn find_local_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // This doesn't send anything, but the system has to decide which network it would use. Nobody owns that address.
    let anyone = Ipv4Addr::new(192, 0, 2, 1);
    socket.connect((anyone, DEFAULT_PORT)).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

fn join(world: &mut World, address: SocketAddr) -> Result<MultiplayerStatus, Box<dyn Error>> {
    let any_address: IpAddr = if address.is_ipv4() {
        Ipv4Addr::UNSPECIFIED.into()
    } else {
        Ipv6Addr::UNSPECIFIED.into()
    };
    let socket = UdpSocket::bind((any_address, 0))?;
    // It has to be valid for longer than anybody is going to host a game. Doesn't depend on the clock, that one could be wrong.
    let valid_for_seconds = u32::MAX.into();
    let connect_token = ConnectToken::generate(
        Duration::ZERO,
        PROTOCOL_ID,
        valid_for_seconds,
        u64::from_le_bytes(generate_random_bytes()),
        TIMEOUT_IN_SECONDS,
        vec![address],
        None,
        &KEY,
    )?;
    let authentication = ClientAuthentication::Secure { connect_token };
    let transport = NetcodeClientTransport::new(Duration::ZERO, authentication, socket)?;
    Client::start(world);
    world.insert_resource(transport);
    Ok(MultiplayerStatus::Connecting(address))
}

fn leave(world: &mut World) {
    Client::stop(world);
    if world.remove_resource::<Host>().is_some()
        && let Some(mut server) = world.remove_resource::<RenetServer>()
        && let Some(mut transport) = world.remove_resource::<NetcodeServerTransport>()
    {
        transport.disconnect_all(&mut server);
    }
    // If the connection was already lost, there's no need to remember the reason any longer
    world.insert_resource(MultiplayerStatus::Offline(None));
}

/// Says goodbye to the host.
///
/// # Returns
/// Why the connection has already been lost before that.
pub(crate) fn close(world: &mut World) -> Option<String> {
    world.remove_resource::<RenetClient>();
    let mut transport = world.remove_resource::<NetcodeClientTransport>()?;
    let reason = transport.disconnect_reason();
    transport.disconnect();

    let reason = match reason? {
        NetcodeDisconnectReason::ConnectionRequestTimedOut
        | NetcodeDisconnectReason::ConnectionResponseTimedOut => "The host didn't answer.",
        NetcodeDisconnectReason::ConnectionDenied => "There are too many players.",
        NetcodeDisconnectReason::DisconnectedByServer => "The host has left the game.",
        _ => "Lost the connection to the host.",
    };
    Some(reason.into())
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::without_port("192.168.0.1", Ok(([192, 168, 0, 1], DEFAULT_PORT).into()))]
    #[case::with_port("192.168.0.1:1234", Ok(([192, 168, 0, 1], 1234).into()))]
    #[case::copied_with_spaces(" 192.168.0.1 ", Ok(([192, 168, 0, 1], DEFAULT_PORT).into()))]
    #[case::ipv6("::1", Ok((Ipv6Addr::LOCALHOST, DEFAULT_PORT).into()))]
    #[case::ipv6_in_brackets("[::1]", Ok((Ipv6Addr::LOCALHOST, DEFAULT_PORT).into()))]
    #[case::ipv6_with_port("[::1]:1234", Ok((Ipv6Addr::LOCALHOST, 1234).into()))]
    #[case::nonsense("my friend", Err("'my friend' is not an IP address.".into()))]
    #[case::nothing("", Err("'' is not an IP address.".into()))]
    fn addresses(#[case] text: &str, #[case] expected: Result<SocketAddr, String>) {
        assert_eq!(expected, parse_address(text));
    }

    #[rstest]
    #[case::same_ipv4("1.2.3.4", "1.2.3.4", true)]
    #[case::other_ipv4("1.2.3.4", "1.2.3.5", false)]
    #[case::ipv4_through_an_ipv6_socket("1.2.3.4", "::ffff:1.2.3.4", true)]
    #[case::other_ipv4_through_an_ipv6_socket("::ffff:1.2.3.5", "::ffff:1.2.3.4", false)]
    #[case::same_ipv6_network("2001:db8:0:1::1", "2001:db8:0:1:2:3:4:5", true)]
    #[case::other_ipv6_network("2001:db8:0:1::1", "2001:db8:0:2::1", false)]
    fn origins(#[case] first: &str, #[case] second: &str, #[case] is_same: bool) {
        let [first, second] = [first, second].map(|x| Origin::from(x.parse::<IpAddr>().unwrap()));
        assert_eq!(is_same, first == second);
    }
}

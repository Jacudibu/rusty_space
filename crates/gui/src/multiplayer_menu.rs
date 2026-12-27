use bevy::app::{App, Plugin, Update};
use bevy::asset::io::file::FileAssetReader;
use bevy::ecs::system::SystemParam;
use bevy::log::warn;
use bevy::prelude::{IntoScheduleConfigs, MessageWriter, Res, ResMut, Resource, resource_changed};
use bevy_egui::egui::{Color32, Grid, ProgressBar, TextEdit, Ui};
use multiplayer::{
    DEFAULT_PORT, JoinedPlayer, MAX_NAME_LENGTH, MultiplayerCommand, MultiplayerStatus, PlayerName,
    PlayerState, Players, RemovedPlayer, parse_address,
};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// For everything that stops the game or is about to stop it.
pub const WARNING_COLOR: Color32 = Color32::from_rgb(255, 200, 0);

/// Lets players host a game from within the game menu, and join one from within the main menu.
pub struct MultiplayerMenuPlugin;
impl Plugin for MultiplayerMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerName>()
            .init_resource::<PlayerNamePath>()
            .init_resource::<EnteredAddress>()
            .add_systems(
                Update,
                load_player_name.run_if(resource_changed::<PlayerNamePath>),
            );
    }
}

/// Where the name of the player is stored, so that they only have to enter it once.
#[derive(Resource)]
pub struct PlayerNamePath(pub PathBuf);

impl Default for PlayerNamePath {
    fn default() -> Self {
        Self(FileAssetReader::get_base_path().join("saves/player_name.txt"))
    }
}

/// Does nothing if they've already chosen another one for this session.
fn load_player_name(mut name: ResMut<PlayerName>, path: Res<PlayerNamePath>) {
    if !name.0.is_empty() {
        return;
    }
    match fs::read_to_string(&path.0) {
        Ok(text) => name.0 = text.trim().into(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => warn!("Unable to read {}: {error}", path.0.display()),
    }
}

fn save_player_name(name: &str, path: &Path) -> io::Result<()> {
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }
    fs::write(path, name)
}

/// Whatever the player has typed in so far.
#[derive(Resource, Default)]
struct EnteredAddress {
    text: String,
    /// Why nothing has happened after clicking on a button.
    problem: Option<String>,
}

#[derive(SystemParam)]
pub struct MultiplayerMenu<'w> {
    status: Res<'w, MultiplayerStatus>,
    name: ResMut<'w, PlayerName>,
    name_path: Res<'w, PlayerNamePath>,
    address: ResMut<'w, EnteredAddress>,
    commands: MessageWriter<'w, MultiplayerCommand>,
}

impl MultiplayerMenu<'_> {
    pub fn draw(&mut self, ui: &mut Ui) {
        ui.strong("Multiplayer");
        self.draw_status(ui, |menu, ui| {
            menu.draw_name(ui);
            if ui.button("Host this game").clicked() {
                menu.start(Ok(MultiplayerCommand::Host { port: DEFAULT_PORT }));
            }
        });
    }

    /// For somebody who isn't in any game yet.
    pub fn draw_join(&mut self, ui: &mut Ui) {
        self.draw_status(ui, |menu, ui| {
            menu.draw_name(ui);
            ui.horizontal(|ui| {
                let join = ui.button("Join");
                let text = TextEdit::singleline(&mut menu.address.text).hint_text("IP address");
                ui.add(text);
                if join.clicked() {
                    let address = parse_address(&menu.address.text);
                    menu.start(address.map(MultiplayerCommand::Join));
                }
            });
        });
    }

    /// Whether we've joined somebody else, or are about to do so.
    pub fn is_client(&self) -> bool {
        self.status.is_client()
    }

    /// The universe is about to disappear, so nobody else is able to stay in there with us.
    pub fn leave(&mut self) {
        self.commands.write(MultiplayerCommand::Leave);
    }

    /// For somebody who doesn't want to wait for the host any longer.
    pub fn leave_if_client(&mut self) {
        if self.is_client() {
            self.leave();
        }
    }

    fn draw_status(&mut self, ui: &mut Ui, draw_offline: impl FnOnce(&mut Self, &mut Ui)) {
        let leave_text = match &*self.status {
            MultiplayerStatus::Offline(problem) => {
                let problem = problem.clone();
                draw_offline(self, ui);
                for problem in [&self.address.problem, &problem].into_iter().flatten() {
                    ui.colored_label(WARNING_COLOR, problem);
                }
                return;
            }
            MultiplayerStatus::Hosting {
                port,
                local_ip,
                players,
                removed,
            } => {
                draw_players(ui, players, &mut self.commands);
                draw_removed_players(ui, removed, &mut self.commands);
                match local_ip {
                    Some(ip) => ui.label(format!("Same network: {ip}")),
                    None => ui.label("There doesn't seem to be a network"),
                };
                ui.label(format!("Port: {port}"));
                "Stop hosting"
            }
            MultiplayerStatus::Connecting(address) => {
                ui.label(format!("Connecting to {address}..."));
                "Cancel"
            }
            MultiplayerStatus::Downloading { progress } => {
                ui.label("Downloading the universe...");
                ui.add(ProgressBar::new(*progress).show_percentage());
                "Cancel"
            }
            MultiplayerStatus::Playing { players } => {
                draw_players(ui, players, &mut self.commands);
                "Leave"
            }
        };
        if ui.button(leave_text).clicked() {
            self.leave();
        }
    }

    fn draw_name(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Name");
            let text = TextEdit::singleline(&mut self.name.0)
                .hint_text("What others call you")
                .char_limit(MAX_NAME_LENGTH);
            ui.add(text);
        });
    }

    fn start(&mut self, command: Result<MultiplayerCommand, String>) {
        let name = self.name.0.trim();
        self.address.problem = if name.is_empty() {
            Some("Everyone else needs to know your name.".into())
        } else {
            match command {
                Ok(command) => {
                    self.commands.write(command);
                    if let Err(error) = save_player_name(name, &self.name_path.0) {
                        warn!("Unable to remember the name of the player: {error}");
                    }
                    None
                }
                Err(problem) => Some(problem),
            }
        };
    }
}

fn draw_players(ui: &mut Ui, players: &Players, commands: &mut MessageWriter<MultiplayerCommand>) {
    // Only the host is able to remove somebody
    let is_host = players.own_id.is_none();
    Grid::new("Players").show(ui, |ui| {
        ui.label(add_you(&players.host, is_host));
        ui.label("Host");
        ui.end_row();

        for player in &players.joined {
            ui.label(add_you(&player.name, players.own_id == Some(player.id)));
            let text = describe_connection(player);
            match player.state {
                PlayerState::Plays => ui.label(text),
                PlayerState::Joins | PlayerState::FallsBehind => {
                    ui.colored_label(WARNING_COLOR, text)
                }
            };
            if is_host && ui.button("Remove").clicked() {
                commands.write(MultiplayerCommand::Remove(player.id));
            }
            ui.end_row();
        }
    });
}

fn add_you(name: &str, is_you: bool) -> String {
    let suffix = if is_you { " (you)" } else { "" };
    format!("{name}{suffix}")
}

fn describe_connection(player: &JoinedPlayer) -> String {
    let latency = match player.latency {
        Some(milliseconds) => format!("{milliseconds} ms"),
        None => "...".into(),
    };
    match player.state {
        PlayerState::Plays => latency,
        PlayerState::Joins => "Joining".into(),
        PlayerState::FallsBehind => format!("{latency}, too slow"),
    }
}

fn draw_removed_players(
    ui: &mut Ui,
    players: &[RemovedPlayer],
    commands: &mut MessageWriter<MultiplayerCommand>,
) {
    if players.is_empty() {
        return;
    }
    ui.label("Not allowed to join:");
    Grid::new("Removed players").show(ui, |ui| {
        for player in players {
            ui.label(&player.name);
            if ui.button("Let back in").clicked() {
                commands.write(MultiplayerCommand::LetBackIn(player.id));
            }
            ui.end_row();
        }
    });
}

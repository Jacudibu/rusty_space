use bevy::app::{App, Plugin};
use bevy::ecs::system::SystemParam;
use bevy::prelude::{MessageWriter, Res, ResMut, Resource};
use bevy_egui::egui::{Color32, ProgressBar, TextEdit, Ui};
use multiplayer::{DEFAULT_PORT, MultiplayerCommand, MultiplayerStatus, Players, parse_address};

/// For everything that stops the game or is about to stop it.
const WARNING_COLOR: Color32 = Color32::from_rgb(255, 200, 0);

/// Lets players host and join a game. This is a part of the save menu, as both of them replace the entire universe.
pub struct MultiplayerMenuPlugin;
impl Plugin for MultiplayerMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EnteredAddress>();
    }
}

/// Whatever the player has typed in so far.
#[derive(Resource, Default)]
struct EnteredAddress {
    text: String,
    problem: Option<String>,
}

#[derive(SystemParam)]
pub struct MultiplayerMenu<'w> {
    status: Res<'w, MultiplayerStatus>,
    address: ResMut<'w, EnteredAddress>,
    commands: MessageWriter<'w, MultiplayerCommand>,
}

impl MultiplayerMenu<'_> {
    pub fn is_client(&self) -> bool {
        self.status.is_client()
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let leave_text = match &*self.status {
            MultiplayerStatus::Offline(_) => {
                self.draw_offline(ui);
                return;
            }
            MultiplayerStatus::Hosting {
                port,
                local_ip,
                players,
            } => {
                draw_players(ui, players);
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
                draw_players(ui, players);
                "Leave"
            }
        };
        if ui.button(leave_text).clicked() {
            self.commands.write(MultiplayerCommand::Leave);
        }
    }

    fn draw_offline(&mut self, ui: &mut Ui) {
        ui.collapsing("Multiplayer", |ui| {
            let host = ui.button("Host this game");
            if host.clicked() {
                self.commands
                    .write(MultiplayerCommand::Host { port: DEFAULT_PORT });
                self.address.problem = None;
            }
            ui.horizontal(|ui| {
                let join = ui.button("Join");
                let text = TextEdit::singleline(&mut self.address.text).hint_text("IP address");
                ui.add(text);
                if join.clicked() {
                    self.join();
                }
            });
            if let Some(problem) = &self.address.problem {
                ui.colored_label(WARNING_COLOR, problem);
            }
        });
        if let MultiplayerStatus::Offline(Some(problem)) = &*self.status {
            ui.colored_label(WARNING_COLOR, problem);
        }
    }

    fn join(&mut self) {
        self.address.problem = match parse_address(&self.address.text) {
            Ok(address) => {
                self.commands.write(MultiplayerCommand::Join(address));
                None
            }
            Err(problem) => Some(problem),
        };
    }
}

fn draw_players(ui: &mut Ui, players: &Players) {
    ui.label(match players.total {
        1 => "Nobody else is here".into(),
        total => format!("{total} players"),
    });
    if players.waiting_for > 0 {
        ui.colored_label(
            WARNING_COLOR,
            format!("Waiting for {} of them...", players.waiting_for),
        );
    }
}

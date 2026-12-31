//! Everything players need to command entire fleets.

mod editor;
mod join_menu;
mod list;
mod overview;
mod selected_fleet;

pub use join_menu::{JoinMenu, draw_join_menu};
pub use overview::FleetOverview;

use crate::fleets::editor::FleetEditor;
use bevy::app::{App, Plugin, Update};
use bevy::prelude::{
    ButtonInput, Commands, IntoScheduleConfigs, KeyCode, OnExit, Res, ResMut, Resource, in_state,
};
use bevy_egui::EguiPrimaryContextPass;
use common::session_data::{Fleet, FleetId, Fleets};
use common::states::ApplicationState;
use common::types::persistent_entity_id::PersistentShipId;
use player_commands::{PlayerCommand, PlayerCommandWriter, SentCommand};
use player_input::Selection;

const TOGGLE_KEY: KeyCode = KeyCode::KeyG;

pub struct FleetPlugin;
impl Plugin for FleetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FleetWindow>()
            .add_systems(OnExit(ApplicationState::InGame), reset)
            .add_systems(
                Update,
                (toggle_list, select_new_fleet).run_if(in_state(ApplicationState::InGame)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                (
                    list::draw_list,
                    selected_fleet::draw_selected_fleet,
                    editor::draw_editor,
                )
                    .run_if(in_state(ApplicationState::InGame)),
            );
    }
}

/// The list of all fleets, and whatever the player has just changed about them.
#[derive(Resource, Default)]
pub struct FleetWindow {
    pub is_open: bool,
    /// Until these have been executed, everything should look as if that has already happened.
    sent: Vec<(SentCommand, PlayerCommand)>,
    new_fleet: Option<NewFleet>,
    editor: Option<FleetEditor>,
}

/// Nobody knows its id before it exists.
struct NewFleet {
    command: SentCommand,
    name: String,
    /// The latest one that isn't new.
    previous: Option<FleetId>,
    /// Whether the player wants to decide what it should consist of.
    is_edited: bool,
}

impl FleetWindow {
    pub fn send(&mut self, player_commands: &mut PlayerCommandWriter, command: PlayerCommand) {
        self.sent.retain(|(x, _)| player_commands.is_pending(*x));
        let sent = player_commands.send(command.clone());
        self.sent.push((sent, command));
    }

    /// Whatever the player has changed about another fleet without applying it is lost.
    pub fn edit(&mut self, id: FleetId, fleet: &Fleet) {
        self.editor = Some(FleetEditor::new(id, fleet));
    }

    /// The new fleet will be selected as soon as it exists.
    pub fn create_fleet(
        &mut self,
        player_commands: &mut PlayerCommandWriter,
        fleets: &Fleets,
        ships: Vec<PersistentShipId>,
        is_edited: bool,
    ) {
        let name = self.find_name(player_commands, fleets);
        let command = PlayerCommand::CreateFleet {
            name: name.clone(),
            ships,
        };
        self.send(player_commands, command);
        self.new_fleet = self.sent.last().map(|(command, _)| NewFleet {
            command: *command,
            name,
            previous: fleets.iter().last().map(|(id, _)| id),
            is_edited,
        });
    }

    /// The first one that's still free.
    fn find_name(&self, player_commands: &PlayerCommandWriter, fleets: &Fleets) -> String {
        let existing = self.fleets(player_commands, fleets).into_iter();
        let mut names: Vec<_> = existing.map(|(_, fleet)| fleet.name).collect();
        for command in self.pending(player_commands) {
            if let PlayerCommand::CreateFleet { name, .. } = command {
                names.push(name.clone());
            }
        }
        (1..)
            .map(|x| format!("Fleet {x}"))
            .find(|x| !names.contains(x))
            .unwrap()
    }

    fn pending(
        &self,
        player_commands: &PlayerCommandWriter,
    ) -> impl Iterator<Item = &PlayerCommand> {
        (self.sent.iter())
            .filter(|(sent, _)| player_commands.is_pending(*sent))
            .map(|(_, command)| command)
    }

    /// All fleets of the player, the way they are about to be.
    pub fn fleets(
        &self,
        player_commands: &PlayerCommandWriter,
        fleets: &Fleets,
    ) -> Vec<(FleetId, Fleet)> {
        (fleets.of(player_commands.faction()))
            .filter_map(|(id, fleet)| Some((id, self.with_changes(player_commands, id, fleet)?)))
            .collect()
    }

    /// Returns None if it's about to be disbanded.
    fn with_changes(
        &self,
        player_commands: &PlayerCommandWriter,
        id: FleetId,
        fleet: &Fleet,
    ) -> Option<Fleet> {
        let mut result = fleet.clone();
        for command in self.pending(player_commands) {
            match command {
                PlayerCommand::RenameFleet { fleet, name } if *fleet == id => {
                    result.name = name.clone();
                }
                PlayerCommand::GiveFleetOrder {
                    fleet,
                    order,
                    insertion_mode,
                } if *fleet == id => result.add_order(order.clone(), *insertion_mode),
                PlayerCommand::CancelFleetOrder { fleet, order } if *fleet == id => {
                    result.cancel_order(*order);
                }
                PlayerCommand::StopFleet { fleet } if *fleet == id => result.stop(),
                PlayerCommand::ResupplyFleet { fleet } if *fleet == id => result.start_resupply(),
                PlayerCommand::ChangeFleetSupplies { fleet, supplies } if *fleet == id => {
                    result.supplies = *supplies;
                }
                PlayerCommand::PlanFleet { fleet, ships } if *fleet == id => {
                    result.set_wanted_ships(ships.iter().map(|(id, x)| (*id, *x)));
                }
                PlayerCommand::DisbandFleet { fleet } if *fleet == id => return None,
                _ => {}
            }
        }
        Some(result)
    }
}

/// Other universes have other fleets.
fn reset(mut commands: Commands) {
    commands.insert_resource(FleetWindow::default());
}

fn toggle_list(keys: Res<ButtonInput<KeyCode>>, mut window: ResMut<FleetWindow>) {
    if keys.just_pressed(TOGGLE_KEY) {
        window.is_open = !window.is_open;
    }
}

fn select_new_fleet(
    mut window: ResMut<FleetWindow>,
    player_commands: PlayerCommandWriter,
    fleets: Res<Fleets>,
    mut selection: Selection,
) {
    let is_done = |x: &NewFleet| !player_commands.is_pending(x.command);
    if !window.new_fleet.as_ref().is_some_and(is_done) {
        return;
    }
    let new = window.new_fleet.take().unwrap();
    let fleet = (fleets.of(player_commands.faction()))
        .find(|(id, fleet)| Some(*id) > new.previous && fleet.name == new.name);
    if let Some((id, fleet)) = fleet {
        selection.replace_with_fleet(id);
        if new.is_edited {
            window.edit(id, fleet);
        }
    }
}

use bevy::input::ButtonInput;
use bevy::prelude::{App, IntoScheduleConfigs, KeyCode, Plugin, Res, State, Update, in_state};
use common::states::{ApplicationState, SimulationState};
use player_commands::{PlayerCommand, PlayerCommandWriter};

/// Lets the user pause the game.
pub struct PausingPlugin;
impl Plugin for PausingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            toggle_pause.run_if(in_state(ApplicationState::InGame)),
        );
    }
}

fn toggle_pause(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    current_state: Res<State<SimulationState>>,
    mut commands: PlayerCommandWriter,
) {
    if keyboard_input.just_pressed(KeyCode::Space) {
        let is_running = current_state.get() == &SimulationState::Running;
        commands.send(PlayerCommand::SetPaused(is_running));
    }
}

use crate::EntityIsSelected;
use crate::MouseCursor;
use crate::waypoints::{WaypointHandleSystems, WaypointHandles};
use bevy::app::App;
use bevy::input::ButtonInput;
use bevy::prelude::{IntoScheduleConfigs, KeyCode, MouseButton, Plugin, Query, Res, Update, With};
use common::commands::TaskInsertionMode;
use common::components::{Owner, Ship};
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use player_commands::{PlayerCommand, PlayerCommandWriter, RequestedTask};

/// Adds ways through which the user can control ships manually.
pub struct ShipCommandsPlugin;
impl Plugin for ShipCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, send_move_command.after(WaypointHandleSystems));
    }
}

/// This [System] sends a move command when the user right clicks into empty space whilst having their own ships selected.
pub(crate) fn send_move_command(
    mouse_input: Res<ButtonInput<MouseButton>>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    selected_ships: Query<(&Ship, &Owner), With<EntityIsSelected>>,
    mouse_cursor: Res<MouseCursor>,
    waypoint_handles: Res<WaypointHandles>,
    mut commands: PlayerCommandWriter,
) {
    if !mouse_input.just_released(MouseButton::Right)
        || waypoint_handles.has_caught_click(MouseButton::Right)
    {
        return;
    }

    let Some(position) = &mouse_cursor.sector_space else {
        return;
    };

    let our_ships: Vec<_> = selected_ships
        .iter()
        .filter(|(_, owner)| commands.owns(owner))
        .map(|(ship, _)| ship.id())
        .collect();
    if our_ships.is_empty() {
        return;
    }

    commands.send(PlayerCommand::GiveTask {
        ships: our_ships,
        task: RequestedTask::MoveToPosition {
            position: LocalHexPosition::new(
                position.coordinates,
                position.sector_position.local_position,
            ),
        },
        insertion_mode: if keyboard_input.pressed(KeyCode::ControlLeft) {
            TaskInsertionMode::Prepend
        } else {
            TaskInsertionMode::Append
        },
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MouseSectorPosition;
    use bevy::prelude::{Entity, Vec2};
    use common::components::LocalPlayerFaction;
    use common::session_data::ship_configs::MOCK_TRANSPORT_SHIP_CONFIG_ID;
    use common::types::persistent_entity_id::{PersistentFactionId, PersistentShipId};
    use common::types::sector_position::SectorPosition;
    use hexx::Hex;
    use player_commands::IssuedPlayerCommand;
    use test_utils::test_events;

    #[test]
    fn right_clicking_with_selected_ship_should_send_move_command() {
        let player_faction = PersistentFactionId::next();
        let someone_else = PersistentFactionId::next();

        let mut app = App::new();
        app.add_plugins(ShipCommandsPlugin);
        app.add_message::<IssuedPlayerCommand>();
        app.insert_resource(LocalPlayerFaction {
            faction_id: player_faction,
        });
        app.init_resource::<ButtonInput<MouseButton>>();
        app.init_resource::<ButtonInput<KeyCode>>();
        app.init_resource::<WaypointHandles>();

        let coordinates = Hex::new(1, 2);
        let local_position = Vec2::new(50.0, 50.0);
        app.insert_resource(MouseCursor {
            sector_space: Some(MouseSectorPosition {
                coordinates,
                sector_position: SectorPosition {
                    sector: Entity::PLACEHOLDER.into(),
                    local_position,
                },
            }),
            ..Default::default()
        });

        let [_, our_ship] = [someone_else, player_faction].map(|faction_id| {
            let id = PersistentShipId::next();
            app.world_mut().spawn((
                Ship::new(id, MOCK_TRANSPORT_SHIP_CONFIG_ID),
                EntityIsSelected {},
                Owner { faction_id },
            ));
            id
        });

        let mut mouse_input = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse_input.press(MouseButton::Right);
        app.update();
        test_events::<IssuedPlayerCommand, _>(&mut app, |mut commands| {
            assert_eq!(None, commands.next());
        });

        let mut mouse_input = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse_input.release(MouseButton::Right);
        app.update();
        test_events::<IssuedPlayerCommand, _>(&mut app, |mut commands| {
            let expected = IssuedPlayerCommand {
                faction: player_faction,
                command: PlayerCommand::GiveTask {
                    ships: vec![our_ship],
                    task: RequestedTask::MoveToPosition {
                        position: LocalHexPosition::new(coordinates, local_position),
                    },
                    insertion_mode: TaskInsertionMode::Append,
                },
            };
            assert_eq!(Some(&expected), commands.next());
            assert_eq!(None, commands.next());
        });
    }
}

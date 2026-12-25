use crate::EntityIsSelected;
use crate::MouseCursor;
use bevy::app::App;
use bevy::input::ButtonInput;
use bevy::prelude::{
    Entity, KeyCode, MessageWriter, MouseButton, Plugin, Query, Res, Update, With,
};
use common::components::task_queue::TaskQueue;
use common::components::{LocalPlayerFaction, Owner};
use common::events::task_events::{InsertTaskIntoQueueCommand, TaskInsertionMode};
use common::types::map_layout::MapLayout;
use common::types::ship_tasks::MoveToPosition;

/// Adds ways through which the user can send command-events to control ships manually.
/// The same events may be used by AI.
pub struct ShipCommandsPlugin;
impl Plugin for ShipCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, send_move_command);
    }
}

/// This [System] sends a move command when the user right clicks into empty space whilst having their own ships selected.
#[allow(clippy::type_complexity)]
pub(crate) fn send_move_command(
    mouse_input: Res<ButtonInput<MouseButton>>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    selected_ships: Query<(Entity, &Owner), (With<EntityIsSelected>, With<TaskQueue>)>,
    player_faction: Res<LocalPlayerFaction>,
    mouse_cursor: Res<MouseCursor>,
    mut event_writer: MessageWriter<InsertTaskIntoQueueCommand>,
    map_layout: Res<MapLayout>,
) {
    if !mouse_input.just_released(MouseButton::Right) {
        return;
    }

    let Some(position) = &mouse_cursor.sector_space else {
        return;
    };

    let global_position = position.sector_position.local_position
        + map_layout.hex_layout.hex_to_world_pos(position.coordinates);

    let our_ships = selected_ships
        .iter()
        .filter(|(_, owner)| player_faction.owns(owner));

    event_writer.write_batch(our_ships.map(|(entity, _)| {
        InsertTaskIntoQueueCommand {
            entity,
            task: MoveToPosition {
                sector_position: position.sector_position,
                global_position,
            }
            .into(),
            insertion_mode: if keyboard_input.pressed(KeyCode::ControlLeft) {
                TaskInsertionMode::Prepend
            } else {
                TaskInsertionMode::Append
            },
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EntityIsSelected;
    use crate::{MouseCursor, MouseSectorPosition};
    use bevy::input::ButtonInput;
    use bevy::prelude::{MouseButton, Vec2};
    use common::components::task_kind::TaskKind;
    use common::types::entity_wrappers::SectorEntity;
    use common::types::persistent_entity_id::PersistentFactionId;
    use common::types::sector_position::SectorPosition;
    use hexx::Hex;
    use test_utils::test_events;

    fn build_test_app(player_faction: PersistentFactionId) -> App {
        let mut app = App::new();
        app.insert_resource(LocalPlayerFaction {
            faction_id: player_faction,
        });
        app.add_plugins(ShipCommandsPlugin);
        app.add_message::<InsertTaskIntoQueueCommand>();
        app.insert_resource(ButtonInput::<MouseButton>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(MouseCursor::default());
        app.insert_resource(MapLayout::default());
        app
    }

    #[test]
    fn right_clicking_with_selected_ship_should_send_move_command() {
        let player_faction = PersistentFactionId::next();
        let someone_else = PersistentFactionId::next();
        let mut app = build_test_app(player_faction);

        let [_, entity] = [someone_else, player_faction].map(|faction_id| {
            app.world_mut()
                .spawn((
                    TaskQueue::default(),
                    EntityIsSelected {},
                    Owner { faction_id },
                ))
                .id()
        });

        let sector_position = SectorPosition {
            local_position: Vec2::new(50.0, 50.0),
            sector: SectorEntity::from(Entity::from_raw_u32(42).unwrap()),
        };

        app.world_mut().resource_mut::<MouseCursor>().sector_space = Some(MouseSectorPosition {
            coordinates: Hex::default(),
            sector_position,
        });
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);

        app.update();

        test_events::<InsertTaskIntoQueueCommand, _>(&mut app, |mut events| {
            assert!(events.next().is_none())
        });

        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Right);

        app.update();

        test_events::<InsertTaskIntoQueueCommand, _>(&mut app, |mut events| {
            let event = events.next().unwrap();
            assert_eq!(event.entity, entity);

            let TaskKind::MoveToPosition { data } = &event.task else {
                panic!("Unexpected task: {}", event.task.name());
            };
            assert_eq!(
                data.sector_position.local_position,
                sector_position.local_position
            );
            assert_eq!(data.sector_position.sector, sector_position.sector);

            assert!(
                events.next().is_none(),
                "Players may only command their own ships"
            );
        });
    }
}

use crate::fleets::FleetWindow;
use bevy::ecs::system::SystemParam;
use bevy::prelude::{Entity, Query, Res, With};
use bevy_egui::egui::Ui;
use common::components::ship_behavior::ShipBehavior;
use common::components::{Guns, Owner, Ship};
use common::session_data::Fleets;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use common::types::ship_behaviors::FleetBehavior;
use common::types::ship_role::ShipRole;
use player_commands::{PlayerCommand, PlayerCommandWriter};

/// Everything that's required to send lots of ships to a fleet at once.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct JoinMenu<'w, 's> {
    fleets: Res<'w, Fleets>,
    warships: Query<
        'w,
        's,
        (
            &'static Ship,
            &'static Owner,
            Option<&'static ShipBehavior<FleetBehavior>>,
        ),
        With<Guns>,
    >,
}

/// Lets the player choose a fleet for all of our warships. There's nothing to see if there aren't any.
pub fn draw_join_menu(
    ui: &mut Ui,
    menu: &JoinMenu,
    entities: &[Entity],
    window: &mut FleetWindow,
    player_commands: &mut PlayerCommandWriter,
) {
    let warships = entities.iter().filter_map(|x| menu.warships.get(*x).ok());
    let mut warships: Vec<_> = warships
        .filter(|(_, owner, _)| player_commands.owns(owner))
        .map(|(ship, _, behavior)| (ship.id(), behavior.map(|x| x.fleet)))
        .collect();
    if warships.is_empty() {
        return;
    }
    warships.sort_unstable();

    let ships = || warships.iter().map(|(ship, _)| *ship).collect::<Vec<_>>();
    let text = match warships.len() {
        x if x == entities.len() => "Join Fleet".to_string(),
        1 => "Join Fleet (1 warship)".to_string(),
        x => format!("Join Fleet ({x} warships)"),
    };
    ui.menu_button(text, |ui| {
        for (id, fleet) in window.fleets(player_commands, &menu.fleets) {
            let is_everyone_there = warships.iter().all(|(_, x)| *x == Some(id));
            if !is_everyone_there && ui.button(&fleet.name).clicked() {
                let command = PlayerCommand::JoinFleet {
                    fleet: id,
                    ships: ships(),
                };
                player_commands.send(command);
            }
        }
        if ui.button("New Fleet").clicked() {
            window.create_fleet(player_commands, &menu.fleets, ships(), false);
        }
        if warships.iter().any(|(_, fleet)| fleet.is_some()) {
            ui.separator();
            if ui.button("Leave Fleet").clicked() {
                for (ship, _) in warships.iter().filter(|(_, fleet)| fleet.is_some()) {
                    player_commands.send(PlayerCommand::ChangeRole {
                        ship: *ship,
                        role: ShipRole::HoldPosition,
                        cancel_tasks: true,
                    });
                }
            }
        }
    });
}

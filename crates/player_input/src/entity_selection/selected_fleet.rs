use bevy::ecs::query::QueryData;
use bevy::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, Resource, With};
use common::components::LocalPlayerFaction;
use common::components::Ship;
use common::components::ship_behavior::ShipBehavior;
use common::session_data::{FleetId, Fleets};
use common::types::ship_behaviors::FleetBehavior;

/// The fleet that receives the orders of the player. Nothing else is selected at the same time.
/// Use [Selection](crate::Selection) to change it.
#[derive(Resource, Default)]
pub struct SelectedFleet(pub(crate) Option<FleetId>);

impl SelectedFleet {
    pub fn get(&self) -> Option<FleetId> {
        self.0
    }

    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }
}

/// Marks all ships of the [SelectedFleet]. They aren't selected themselves, because their orders come from the fleet.
#[derive(Component)]
pub struct InSelectedFleet;

#[derive(QueryData)]
pub(crate) struct FleetMember {
    entity: Entity,
    behavior: Option<&'static ShipBehavior<FleetBehavior>>,
    is_marked: Has<InSelectedFleet>,
}

/// Ships might join or leave at any time, and fleets might be gone all of a sudden.
pub(crate) fn update_selected_fleet(
    mut commands: Commands,
    faction: Res<LocalPlayerFaction>,
    fleets: Res<Fleets>,
    mut selected: ResMut<SelectedFleet>,
    ships: Query<FleetMember, With<Ship>>,
    marked: Query<(), With<InSelectedFleet>>,
) {
    if let Some(id) = selected.0
        && fleets.get(id).is_none_or(|x| x.owner != faction.faction_id)
    {
        selected.0 = None;
    }
    if selected.is_none() && marked.is_empty() {
        return;
    }
    for ship in &ships {
        let is_member = ship.behavior.is_some_and(|x| Some(x.fleet) == selected.0);
        if is_member && !ship.is_marked {
            commands.entity(ship.entity).insert(InSelectedFleet);
        } else if !is_member && ship.is_marked {
            commands.entity(ship.entity).remove::<InSelectedFleet>();
        }
    }
}

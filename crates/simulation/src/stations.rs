//! Everything players decide about their stations, apart from what they consist of.

use bevy::log::error;
use bevy::prelude::{Commands, MessageReader, Name, Or, Query, ResMut, With, Without};
use common::commands::{ChangeStationIconCommand, RemoveEmptyStationCommand, RenameStationCommand};
use common::components::celestials::Celestial;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{ConstructionSite, OnPlanet, Station, StationExtensions, StationIcon};
use common::types::entity_id_map::StationIdMap;
use common::types::module_counts::ModuleCounts;
use entity_spawners::spawn_station::construction_site_name;

pub(crate) fn change_station_icons(
    mut messages: MessageReader<ChangeStationIconCommand>,
    mut stations: Query<&mut StationIcon>,
) {
    for message in messages.read() {
        match stations.get_mut(message.station.into()) {
            Ok(mut icon) => *icon = message.icon.clone(),
            Err(_) => error!("{:?} doesn't have any icon!", message.station),
        }
    }
}

/// Planets always have the same name as their colony.
#[allow(clippy::type_complexity)]
pub(crate) fn rename_stations(
    mut messages: MessageReader<RenameStationCommand>,
    mut stations: Query<(&Station, &mut Name, Option<&OnPlanet>)>,
    mut others: Query<
        &mut Name,
        (
            Or<(With<ConstructionSite>, With<Celestial>)>,
            Without<Station>,
        ),
    >,
) {
    for message in messages.read() {
        let Ok((station, mut name, on_planet)) = stations.get_mut(message.station.into()) else {
            error!("{:?} doesn't have any name!", message.station);
            continue;
        };
        name.set(message.name.clone());
        if let Some(site) = station.construction_site
            && let Ok(mut name) = others.get_mut(site.into())
        {
            name.set(construction_site_name(&message.name));
        }
        if let Some(on_planet) = on_planet
            && let Ok(mut name) = others.get_mut(on_planet.planet().into())
        {
            name.set(message.name.clone());
        }
    }
}

/// Stations which have just received their first modules within the very same tick have to stay, so those have to come first.
#[allow(clippy::type_complexity)]
pub(crate) fn remove_empty_stations(
    mut commands: Commands,
    mut messages: MessageReader<RemoveEmptyStationCommand>,
    stations: Query<(
        &Station,
        &StationExtensions,
        Option<&ProductionFacility>,
        Option<&Shipyard>,
    )>,
    mut station_ids: ResMut<StationIdMap>,
) {
    for message in messages.read() {
        let Ok((station, extensions, production, shipyard)) = stations.get(message.station.into())
        else {
            continue;
        };
        let modules = ModuleCounts::new(extensions, production, shipyard);
        let is_empty = station.construction_site.is_none() && modules.is_empty();
        // It's still there if somebody else has asked for the same thing within this tick
        if is_empty && station_ids.get_id(&message.station).is_some() {
            station_ids.remove_by_entity(&message.station);
            commands.entity(message.station.into()).despawn();
        }
    }
}

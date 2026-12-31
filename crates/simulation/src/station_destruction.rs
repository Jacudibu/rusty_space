//! What happens to a station once it has no hull points left, and to everyone who's still inside.
//!
//! Ships which are on their way to it notice on their own that there's nothing left.

use crate::production::state::GlobalProductionState;
use bevy::app::{App, Plugin};
use bevy::ecs::query::QueryData;
use bevy::prelude::{
    Changed, Commands, Entity, FixedUpdate, Has, IntoScheduleConfigs, MessageReader, MessageWriter,
    Query, Res, ResMut, With, info, on_message,
};
use common::commands::{DestroyStationCommand, TearDownModuleCommand};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    Guns, Health, IsDocked, OnPlanet, SimulationScale, Station, StationExtensions,
};
use common::events::{CargoWasDroppedEvent, StationModulesChangedEvent};
use common::system_sets::SimulationSystems;
use common::types::entity_id_map::{ConstructionSiteIdMap, StationIdMap};
use common::types::module_counts::ModuleCounts;
use common::types::sector_position::SectorPosition;
use common::types::universe_seed::{RandomNumbersFor, UniverseSeed};
use economy::{Inventory, choose_remains};
use game_data::{ConstructableModules, ShipModuleManifest};

pub struct StationDestructionPlugin;
impl Plugin for StationDestructionPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<DestroyStationCommand>();
        app.add_message::<CargoWasDroppedEvent>();
        app.add_systems(
            FixedUpdate,
            destroy_stations
                .run_if(on_message::<DestroyStationCommand>)
                .in_set(SimulationSystems::StationDestruction),
        );
    }
}

#[derive(QueryData)]
struct DestroyedStation {
    station: &'static Station,
    position: &'static SectorPosition,
    inventory: &'static Inventory,
    extensions: &'static StationExtensions,
    production: Option<&'static ProductionFacility>,
    shipyard: Option<&'static Shipyard>,
    is_colony: Has<OnPlanet>,
}

/// Everyone inside gets out in time. A random part of the goods and materials is left behind, just like with ships.
#[allow(clippy::too_many_arguments)]
fn destroy_stations(
    mut commands: Commands,
    mut messages: MessageReader<DestroyStationCommand>,
    stations: Query<DestroyedStation>,
    mut docked_ships: Query<(Entity, &IsDocked, &mut SimulationScale)>,
    modules: ConstructableModules,
    seed: Res<UniverseSeed>,
    mut production_state: ResMut<GlobalProductionState>,
    mut station_ids: ResMut<StationIdMap>,
    mut construction_site_ids: ResMut<ConstructionSiteIdMap>,
    mut drop_writer: MessageWriter<CargoWasDroppedEvent>,
) {
    for message in messages.read() {
        let entity = Entity::from(message.station);
        let Ok(destroyed) = stations.get(entity) else {
            continue;
        };
        if station_ids.get_id(&message.station).is_none() {
            // Somebody else has already asked for the same thing within this tick
            continue;
        }

        for (ship, docked, mut scale) in &mut docked_ships {
            if Entity::from(docked.at) == entity {
                scale.scale = 1.0;
                commands
                    .entity(ship)
                    .insert(*destroyed.position)
                    .remove::<IsDocked>();
            }
        }

        let (production, shipyard) = (destroyed.production, destroyed.shipyard);
        let materials = ModuleCounts::new(destroyed.extensions, production, shipyard);
        let materials = materials.materials(&modules);
        let rng = seed.for_station(destroyed.station.id, RandomNumbersFor::Wrecks);
        let items = choose_remains(destroyed.inventory, &materials, rng);
        // There's no space for a crate on a planet
        if !items.is_empty() && !destroyed.is_colony {
            drop_writer.write(CargoWasDroppedEvent {
                position: *destroyed.position,
                items,
            });
        }

        if let Some(site) = destroyed.station.construction_site {
            construction_site_ids.remove_by_entity(&site);
            commands.entity(site.into()).despawn();
        }
        production_state.remove_all_of(entity);
        station_ids.remove_by_entity(&message.station);
        commands.entity(entity).despawn();
        info!("Station {entity} has been destroyed.");
    }
}

/// Buildings on planets are destroyed one after another. The hull points of a colony are those of all its buildings together, so
/// whatever is missing has been done to the one that's next.
///
/// This happens at the start of the next tick, together with everything else that changes the modules of a station.
#[allow(clippy::type_complexity)]
pub(crate) fn destroy_buildings(
    mut colonies: Query<
        (
            Entity,
            &Station,
            &mut Health,
            &StationExtensions,
            Option<&ProductionFacility>,
        ),
        (With<OnPlanet>, Changed<Health>),
    >,
    modules: ConstructableModules,
    seed: Res<UniverseSeed>,
    mut tear_down_writer: MessageWriter<TearDownModuleCommand>,
) {
    for (entity, station, mut health, extensions, production) in &mut colonies {
        let mut buildings = ModuleCounts::new(extensions, production, None);
        while health.missing_hull() > 0 {
            let purpose = RandomNumbersFor::Bombardments;
            let rng = seed.for_colony(station.id, buildings.buildings(), purpose);
            let Some((module, hull_points)) = buildings.next_target(&modules, rng) else {
                break;
            };
            if health.missing_hull() < hull_points || buildings.tear_down(&module).is_err() {
                break;
            }
            // Its hull points disappear together with the building, so the damage does as well
            health.repair(hull_points);
            tear_down_writer.write(TearDownModuleCommand {
                station: entity.into(),
                module,
            });
        }
    }
}

/// Turrets are built and torn down together with the modules they belong to.
pub(crate) fn update_guns(
    mut commands: Commands,
    mut messages: MessageReader<StationModulesChangedEvent>,
    stations: Query<(&StationExtensions, Option<&Guns>)>,
    modules: ConstructableModules,
    weapons: Res<ShipModuleManifest>,
) {
    for message in messages.read() {
        let entity = Entity::from(message.station);
        let Ok((extensions, previous)) = stations.get(entity) else {
            continue;
        };
        match (extensions.guns(&modules, &weapons), previous) {
            (Some(guns), Some(previous)) => {
                let guns = guns.with_cooldowns_of(previous);
                commands.entity(entity).insert(guns);
            }
            (Some(guns), None) => {
                commands.entity(entity).insert(guns);
            }
            (None, Some(_)) => {
                commands.entity(entity).remove::<Guns>();
            }
            (None, None) => {}
        }
    }
}

/// Stations get larger or smaller together with their modules. That doesn't repair anything.
pub(crate) fn update_hull_points(
    mut messages: MessageReader<StationModulesChangedEvent>,
    mut stations: Query<(
        &mut Health,
        &StationExtensions,
        Option<&ProductionFacility>,
        Option<&Shipyard>,
    )>,
    modules: ConstructableModules,
) {
    for message in messages.read() {
        let station = stations.get_mut(message.station.into());
        if let Ok((mut health, extensions, production, shipyard)) = station {
            let counts = ModuleCounts::new(extensions, production, shipyard);
            health.change_max_hull(counts.hull_points(&modules));
        }
    }
}

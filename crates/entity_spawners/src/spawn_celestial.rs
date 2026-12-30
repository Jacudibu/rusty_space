use crate::orbit::create_orbit;
use bevy::prelude::{Commands, Name};
use common::components::celestials::{Celestial, GasGiant, Planet, Star};
use common::components::interaction_queue::InteractionQueue;
use common::components::{
    InSector, NearbyStar, PlanetSurface, SelectableEntity, SimulationScale, Sunlight,
};
use common::constants;
use common::simulation_time::SimulationTime;
use common::types::celestial_mass::CelestialMass;
use common::types::entity_id_map::CelestialIdMap;
use common::types::entity_wrappers::{CelestialEntity, SectorEntity};
use common::types::sector_position::SectorPosition;
use persistence::data::{CelestialKindSaveData, IndividualSectorCelestialSaveData};

#[allow(clippy::too_many_arguments)]
pub fn spawn_celestial(
    commands: &mut Commands,
    celestial_id_map: &mut CelestialIdMap,
    celestial_data: &IndividualSectorCelestialSaveData,
    sector: SectorEntity,
    orbit_mass: Option<CelestialMass>,
    simulation_time: &SimulationTime,
) {
    let entity = commands
        .spawn((
            Name::new(celestial_data.name.clone()),
            SectorPosition::new(sector, celestial_data.local_position),
            SimulationScale::default(),
            Celestial {
                mass: celestial_data.mass,
                id: celestial_data.id,
            },
            InSector::<Celestial>::new(sector),
        ))
        .id();

    if let Some(orbit_mass) = orbit_mass {
        // Prevent the center object from receiving unnecessary orbit logic
        if celestial_data.local_position.length_squared() > 5.0 {
            commands.entity(entity).insert(create_orbit(
                celestial_data.orbit,
                celestial_data.local_position,
                &orbit_mass,
                simulation_time,
            ));
        }
    }

    let star = orbit_mass.map(|mass| NearbyStar {
        mass,
        distance: celestial_data.local_position.length(),
    });
    match &celestial_data.kind {
        CelestialKindSaveData::Star => {
            commands
                .entity(entity)
                .insert((Star {}, SelectableEntity::Star));
        }
        CelestialKindSaveData::Terrestrial { ores } => {
            commands.entity(entity).insert((
                Planet { ores: ores.clone() },
                PlanetSurface::of_planet(celestial_data.mass, star),
                SelectableEntity::Celestial,
            ));
            if let Some(star) = star {
                commands.entity(entity).insert(Sunlight::new(star));
            }
        }
        CelestialKindSaveData::GasGiant { resources } => {
            commands.entity(entity).insert((
                GasGiant {
                    resources: resources.clone(),
                },
                PlanetSurface::of_gas_giant(star),
                SelectableEntity::Celestial,
                InteractionQueue::new(constants::SIMULTANEOUS_PLANET_INTERACTIONS),
            ));
        }
    };

    let celestial_entity = CelestialEntity::from(entity);
    celestial_id_map.insert(celestial_data.id, celestial_entity);
}

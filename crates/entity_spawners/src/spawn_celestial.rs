use bevy::math::Vec2;
use bevy::prelude::{Commands, Name};
use common::components::celestials::{Celestial, GasGiant, Planet, Star};
use common::components::interaction_queue::InteractionQueue;
use common::components::{ConstantOrbit, SectorWithCelestials, SelectableEntity};
use common::constants;
use common::simulation_transform::SimulationScale;
use common::simulation_transform::SimulationTransform;
use common::types::celestial_mass::CelestialMass;
use common::types::entity_id_map::CelestialIdMap;
use common::types::entity_wrappers::{CelestialEntity, SectorEntity};
use common::types::polar_coordinates::PolarCoordinates;
use persistence::data::{CelestialKindSaveData, IndividualSectorCelestialSaveData};

#[allow(clippy::too_many_arguments)]
pub fn spawn_celestial(
    commands: &mut Commands,
    sector_with_celestials: &mut SectorWithCelestials,
    celestial_id_map: &mut CelestialIdMap,
    celestial_data: &IndividualSectorCelestialSaveData,
    sector_pos: Vec2,
    sector_entity: SectorEntity,
    orbit_mass: Option<CelestialMass>,
) {
    let entity = commands
        .spawn((
            Name::new(celestial_data.name.clone()),
            SimulationTransform::from_translation(sector_pos + celestial_data.local_position),
            SimulationScale::default(),
            Celestial {
                mass: celestial_data.mass,
                id: celestial_data.id,
            },
        ))
        .id();

    if let Some(orbit_mass) = orbit_mass {
        // Prevent the center object from receiving unnecessary orbit logic
        if celestial_data.local_position.length_squared() > 5.0 {
            let polar_coordinates =
                PolarCoordinates::from_cartesian(&celestial_data.local_position);
            commands
                .entity(entity)
                .insert(ConstantOrbit::new(polar_coordinates, &orbit_mass));
        }
    }

    match &celestial_data.kind {
        CelestialKindSaveData::Star => {
            commands
                .entity(entity)
                .insert((Star {}, SelectableEntity::Star));
            sector_with_celestials.add_star(commands, sector_entity, entity.into());
        }
        CelestialKindSaveData::Terrestrial => {
            commands
                .entity(entity)
                .insert((Planet {}, SelectableEntity::Celestial));
            sector_with_celestials.add_planet(commands, sector_entity, entity.into());
        }
        CelestialKindSaveData::GasGiant { resources } => {
            commands.entity(entity).insert((
                GasGiant {
                    resources: resources.clone(),
                },
                SelectableEntity::Celestial,
                InteractionQueue::new(constants::SIMULTANEOUS_PLANET_INTERACTIONS),
            ));
            sector_with_celestials.add_gas_giant(commands, sector_entity, entity.into());
        }
    };

    let celestial_entity = CelestialEntity::from(entity);
    celestial_id_map.insert(celestial_data.id, celestial_entity);
}

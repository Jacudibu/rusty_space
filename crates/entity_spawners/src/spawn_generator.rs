use crate::orbit::create_orbit;
use bevy::prelude::{Commands, Name};
use common::components::{Generator, InSector, SelectableEntity, SimulationScale};
use common::simulation_time::SimulationTime;
use common::types::celestial_mass::CelestialMass;
use common::types::entity_wrappers::{GeneratorEntity, SectorEntity};
use common::types::sector_position::SectorPosition;
use economy::{BuyOrders, Inventory};
use persistence::data::GeneratorSaveData;

/// How much it stores depends on all the stations inside the sector, so that needs to be
/// [updated](common::energy_demand::EnergyDemand::update_storage) afterwards.
pub(crate) fn spawn_generator(
    commands: &mut Commands,
    data: &GeneratorSaveData,
    sector: SectorEntity,
    center_mass: Option<&CelestialMass>,
    simulation_time: &SimulationTime,
) -> GeneratorEntity {
    let mut entity_commands = commands.spawn((
        Name::new("Ancient Generator"),
        Generator {
            cell_lasts_until: data.cell_lasts_until,
            suppliers: data.suppliers.iter().copied().collect(),
            upgrades: data.upgrades.clone(),
        },
        SelectableEntity::Generator,
        InSector::<Generator>::new(sector),
        SectorPosition::new(sector, data.local_position),
        SimulationScale::default(),
        // Its orders decide how much of everything it takes
        Inventory::new(u32::MAX),
        BuyOrders::default(),
    ));

    if let Some(center_mass) = center_mass {
        entity_commands.insert(create_orbit(
            data.orbit,
            data.local_position,
            center_mass,
            simulation_time,
        ));
    }

    entity_commands.id().into()
}

use crate::MapGenerator;
use crate::star_systems::StarSystem;
use common::simulation_time::SimulationTimestamp;
use common::types::local_hex_position::LocalHexPosition;
use common::types::persistent_entity_id::{
    NextPersistentIds, PersistentCelestialId, PersistentFactionId,
};
use common::types::universe_seed::RandomNumbersFor;
use game_data::{
    AsteroidDataId, COPPER_ASTEROID_ID, COPPER_ORE_ITEM_ID, CRYSTAL_ASTEROID_ID, HYDROGEN_ITEM_ID,
    IRON_ASTEROID_ID, IRON_ORE_ITEM_ID, ItemId, METHANE_ITEM_ID,
};
use hexx::Hex;
use persistence::data::{CelestialKindSaveData, SectorSaveData, UnexploredGateSaveData};
use rand::rngs::ChaCha8Rng;

/// Everything the first stations need to keep on running, and to build all [T1](game_data::Tier) modules.
const STARTING_ASTEROIDS: [AsteroidDataId; 3] =
    [IRON_ASTEROID_ID, CRYSTAL_ASTEROID_ID, COPPER_ASTEROID_ID];
/// All of them are part of the same gas giant.
const STARTING_GASES: [ItemId; 2] = [HYDROGEN_ITEM_ID, METHANE_ITEM_ID];
/// On the planet players start on.
const STARTING_ORES: [ItemId; 2] = [IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID];

/// Everything that's required to start a new universe, except for whatever has been built by somebody.
pub struct StartingMap {
    /// All the others get created as soon as somebody opens a gate that leads there.
    pub sector: SectorSaveData,
    pub home_planet: HomePlanet,
    pub unexplored_gates: Vec<UnexploredGateSaveData>,
}

/// The only solid planet in the first sector. It has oceans, and nobody lives there yet.
#[derive(Clone, Debug, PartialEq)]
pub struct HomePlanet {
    pub id: PersistentCelestialId,
    pub name: String,
    pub position: LocalHexPosition,
}

impl HomePlanet {
    fn in_sector(sector: &SectorSaveData) -> Option<Self> {
        let celestials = sector.features.celestials.as_ref()?;
        let mut celestials = celestials.celestials.iter();
        let planet =
            celestials.find(|x| matches!(x.kind, CelestialKindSaveData::Terrestrial { .. }))?;
        Some(Self {
            id: planet.id,
            name: planet.name.clone(),
            position: LocalHexPosition::new(sector.coordinate, planet.local_position),
        })
    }
}

impl MapGenerator<'_> {
    /// The sector players start in. Everything they need is in here: a star, a planet with oceans, a gas giant and an asteroid
    /// belt. As usual, that's the largest sector of its cluster.
    pub fn home(&self) -> Hex {
        Hex::ZERO
    }

    /// Contains all [STARTING_ASTEROIDS], [STARTING_GASES] and [STARTING_ORES].
    pub(crate) fn plan_home(&self, rng: &mut ChaCha8Rng) -> StarSystem {
        let home = self.home();
        let mut belt_rng = (self.seed).for_sector(home, RandomNumbersFor::AsteroidBelts);
        let belt = self.create_asteroid_belt(home, STARTING_ASTEROIDS.to_vec(), &mut belt_rng);
        StarSystem::for_start(
            rng,
            &STARTING_GASES,
            &STARTING_ORES,
            self.size_of(home),
            belt,
        )
    }

    /// Creates the map of a new universe, which is just a single sector. If there's an owner, the first sector already belongs to them, and its generator is
    /// full of energy cells. Otherwise, it's as dormant as all the others.
    pub fn create_start(
        &self,
        owner: Option<PersistentFactionId>,
        ids: &mut NextPersistentIds,
    ) -> StartingMap {
        let home = self.home();
        let mut builder = self.create_builder(home, SimulationTimestamp::MIN, ids);
        if let Some(owner) = owner {
            builder.with_owner(owner);
        }
        let sector = builder.build();
        let home_planet = HomePlanet::in_sector(&sector);

        let gates = self.gates_of(home).into_iter();
        let unexplored_gates = gates.map(|gate| {
            let neighbor = gate.leads_to;
            UnexploredGateSaveData {
                gate: gate.build(ids, self.goods_to_open(home, neighbor)),
                leads_to: neighbor,
                leads_to_name: self.name_of(neighbor),
                leads_to_position: self.position_of(neighbor),
            }
        });
        StartingMap {
            unexplored_gates: unexplored_gates.collect(),
            home_planet: home_planet.expect("There's always a planet in the first sector"),
            sector,
        }
    }
}

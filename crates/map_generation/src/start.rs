use crate::MapGenerator;
use crate::clusters::Clusters;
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
use persistence::data::{
    CelestialKindSaveData, GatePairSaveData, SectorSaveData, UnexploredGateSaveData,
};
use rand::rngs::ChaCha8Rng;

/// Everything the first stations need to keep on running, and to build all [T1](game_data::Tier) modules.
const STARTING_ASTEROIDS: [AsteroidDataId; 3] =
    [IRON_ASTEROID_ID, CRYSTAL_ASTEROID_ID, COPPER_ASTEROID_ID];
/// All of them are part of the same gas giant.
const STARTING_GASES: [ItemId; 2] = [HYDROGEN_ITEM_ID, METHANE_ITEM_ID];
/// On the planet players start on.
const STARTING_ORES: [ItemId; 2] = [IRON_ORE_ITEM_ID, COPPER_ORE_ITEM_ID];

/// The sectors that already exist in a new universe, together with all gates in between. That's the entire first cluster.
///
/// They follow the same rules as the rest of the map, except for the one players start in.
#[derive(Clone, Debug, PartialEq)]
pub struct StartingArea {
    /// Everything players need is in here: a star, a planet with oceans, a gas giant and an asteroid belt. As usual, that's the
    /// largest sector of its cluster.
    pub home: Hex,
    /// All of them, including those without anything special.
    sectors: Vec<Hex>,
}

/// Everything that's required to start a new universe, except for whatever has been built by somebody.
pub struct StartingMap {
    pub sectors: Vec<SectorSaveData>,
    pub home_planet: HomePlanet,
    pub gate_pairs: Vec<GatePairSaveData>,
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

impl StartingArea {
    pub(crate) fn new(clusters: &Clusters) -> Self {
        Self {
            home: Hex::ZERO,
            sectors: clusters.sectors_around(Hex::ZERO),
        }
    }

    pub fn sectors(&self) -> &[Hex] {
        &self.sectors
    }
}

impl MapGenerator<'_> {
    pub fn starting_area(&self) -> &StartingArea {
        &self.starting_area
    }

    /// Contains all [STARTING_ASTEROIDS], [STARTING_GASES] and [STARTING_ORES].
    pub(crate) fn plan_home(&self, rng: &mut ChaCha8Rng) -> StarSystem {
        let home = self.starting_area().home;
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

    /// Creates the map of a new universe. If there's an owner, the first sector already belongs to them, and its generator is
    /// full of energy cells. Otherwise, it's as dormant as all the others.
    pub fn create_start(
        &self,
        owner: Option<PersistentFactionId>,
        ids: &mut NextPersistentIds,
    ) -> StartingMap {
        let area = self.starting_area();
        let sectors = &area.sectors;
        let mut new_sectors = Vec::new();
        let mut gate_pairs = Vec::new();
        let mut unexplored_gates = Vec::new();

        for (i, sector) in sectors.iter().enumerate() {
            let mut builder = self.create_builder(*sector, SimulationTimestamp::MIN, ids);
            if area.home == *sector
                && let Some(owner) = owner
            {
                builder.with_owner(owner);
            }
            new_sectors.push(builder.build());

            for gate in self.gates_of(*sector) {
                let neighbor = gate.leads_to;
                let goods = self.goods_to_open(*sector, neighbor);
                if !sectors.contains(&neighbor) {
                    unexplored_gates.push(UnexploredGateSaveData {
                        gate: gate.build(ids, goods),
                        leads_to: neighbor,
                        leads_to_name: self.name_of(neighbor),
                        leads_to_position: self.position_of(neighbor),
                    });
                } else if !sectors[..i].contains(&neighbor) {
                    gate_pairs.push(GatePairSaveData {
                        from: gate.build(ids, goods.clone()),
                        to: self.gate(neighbor, *sector).build(ids, goods),
                    });
                }
            }
        }
        let home = new_sectors.iter().find(|x| x.coordinate == area.home);
        let home_planet = home.and_then(HomePlanet::in_sector);
        StartingMap {
            sectors: new_sectors,
            home_planet: home_planet.expect("There's always a planet in the first sector"),
            gate_pairs,
            unexplored_gates,
        }
    }
}

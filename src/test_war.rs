//! Two factions at war, whose fleets meet in one large sector. That's a good place to try out combat, and to find out how many
//! ships the simulation can handle. It's always the same one.
//!
//! Behind the battlefield, both of them have a sector with shipyards that are full of materials and ammunition. Damaged ships
//! retreat to these, and return to their fleet after that. There's also a colony on a planet, which can be bombarded. All of them have some turrets, so that takes a
//! while. Nobody builds any new ships, so whoever is
//! destroyed won't be replaced. As soon as the battlefield is safe, both sides haul the wrecks to one of their shipyards.

use crate::settings::Settings;
use bevy::color::{ColorToComponents, Srgba};
use bevy::prelude::{Vec2, World};
use common::commands::TaskInsertionMode;
use common::components::ShipIcon;
use common::session_data::ship_configs::ShipDesign;
use common::session_data::{
    FleetOrder, ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplate,
};
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::{
    PersistentCelestialId, PersistentFactionId, PersistentWreckId,
};
use common::types::sector_size::SectorSize;
use common::types::ship_role::ShipRole;
use common::types::universe_seed::UniverseSeed;
use game_data::{
    AMMUNITION_ITEM_ID, DefenseModuleId, DockingModuleId, ENERGY_CELL_ITEM_ID, IRON_ORE_ITEM_ID,
    ItemManifest, PlanetBuildingId, PlanetBuildingManifest, RecyclingModuleId,
    SHIPYARD_MODULE_T0_ID, ShipHullId, ShipModuleId, StorageModuleId, StorageModuleManifest,
};
use hexx::Hex;
use new_game::create_session;
use persistence::data::{
    CelestialKindSaveData, FactionSaveData, InventorySaveData, SessionSaveData,
    ShipBehaviorSaveData, ShipSaveData, ShipTemplateSaveData, UniverseSaveData, WreckSaveData,
};
use std::collections::BTreeMap;
use std::f32::consts::PI;
use universe_builder::celestial_builder::SectorCelestialBuilder;
use universe_builder::gate_builder::GatePairBuilder;
use universe_builder::sector_builder::SectorBuilder;
use universe_builder::ship_builder::ShipBuilder;
use universe_builder::station_builder::{IndividualStationBuilder, StationBuilder};

const SECTOR: Hex = Hex::ZERO;
const HOMES: [Hex; 2] = [Hex::new(-3, 0), Hex::new(3, 0)];
/// Everything else is far enough away.
const SIZE: SectorSize = SectorSize::LARGEST;
const ENEMY_COLOR: Srgba = bevy::color::palettes::css::ORANGE_RED;

/// How far the first row of both fleets is away from the center.
const DISTANCE_TO_CENTER: f32 = 600.0;
const FLEET_WIDTH: f32 = 800.0;
/// Everyone has to move closer together if there are more of them, because the sector doesn't get any larger.
const SHIPS_WITH_NORMAL_SPACING: u32 = 200;

/// Where the gates are, seen from the center of their sectors.
const DISTANCE_TO_GATE: f32 = 900.0;
const DISTANCE_TO_GATE_AT_HOME: f32 = 400.0;
/// Close enough to the gate, but not in the way of everyone who returns.
const SHIPYARDS: [Vec2; 3] = [
    Vec2::new(0.0, -250.0),
    Vec2::new(150.0, 0.0),
    Vec2::new(0.0, 250.0),
];
/// One of every kind. The battle might take a while, and the salvagers don't have anything else to do until then.
const WRECKS: [Vec2; 3] = [
    Vec2::new(-100.0, -150.0),
    Vec2::new(-100.0, -200.0),
    Vec2::new(-150.0, -250.0),
];
/// Behind the shipyards.
const PLANET: Vec2 = Vec2::new(450.0, 0.0);
const BUILDINGS: [&str; 3] = ["solar_power_plant", "farm", "meal_factory"];
/// Every shipyard has enough space for that share of the fleet.
const SHIPS_PER_DOCKING_MODULE: u32 = 50;
/// How often every shipyard would be able to rebuild and to supply the entire fleet.
const STOCK: u32 = 2;
const STORAGE: StorageModuleId = StorageModuleId::from_name("storage_module_t2");
const DOCKING_BAY: DockingModuleId = DockingModuleId::from_name("docking_module_t2");

/// One of these for every shipyard.
const DEFENSES: [&str; 3] = [
    "missile_defense_module_t2",
    "beam_defense_module_t2",
    "kinetic_defense_module_t2",
];
const DEFENSES_PER_SHIPYARD: u32 = 2;
const DEFENSE_BUILDING: PlanetBuildingId = PlanetBuildingId::from_name("beam_defense");

/// Hauls wrecks to the first shipyard, because that's the only one which is able to take them apart.
const SALVAGER: &str = "Salvager";
const SALVAGER_HULL: &str = "ship_hull_fighter";
const SALVAGER_MODULES: [Option<&str>; 3] = [Some("tractor_beam"), None, Some("thrusters")];
/// There are at least two of them on every side.
const SHIPS_PER_SALVAGER: u32 = 50;
const RECYCLING: RecyclingModuleId = RecyclingModuleId::from_name("recycling_module_t2");
const RECYCLING_MODULES: u32 = 4;
/// Enough for all the wrecks of a normal fleet.
const ENERGY_FOR_RECYCLING: u32 = 10_000;

struct Warship {
    name: &'static str,
    hull: &'static str,
    /// One for every slot.
    modules: &'static [&'static str],
    ammunition: u32,
    /// Percentage of all ships.
    share: u32,
    /// The distance to other ships.
    spacing: f32,
    fleet: &'static str,
}

/// Those in front come first.
const WARSHIPS: [Warship; 3] = [
    Warship {
        name: "Swarm Fighter",
        hull: "ship_hull_fighter",
        modules: &["kinetic_gun", "kinetic_gun", "shield_generator"],
        ammunition: 100,
        share: 75,
        spacing: 30.0,
        fleet: "Vanguard",
    },
    Warship {
        name: "Patrol Frigate",
        hull: "ship_hull_frigate",
        modules: &[
            "beam",
            "kinetic_gun",
            "kinetic_gun",
            "shield_generator",
            "armor_plating",
        ],
        ammunition: 300,
        share: 20,
        spacing: 50.0,
        fleet: "Hammer",
    },
    Warship {
        name: "Siege Destroyer",
        hull: "ship_hull_destroyer",
        modules: &[
            "missile_launcher",
            "missile_launcher",
            "beam",
            "beam",
            "kinetic_gun",
            "kinetic_gun",
            "shield_generator",
            "shield_generator",
            "armor_plating",
            "armor_plating",
        ],
        ammunition: 2_400,
        share: 5,
        spacing: 80.0,
        fleet: "Hammer",
    },
];

impl Warship {
    fn template(&self, faction: PersistentFactionId) -> ShipConfigId {
        ShipConfigId::from_name(&format!("{}_of_faction_{faction}", self.name))
    }

    /// How many of them are part of a fleet with this many ships.
    fn amount(&self, fleet: u32) -> u32 {
        (fleet * self.share).div_ceil(100)
    }

    fn design(&self) -> ShipDesign {
        let modules = self.modules.iter();
        ShipDesign {
            name: self.name.into(),
            hull: ShipHullId::from_name(self.hull),
            modules: modules.map(|x| Some(ShipModuleId::from_name(x))).collect(),
            ammunition: self.ammunition,
            role: ShipRole::Guard.into(),
            icon: ShipIcon::default(),
        }
    }
}

fn salvager_template(faction: PersistentFactionId) -> ShipConfigId {
    ShipConfigId::from_name(&format!("{SALVAGER}_of_faction_{faction}"))
}

pub fn create(world: &World, settings: &Settings) -> UniverseSaveData {
    let [us, them] = [(); 2].map(|_| PersistentFactionId::next());
    let mut sectors = SectorBuilder::default();
    sectors.add(SECTOR).with_size(SIZE);

    let mut ships = ShipBuilder::default();
    add_fleet(&mut ships, us, -1.0, settings.warships);
    add_fleet(&mut ships, them, 1.0, settings.warships);

    let seed = UniverseSeed::from_seed(42);
    let templates = create_templates(world, [us, them]);
    let mut stations = StationBuilder::default();
    let mut gate_pairs = GatePairBuilder::default();
    let mut wrecks = Vec::new();
    for (faction, side, coordinate) in [(us, -1.0, HOMES[0]), (them, 1.0, HOMES[1])] {
        let planet = PersistentCelestialId::next();
        let planet_position = PLANET * Vec2::new(side, 1.0);
        let kind = CelestialKindSaveData::Terrestrial {
            ores: vec![IRON_ORE_ITEM_ID],
        };
        sectors.add(coordinate).with_owner(faction).with_celestial(
            SectorCelestialBuilder::with_id(planet, kind, planet_position),
        );
        gate_pairs.add(
            LocalHexPosition::new(SECTOR, Vec2::new(side * DISTANCE_TO_GATE, 0.0)),
            LocalHexPosition::new(coordinate, Vec2::new(-side * DISTANCE_TO_GATE_AT_HOME, 0.0)),
        );
        for (i, position) in SHIPYARDS.into_iter().enumerate() {
            let position = LocalHexPosition::new(coordinate, position * Vec2::new(side, 1.0));
            let name = format!("Shipyard {}", i + 1);
            let shipyard = stations.add(position, name, faction);
            add_supplies(shipyard, world, &templates, faction, settings.warships);
            let defense = DefenseModuleId::from_name(DEFENSES[i]);
            shipyard.with_defense(DEFENSES_PER_SHIPYARD, defense);
            if i == 0 {
                shipyard.with_recycling(RECYCLING_MODULES, RECYCLING);
                let energy = (ENERGY_CELL_ITEM_ID, ENERGY_FOR_RECYCLING);
                let inventory = shipyard.inventory.as_mut();
                inventory.expect("It has supplies").items.push(energy);
            }
        }
        for i in 0..2 + settings.warships / SHIPS_PER_SALVAGER {
            let (row, column) = (i / 10, i % 10);
            let offset = Vec2::new(
                side * (50.0 + 20.0 * row as f32),
                20.0 * column as f32 - 90.0,
            );
            ships.add(
                salvager_template(faction),
                LocalHexPosition::new(coordinate, offset),
                side * PI / 2.0,
                SALVAGER,
                ShipBehaviorSaveData::AutoRecycle { station: None },
                faction,
            );
        }
        for (i, position) in WRECKS.into_iter().enumerate() {
            let config_id = WARSHIPS[i].template(faction);
            let stats = &templates.get_by_id(&config_id).unwrap().computed_stats;
            let materials = stats.building_materials.iter();
            wrecks.push(WreckSaveData {
                id: PersistentWreckId::next(),
                config_id,
                // That's the average
                parts: materials.map(|x| (x.item_id, x.amount / 5)).collect(),
                position: LocalHexPosition::new(coordinate, position * Vec2::new(side, 1.0)),
                rotation: i as f32,
                tugged_by: None,
                pulled_by: None,
                inventory: InventorySaveData::default(),
            });
        }
        let position = LocalHexPosition::new(coordinate, planet_position);
        let colony = stations.add(position, "Colony", faction);
        colony
            .with_colony(planet)
            .with_buildings(1, DEFENSE_BUILDING);
        let buildings = world.resource::<PlanetBuildingManifest>();
        for name in BUILDINGS {
            let id = PlanetBuildingId::from_name(name);
            let recipe = buildings[id].kind.recipe();
            colony.with_production(1, id, *recipe.expect("All of these produce something"));
        }
    }

    let mut session = create_session(world, us, seed, MapSettings::default());
    session.factions.push(FactionSaveData {
        id: them,
        name: "Enemy Faction".into(),
        players: Vec::new(),
        color: ENEMY_COLOR.to_f32_array(),
    });
    session.ship_templates = ShipTemplateSaveData::from_manifest(&templates);
    session.wars.start(us, them);
    let mut ships = ships.build().data;
    create_fleets(&mut session, &mut ships, [us, them]);

    UniverseSaveData {
        session,
        sectors: sectors.build().data,
        gate_pairs: gate_pairs.build().data,
        // There's nowhere else to go
        unexplored_gates: Vec::new(),
        evil_gates: Vec::new(),
        stations: stations.build().data,
        ships,
        cargo_crates: Vec::new(),
        wrecks,
    }
}

/// Fast ships shouldn't have to wait for the slow ones, so every side has more than one fleet.
/// All of them fight for the sector in the center.
fn create_fleets(
    session: &mut SessionSaveData,
    ships: &mut [ShipSaveData],
    factions: [PersistentFactionId; 2],
) {
    let mut fleets = BTreeMap::new();
    for faction in factions {
        for warship in &WARSHIPS {
            let (all, next_ids) = (&mut session.fleets, &mut session.next_ids);
            let fleet = *fleets.entry((faction, warship.fleet)).or_insert_with(|| {
                let id = all.create(faction, warship.fleet.into(), next_ids);
                let center = LocalHexPosition::new(SECTOR, Vec2::ZERO);
                let order = FleetOrder::Clear(center);
                all.get_mut(id)
                    .unwrap()
                    .add_order(order, TaskInsertionMode::Append);
                id
            });
            let template = warship.template(faction);
            let mut amount = 0;
            for ship in ships.iter_mut().filter(|x| x.config_id == template) {
                amount += 1;
                ship.behavior = ShipBehaviorSaveData::Fleet {
                    fleet,
                    is_with_fleet: true,
                    is_replacement: false,
                };
            }
            // The shipyards replace everyone who's lost until they run out of materials
            let fleet = session.fleets.get_mut(fleet).unwrap();
            let mut wanted = fleet.wanted_ships().clone();
            wanted.insert(template.id, amount);
            fleet.set_wanted_ships(wanted);
        }
    }
}

fn create_templates(
    world: &World,
    factions: [PersistentFactionId; 2],
) -> ShipConfigurationManifest {
    let (hulls, modules) = (world.resource(), world.resource());
    let mut templates = ShipConfigurationManifest::default();
    for faction in factions {
        templates.add_starting_templates(faction, hulls, modules);
        let salvager = ShipDesign {
            name: SALVAGER.into(),
            hull: ShipHullId::from_name(SALVAGER_HULL),
            modules: (SALVAGER_MODULES.iter())
                .map(|x| x.map(ShipModuleId::from_name))
                .collect(),
            ammunition: 0,
            role: ShipRole::Recycle { station: None }.into(),
            icon: ShipIcon::default(),
        };
        let id = salvager_template(faction);
        let configuration = ShipConfiguration::new(id, salvager, hulls, modules);
        let configuration = configuration.unwrap_or_else(|x| panic!("{SALVAGER}: {x}"));
        templates.insert(id.id, ShipTemplate::new(faction, configuration));
        for warship in &WARSHIPS {
            let id = warship.template(faction);
            let configuration = ShipConfiguration::new(id, warship.design(), hulls, modules);
            let configuration = configuration.unwrap_or_else(|x| panic!("{}: {x}", warship.name));
            templates.insert(id.id, ShipTemplate::new(faction, configuration));
        }
    }
    templates
}

fn add_supplies(
    shipyard: &mut IndividualStationBuilder,
    world: &World,
    templates: &ShipConfigurationManifest,
    faction: PersistentFactionId,
    fleet: u32,
) {
    let mut items = BTreeMap::<_, u32>::new();
    for warship in &WARSHIPS {
        let template = templates.get_by_id(&warship.template(faction)).unwrap();
        for material in &template.computed_stats.required_materials {
            let amount = material.amount * warship.amount(fleet) * STOCK;
            *items.entry(material.item_id).or_default() += amount;
        }
    }
    let manifest = world.resource::<ItemManifest>();
    let space: u32 = items
        .iter()
        .map(|(x, amount)| manifest[*x].size * amount)
        .sum();
    // The other half is for whatever the shipyard wants to have in stock on top of that
    let storage = 2 * space.div_ceil(world.resource::<StorageModuleManifest>()[STORAGE].capacity);
    shipyard
        .with_storage(storage, STORAGE)
        .with_docking(1 + fleet / SHIPS_PER_DOCKING_MODULE, DOCKING_BAY)
        .with_shipyard(1, SHIPYARD_MODULE_T0_ID)
        .inventory = Some(InventorySaveData {
        items: items.into_iter().collect(),
    });
}

/// Several rows of ships that face the center.
///
/// # Arguments
/// - `side`: -1.0 is on the left, 1.0 on the right.
fn add_fleet(ships: &mut ShipBuilder, faction: PersistentFactionId, side: f32, amount: u32) {
    let density = (amount as f32 / SHIPS_WITH_NORMAL_SPACING as f32).max(1.0);
    let mut distance = DISTANCE_TO_CENTER;
    for warship in &WARSHIPS {
        let amount = warship.amount(amount);
        let spacing = warship.spacing / density.sqrt();
        let per_row = (FLEET_WIDTH / spacing) as u32;
        for i in 0..amount {
            let (row, column) = (i / per_row, i % per_row);
            let ships_in_row = per_row.min(amount - row * per_row);
            let y = (column as f32 - (ships_in_row - 1) as f32 / 2.0) * spacing;
            let x = distance + row as f32 * spacing;
            // They join their fleet later
            let ship: &mut ShipSaveData = ships.add(
                warship.template(faction),
                LocalHexPosition::new(SECTOR, Vec2::new(x * side, y)),
                side * PI / 2.0,
                warship.name,
                ShipBehaviorSaveData::HoldPosition,
                faction,
            );
            ship.inventory.items = vec![(AMMUNITION_ITEM_ID, warship.ammunition)];
        }
        distance += amount.div_ceil(per_row) as f32 * spacing;
    }
}

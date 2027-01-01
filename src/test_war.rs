//! Two factions at war, whose fleets meet in one large sector. That's a good place to try out combat, and to find out how many
//! ships the simulation can handle. It's always the same one.
//!
//! There aren't any stations, so whoever is destroyed won't be replaced.

use crate::settings::Settings;
use bevy::color::{ColorToComponents, Srgba};
use bevy::prelude::{Vec2, World};
use common::components::ShipIcon;
use common::session_data::ship_configs::ShipDesign;
use common::session_data::{
    ShipConfigId, ShipConfiguration, ShipConfigurationManifest, ShipTemplate,
};
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_settings::MapSettings;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sector_size::SectorSize;
use common::types::ship_role::ShipRole;
use common::types::universe_seed::UniverseSeed;
use game_data::{AMMUNITION_ITEM_ID, ShipHullId, ShipModuleId};
use hexx::Hex;
use new_game::create_session;
use persistence::data::{
    FactionSaveData, ShipBehaviorSaveData, ShipSaveData, ShipTemplateSaveData, UniverseSaveData,
};
use std::f32::consts::PI;
use universe_builder::sector_builder::SectorBuilder;
use universe_builder::ship_builder::ShipBuilder;

const SECTOR: Hex = Hex::ZERO;
/// There's no other sector that could be in the way.
const SIZE: SectorSize = SectorSize::LARGEST;
const ENEMY_COLOR: Srgba = bevy::color::palettes::css::ORANGE_RED;

/// How far the first row of both fleets is away from the center.
const DISTANCE_TO_CENTER: f32 = 600.0;
const FLEET_WIDTH: f32 = 800.0;
/// Everyone has to move closer together if there are more of them, because the sector doesn't get any larger.
const SHIPS_WITH_NORMAL_SPACING: u32 = 200;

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
    },
];

impl Warship {
    fn template(&self, faction: PersistentFactionId) -> ShipConfigId {
        ShipConfigId::from_name(&format!("{}_of_faction_{faction}", self.name))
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

pub fn create(world: &World, settings: &Settings) -> UniverseSaveData {
    let [us, them] = [(); 2].map(|_| PersistentFactionId::next());
    let mut sectors = SectorBuilder::default();
    sectors.add(SECTOR).with_size(SIZE);

    let mut ships = ShipBuilder::default();
    add_fleet(&mut ships, us, -1.0, settings.warships);
    add_fleet(&mut ships, them, 1.0, settings.warships);

    let seed = UniverseSeed::from_seed(42);
    let mut session = create_session(world, us, seed, MapSettings::default());
    session.factions.push(FactionSaveData {
        id: them,
        name: "Enemy Faction".into(),
        players: Vec::new(),
        color: ENEMY_COLOR.to_f32_array(),
    });
    session.ship_templates = create_templates(world, [us, them]);
    session.wars.start(us, them);

    UniverseSaveData {
        session,
        sectors: sectors.build().data,
        gate_pairs: Vec::new(),
        // There's nowhere else to go
        unexplored_gates: Vec::new(),
        stations: Vec::new(),
        ships: ships.build().data,
        cargo_crates: Vec::new(),
    }
}

fn create_templates(
    world: &World,
    factions: [PersistentFactionId; 2],
) -> Vec<ShipTemplateSaveData> {
    let (hulls, modules) = (world.resource(), world.resource());
    let mut templates = ShipConfigurationManifest::default();
    for faction in factions {
        templates.add_starting_templates(faction, hulls, modules);
        for warship in &WARSHIPS {
            let id = warship.template(faction);
            let configuration = ShipConfiguration::new(id, warship.design(), hulls, modules);
            let configuration = configuration.unwrap_or_else(|x| panic!("{}: {x}", warship.name));
            templates.insert(id.id, ShipTemplate::new(faction, configuration));
        }
    }
    ShipTemplateSaveData::from_manifest(&templates)
}

/// Several rows of ships that face the center.
///
/// # Arguments
/// - `side`: -1.0 is on the left, 1.0 on the right.
fn add_fleet(ships: &mut ShipBuilder, faction: PersistentFactionId, side: f32, amount: u32) {
    let density = (amount as f32 / SHIPS_WITH_NORMAL_SPACING as f32).max(1.0);
    let mut distance = DISTANCE_TO_CENTER;
    for warship in &WARSHIPS {
        let amount = (amount * warship.share).div_ceil(100);
        let spacing = warship.spacing / density.sqrt();
        let per_row = (FLEET_WIDTH / spacing) as u32;
        for i in 0..amount {
            let (row, column) = (i / per_row, i % per_row);
            let ships_in_row = per_row.min(amount - row * per_row);
            let y = (column as f32 - (ships_in_row - 1) as f32 / 2.0) * spacing;
            let x = distance + row as f32 * spacing;
            let ship: &mut ShipSaveData = ships.add(
                warship.template(faction),
                LocalHexPosition::new(SECTOR, Vec2::new(x * side, y)),
                side * PI / 2.0,
                warship.name,
                ShipBehaviorSaveData::Guard,
                faction,
            );
            ship.inventory.items = vec![(AMMUNITION_ITEM_ID, warship.ammunition)];
        }
        distance += amount.div_ceil(per_row) as f32 * spacing;
    }
}

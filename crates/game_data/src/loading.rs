use crate::manifest::{Manifest, ManifestEntry};
use crate::{
    AsteroidData, COLD_CLIMATE_ID, ClusterNames, ConstructableSiteData, DefenseModuleData,
    DockingModuleData, GeneratorUpgradeData, HOT_CLIMATE_ID, Id, ItemData, ItemId,
    MOLTEN_CLIMATE_ID, PlanetBuildingData, PlanetBuildingKind, PlanetClimateData,
    ProductionModuleData, RecipeData, RecipeElement, RecyclingModuleData, SPACEPORT_ID,
    ShipHullData, ShipModuleData, ShipModuleEffect, ShipSlotKind, ShipSlotMount,
    ShipyardModuleData, StorageModuleData, TEMPERATE_CLIMATE_ID, TurretSet, UpgradeEffect,
};
use bevy::prelude::World;
use std::ffi::OsStr;
use std::fmt::{Display, Formatter};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum GameDataError {
    /// The file or folder is missing or cannot be accessed.
    UnableToRead(PathBuf, std::io::Error),
    /// The content of the file isn't what we are expecting.
    UnableToParse(PathBuf, String),
    /// Something within the file doesn't make any sense.
    InvalidEntry(PathBuf, &'static str),
}

impl Display for GameDataError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            GameDataError::UnableToRead(path, error) => {
                write!(f, "Unable to read {}: {error}", path.display())
            }
            GameDataError::UnableToParse(path, error) => {
                write!(f, "Unable to parse {}: {error}", path.display())
            }
            GameDataError::InvalidEntry(path, reason) => {
                write!(f, "Invalid entry in {}: {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for GameDataError {}

impl<T: ManifestEntry> Manifest<T> {
    /// Loads everything from a folder which contains one file for each entry.
    fn load(data_directory: &Path) -> Result<Self, GameDataError> {
        let mut result = Self::default();
        for path in find_data_files(&data_directory.join(T::DIRECTORY))? {
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) => return Err(GameDataError::UnableToRead(path, error)),
            };
            let entry: T = match ron::from_str(&text) {
                Ok(entry) => entry,
                Err(error) => return Err(GameDataError::UnableToParse(path, error.to_string())),
            };

            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            result.insert(Id::from_name(&name), entry, path);
        }
        Ok(result)
    }

    fn validate(
        &self,
        validate_entry: impl Fn(&T) -> Result<(), &'static str>,
    ) -> Result<(), GameDataError> {
        for (id, entry) in self.iter() {
            validate_entry(entry).map_err(|reason| {
                let file = self.file(id).unwrap_or(Path::new(T::DIRECTORY));
                GameDataError::InvalidEntry(file.into(), reason)
            })?;
        }
        Ok(())
    }
}

impl ClusterNames {
    fn load(data_directory: &Path) -> Result<Self, GameDataError> {
        let path = data_directory.join(Self::FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => return Err(GameDataError::UnableToRead(path, error)),
        };
        match ron::from_str(&text) {
            Ok(names) => Ok(names),
            Err(error) => Err(GameDataError::UnableToParse(path, error.to_string())),
        }
    }
}

/// Anything that isn't a data file gets ignored, as some editors and operating systems leave their own files behind.
fn find_data_files(directory: &Path) -> Result<Vec<PathBuf>, GameDataError> {
    let mut result = std::fs::read_dir(directory)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|x| x.path()))
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| GameDataError::UnableToRead(directory.into(), error))?;

    result.retain(|x| x.extension() == Some(OsStr::new("ron")));
    // Every file system has its own opinion about the order
    result.sort();
    Ok(result)
}

/// The content of all data files, before anything of it is used.
pub(crate) struct DataFolders {
    items: Manifest<ItemData>,
    recipes: Manifest<RecipeData>,
    production_modules: Manifest<ProductionModuleData>,
    ship_hulls: Manifest<ShipHullData>,
    ship_modules: Manifest<ShipModuleData>,
    shipyard_modules: Manifest<ShipyardModuleData>,
    storage_modules: Manifest<StorageModuleData>,
    docking_modules: Manifest<DockingModuleData>,
    defense_modules: Manifest<DefenseModuleData>,
    recycling_modules: Manifest<RecyclingModuleData>,
    asteroids: Manifest<AsteroidData>,
    planet_buildings: Manifest<PlanetBuildingData>,
    planet_climates: Manifest<PlanetClimateData>,
    generator_upgrades: Manifest<GeneratorUpgradeData>,
    cluster_names: ClusterNames,
}

impl DataFolders {
    pub fn load(directory: &Path) -> Result<Self, GameDataError> {
        Ok(Self {
            items: Manifest::load(directory)?,
            recipes: Manifest::load(directory)?,
            production_modules: Manifest::load(directory)?,
            ship_hulls: Manifest::load(directory)?,
            ship_modules: Manifest::load(directory)?,
            shipyard_modules: Manifest::load(directory)?,
            storage_modules: Manifest::load(directory)?,
            docking_modules: Manifest::load(directory)?,
            defense_modules: Manifest::load(directory)?,
            recycling_modules: Manifest::load(directory)?,
            asteroids: Manifest::load(directory)?,
            planet_buildings: Manifest::load(directory)?,
            planet_climates: Manifest::load(directory)?,
            generator_upgrades: Manifest::load(directory)?,
            cluster_names: ClusterNames::load(directory)?,
        })
    }

    pub fn insert_into(self, world: &mut World) {
        world.insert_resource(self.items);
        world.insert_resource(self.recipes);
        world.insert_resource(self.production_modules);
        world.insert_resource(self.ship_hulls);
        world.insert_resource(self.ship_modules);
        world.insert_resource(self.shipyard_modules);
        world.insert_resource(self.storage_modules);
        world.insert_resource(self.docking_modules);
        world.insert_resource(self.defense_modules);
        world.insert_resource(self.recycling_modules);
        world.insert_resource(self.asteroids);
        world.insert_resource(self.planet_buildings);
        world.insert_resource(self.planet_climates);
        world.insert_resource(self.generator_upgrades);
        world.insert_resource(self.cluster_names);
    }

    /// Ids are generated from names, so without this typos would only be noticed way later.
    pub fn validate(&self) -> Result<(), GameDataError> {
        (self.cluster_names.validate())
            .map_err(|reason| GameDataError::InvalidEntry(ClusterNames::FILE.into(), reason))?;

        self.items.validate(|item| {
            check(
                item.size > 0 && item.price.min <= item.price.max,
                "The size or price range is invalid",
            )?;
            check(
                !(item.is_ore && item.is_gas),
                "It's either an ore or a gas, but not both",
            )
        })?;

        self.recipes.validate(|recipe| {
            self.check_items(&recipe.input)?;
            self.check_items(&recipe.output)
        })?;

        self.production_modules.validate(|module| {
            self.check_construction(&module.constructable_data)?;
            self.check_utilities(&module.utilities)?;
            check(
                module
                    .available_recipes
                    .iter()
                    .all(|x| self.recipes.contains(x)),
                "It uses a recipe that doesn't exist",
            )
        })?;

        self.shipyard_modules.validate(|module| {
            self.check_construction(&module.constructable_data)?;
            self.check_utilities(&module.utilities)?;
            check(module.build_speed > 0, "It would never finish any ships")
        })?;

        self.storage_modules.validate(|module| {
            self.check_construction(&module.constructable_data)?;
            check(module.capacity > 0, "It doesn't provide any storage space")
        })?;

        self.docking_modules.validate(|module| {
            self.check_construction(&module.constructable_data)?;
            check(
                module.ship_capacity > 0 && module.simultaneous_interactions > 0,
                "Ships wouldn't be able to dock at a station which only has this module",
            )
        })?;

        self.ship_hulls.validate(|hull| self.check_hull(hull))?;

        self.ship_modules
            .validate(|module| self.check_ship_module(module))?;

        self.defense_modules.validate(|module| {
            self.check_construction(&module.constructable_data)?;
            self.check_turrets(&module.turrets)
        })?;

        self.recycling_modules.validate(|module| {
            self.check_construction(&module.constructable_data)?;
            check(
                module.duration > 0 && module.items > 0,
                "It would never recover anything",
            )
        })?;

        self.asteroids.validate(|asteroid| {
            check(
                self.items.contains(&asteroid.material),
                "It consists of an item that doesn't exist",
            )?;
            check(
                self.items[asteroid.material].is_ore,
                "It consists of an item that isn't an ore",
            )
        })?;

        self.generator_upgrades.validate(|upgrade| {
            check(
                (upgrade.goods.iter()).all(|x| self.items.contains(&x.item_id)),
                "It needs an item that doesn't exist",
            )?;
            check(
                !upgrade.goods.is_empty() && upgrade.goods.iter().all(|x| x.base > 0),
                "It needs to cost something, no matter what's inside the sector",
            )?;
            let has_bonus = !upgrade.bonuses.is_empty() && !upgrade.bonuses.contains(&0);
            let is_switch = matches!(
                upgrade.effect,
                UpgradeEffect::RemoveAsteroids | UpgradeEffect::StopOrbits
            );
            check(
                has_bonus != is_switch,
                "It needs some bonuses, unless its effect doesn't have any",
            )?;
            let is_percentage = matches!(
                upgrade.effect,
                UpgradeEffect::DamageReduction | UpgradeEffect::TransmuteAsteroids
            );
            check(
                !is_percentage || upgrade.bonuses.iter().all(|x| *x <= 100),
                "Its bonus can't be more than 100 %",
            )
        })?;

        // Buildings mention these, so typos over there are only their fault if all climates exist
        self.planet_climates.validate(|climate| {
            check(
                climate.ores().all(|x| self.items.contains(x)),
                "There's an ore that doesn't exist",
            )?;
            check(climate.ores().next().is_some(), "There aren't any ores")?;
            self.check_items(&climate.additional_materials)?;
            let speeds = climate.mining_speed_overrides.iter();
            check(
                speeds
                    .clone()
                    .all(|x| climate.ores().any(|ore| *ore == x.ore)),
                "There's a mining speed for an ore that doesn't exist here",
            )?;
            check(
                climate.mining_speed > 0 && speeds.clone().all(|x| x.speed > 0),
                "Mines would never get anything done",
            )
        })?;
        let climates = [
            MOLTEN_CLIMATE_ID,
            HOT_CLIMATE_ID,
            TEMPERATE_CLIMATE_ID,
            COLD_CLIMATE_ID,
        ];
        check(
            climates.iter().all(|x| self.planet_climates.contains(x)),
            "One of the climates is missing",
        )
        .map_err(|reason| {
            GameDataError::InvalidEntry(PlanetClimateData::DIRECTORY.into(), reason)
        })?;

        self.planet_buildings.validate(|building| {
            self.check_construction(&building.constructable_data)?;
            match building.kind {
                PlanetBuildingKind::Spaceport {
                    ship_capacity,
                    simultaneous_interactions,
                    capacity,
                } => check(
                    ship_capacity > 0 && simultaneous_interactions > 0 && capacity > 0,
                    "Ships wouldn't be able to deliver anything to this spaceport",
                )?,
                PlanetBuildingKind::Storage { capacity } => {
                    check(capacity > 0, "It doesn't provide any storage space")?;
                }
                PlanetBuildingKind::Mine { ore, recipe } => check(
                    (self.recipes.get(&recipe))
                        .is_none_or(|x| x.output.iter().any(|x| x.item_id == ore)),
                    "This mine doesn't produce its ore",
                )?,
                PlanetBuildingKind::Defense { turrets } => self.check_turrets(&turrets)?,
                PlanetBuildingKind::Production { .. } | PlanetBuildingKind::SolarPower { .. } => {}
            }
            if let Some(recipe) = building.kind.recipe() {
                check(
                    self.recipes.contains(recipe),
                    "It uses a recipe that doesn't exist",
                )?;
            }
            check(
                building.kind.recipe().is_some() == building.utilities.is_some(),
                "Everything with a recipe has workers who need some utilities, and nothing else does",
            )?;
            if let Some(utilities) = &building.utilities {
                self.check_utilities(utilities)?;
            }
            check(
                (building.climates.iter()).all(|x| self.planet_climates.contains(x)),
                "It needs a climate that doesn't exist",
            )
        })?;
        check(
            self.planet_buildings.contains(&SPACEPORT_ID),
            "There's no spaceport, so nobody could ever settle on a planet",
        )
        .map_err(|reason| GameDataError::InvalidEntry(PlanetBuildingData::DIRECTORY.into(), reason))
    }

    fn check_construction(&self, data: &ConstructableSiteData) -> Result<(), &'static str> {
        check(
            data.required_build_power > 0,
            "Building it needs to require some build power",
        )?;
        self.check_items(&data.required_materials)
    }

    fn check_hull(&self, hull: &ShipHullData) -> Result<(), &'static str> {
        self.check_items(&hull.required_materials)?;
        check(hull.hull_points > 0, "It would fall apart right away")?;
        check(hull.weight > 0, "It needs to have some weight")?;

        let mut slots = hull.slots.iter();
        while let Some(slot) = slots.next() {
            check(
                !slots.clone().any(|x| x.overlaps_with(slot)),
                "Two of its slots overlap",
            )?;
            if let ShipSlotMount::Weapon { arc, .. } = slot.kind {
                check(
                    arc > 0.0 && arc <= 360.0,
                    "The arc of a weapon needs to be between 0 and 360 degrees",
                )?;
            }
        }
        Ok(())
    }

    fn check_ship_module(&self, module: &ShipModuleData) -> Result<(), &'static str> {
        check(
            !module.fits.is_empty() && !module.sizes.is_empty(),
            "It doesn't fit into any slot",
        )?;
        for version in module.sizes.values() {
            self.check_items(&version.required_materials)?;
            let is_useful = match version.effect {
                ShipModuleEffect::Gun {
                    damage,
                    range,
                    cooldown,
                    ..
                } => damage > 0 && range > 0 && cooldown > 0,
                ShipModuleEffect::TugWrecks => true,
                ShipModuleEffect::MineAsteroids(x)
                | ShipModuleEffect::HarvestGas(x)
                | ShipModuleEffect::Construct(x)
                | ShipModuleEffect::Shield(x)
                | ShipModuleEffect::Armor(x)
                | ShipModuleEffect::Engine(x)
                | ShipModuleEffect::Thrusters(x)
                | ShipModuleEffect::Bay { capacity: x, .. } => x > 0,
            };
            check(is_useful, "One of its sizes doesn't do anything")?;
        }
        Ok(())
    }

    fn check_turrets(&self, turrets: &TurretSet) -> Result<(), &'static str> {
        let weapon = self.ship_modules.get(&turrets.weapon);
        let weapon = weapon.ok_or("Its turrets use a weapon that doesn't exist")?;
        check(
            weapon.fits.contains(&ShipSlotKind::Turret),
            "Its weapon doesn't fit on a turret",
        )?;
        check(
            turrets.amounts().next().is_some(),
            "There aren't any turrets",
        )?;
        for (size, _) in turrets.amounts() {
            let version = weapon.sizes.get(&size);
            let is_gun = version.is_some_and(|x| matches!(x.effect, ShipModuleEffect::Gun { .. }));
            check(is_gun, "There's no such weapon for one of the turrets")?;
        }
        Ok(())
    }

    fn check_utilities(&self, item: &ItemId) -> Result<(), &'static str> {
        check(
            self.items.contains(item),
            "Its workers want an item that doesn't exist",
        )
    }

    fn check_items(&self, items: &[RecipeElement]) -> Result<(), &'static str> {
        check(
            items.iter().all(|x| self.items.contains(&x.item_id)),
            "It requires or produces an item that doesn't exist",
        )
    }
}

fn check(is_valid: bool, reason: &'static str) -> Result<(), &'static str> {
    if is_valid { Ok(()) } else { Err(reason) }
}

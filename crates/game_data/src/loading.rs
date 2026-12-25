use crate::manifest::{Manifest, ManifestEntry};
use crate::{
    AsteroidData, ConstructableSiteData, DockingModuleData, Id, ItemData, ProductionModuleData,
    RecipeData, RecipeElement, ShipHullData, ShipWeaponData, ShipyardModuleData, StorageModuleData,
};
use bevy::platform::collections::HashMap;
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

/// Everything from a folder which contains one file for each entry.
struct DataFolder<T> {
    manifest: Manifest<T>,
    /// Ids don't know their name, but error messages should be readable.
    files: HashMap<Id<T>, PathBuf>,
}

impl<T: ManifestEntry> DataFolder<T> {
    fn load(data_directory: &Path) -> Result<Self, GameDataError> {
        let mut entries = Vec::new();
        let mut files = HashMap::new();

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
            let id = Id::from_name(&name);
            entries.push((id, entry));
            files.insert(id, path);
        }

        Ok(Self {
            manifest: Manifest::from_iter(entries),
            files,
        })
    }

    fn contains(&self, id: &Id<T>) -> bool {
        self.manifest.get(id).is_some()
    }

    fn validate(
        &self,
        validate_entry: impl Fn(&T) -> Result<(), &'static str>,
    ) -> Result<(), GameDataError> {
        for (id, entry) in self.manifest.iter() {
            validate_entry(entry)
                .map_err(|reason| GameDataError::InvalidEntry(self.files[id].clone(), reason))?;
        }
        Ok(())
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
    items: DataFolder<ItemData>,
    recipes: DataFolder<RecipeData>,
    production_modules: DataFolder<ProductionModuleData>,
    ship_hulls: DataFolder<ShipHullData>,
    ship_weapons: DataFolder<ShipWeaponData>,
    shipyard_modules: DataFolder<ShipyardModuleData>,
    storage_modules: DataFolder<StorageModuleData>,
    docking_modules: DataFolder<DockingModuleData>,
    asteroids: DataFolder<AsteroidData>,
}

impl DataFolders {
    pub fn load(directory: &Path) -> Result<Self, GameDataError> {
        Ok(Self {
            items: DataFolder::load(directory)?,
            recipes: DataFolder::load(directory)?,
            production_modules: DataFolder::load(directory)?,
            ship_hulls: DataFolder::load(directory)?,
            ship_weapons: DataFolder::load(directory)?,
            shipyard_modules: DataFolder::load(directory)?,
            storage_modules: DataFolder::load(directory)?,
            docking_modules: DataFolder::load(directory)?,
            asteroids: DataFolder::load(directory)?,
        })
    }

    pub fn insert_into(self, world: &mut World) {
        world.insert_resource(self.items.manifest);
        world.insert_resource(self.recipes.manifest);
        world.insert_resource(self.production_modules.manifest);
        world.insert_resource(self.ship_hulls.manifest);
        world.insert_resource(self.ship_weapons.manifest);
        world.insert_resource(self.shipyard_modules.manifest);
        world.insert_resource(self.storage_modules.manifest);
        world.insert_resource(self.docking_modules.manifest);
        world.insert_resource(self.asteroids.manifest);
    }

    /// Ids are generated from names, so without this typos would only be noticed way later.
    pub fn validate(&self) -> Result<(), GameDataError> {
        self.items.validate(|item| {
            check(
                item.size > 0 && item.price.min <= item.price.max,
                "The size or price range is invalid",
            )
        })?;

        self.recipes.validate(|recipe| {
            self.check_items(&recipe.input)?;
            self.check_items(&recipe.output)
        })?;

        self.production_modules.validate(|module| {
            self.check_construction(&module.constructable_data)?;
            check(
                module
                    .available_recipes
                    .iter()
                    .all(|x| self.recipes.contains(x)),
                "It uses a recipe that doesn't exist",
            )
        })?;

        self.shipyard_modules
            .validate(|module| self.check_construction(&module.constructable_data))?;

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

        self.ship_hulls
            .validate(|hull| self.check_items(&hull.required_materials))?;

        self.ship_weapons
            .validate(|weapon| self.check_items(&weapon.required_materials))?;

        self.asteroids.validate(|asteroid| {
            check(
                self.items.contains(&asteroid.material),
                "It consists of an item that doesn't exist",
            )
        })
    }

    fn check_construction(&self, data: &ConstructableSiteData) -> Result<(), &'static str> {
        check(
            data.required_build_power > 0,
            "Building it needs to require some build power",
        )?;
        self.check_items(&data.required_materials)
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

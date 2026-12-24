use crate::manifest::{Manifest, ManifestEntry};
use crate::{
    AsteroidData, AsteroidManifest, ConstructableSiteData, DockingModuleData,
    DockingModuleManifest, ItemData, ItemManifest, ProductionModuleData, ProductionModuleManifest,
    RecipeData, RecipeElement, RecipeManifest, ShipHullData, ShipHullManifest, ShipWeaponData,
    ShipWeaponManifest, ShipyardModuleData, ShipyardModuleManifest, StorageModuleData,
    StorageModuleManifest,
};
use serde::Deserialize;
use std::fmt::{Display, Formatter};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum GameDataError {
    /// The file is missing or cannot be accessed.
    UnableToRead(PathBuf, std::io::Error),
    /// The content of the file isn't what we are expecting.
    UnableToParse(PathBuf, String),
    /// Something within the file doesn't make any sense.
    InvalidEntry {
        file: &'static str,
        entry: String,
        reason: String,
    },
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
            GameDataError::InvalidEntry {
                file,
                entry,
                reason,
            } => write!(f, "Invalid entry '{entry}' in {file}: {reason}"),
        }
    }
}

impl std::error::Error for GameDataError {}

/// Reads all entries from their file, which is a simple list.
pub(crate) fn load_manifest<T: ManifestEntry>(
    directory: &Path,
) -> Result<Manifest<T>, GameDataError> {
    let path = directory.join(T::FILE_NAME);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| GameDataError::UnableToRead(path.clone(), error))?;
    let entries = parse::<Vec<T::Raw>>(&text)
        .map_err(|error| GameDataError::UnableToParse(path.clone(), error))?;

    Manifest::new(entries.into_iter().map(Into::into))
        .map_err(|error| GameDataError::UnableToParse(path, error.to_string()))
}

fn parse<T: for<'de> Deserialize<'de>>(text: &str) -> Result<T, String> {
    ron::from_str(text).map_err(|error| error.to_string())
}

/// All manifests which reference each other.
pub(crate) struct ManifestReferences<'a> {
    pub items: &'a ItemManifest,
    pub item_recipes: &'a RecipeManifest,
    pub production_modules: &'a ProductionModuleManifest,
    pub ship_hulls: &'a ShipHullManifest,
    pub ship_weapons: &'a ShipWeaponManifest,
    pub shipyard_modules: &'a ShipyardModuleManifest,
    pub storage_modules: &'a StorageModuleManifest,
    pub docking_modules: &'a DockingModuleManifest,
    pub asteroids: &'a AsteroidManifest,
}

impl ManifestReferences<'_> {
    /// Ids are generated from names, so without this typos would only be noticed way later.
    pub fn validate(&self) -> Result<(), GameDataError> {
        for (_, item) in self.items.iter() {
            let is_valid = item.size > 0 && item.price.min <= item.price.max;
            check::<ItemData>(&item.name, is_valid, "The size or price range is invalid")?;
        }

        for (_, recipe) in self.item_recipes.iter() {
            self.check_items::<RecipeData>(&recipe.name, &recipe.input)?;
            self.check_items::<RecipeData>(&recipe.name, &recipe.output)?;
        }

        for (_, module) in self.production_modules.iter() {
            self.check_construction::<ProductionModuleData>(
                &module.name,
                &module.constructable_data,
            )?;
            check::<ProductionModuleData>(
                &module.name,
                module
                    .available_recipes
                    .iter()
                    .all(|x| self.item_recipes.get(x).is_some()),
                "It uses a recipe that doesn't exist",
            )?;
        }

        for (_, module) in self.shipyard_modules.iter() {
            self.check_construction::<ShipyardModuleData>(
                &module.name,
                &module.constructable_data,
            )?;
        }

        for (_, module) in self.storage_modules.iter() {
            self.check_construction::<StorageModuleData>(&module.name, &module.constructable_data)?;
            check::<StorageModuleData>(
                &module.name,
                module.capacity > 0,
                "It doesn't provide any storage space",
            )?;
        }

        for (_, module) in self.docking_modules.iter() {
            self.check_construction::<DockingModuleData>(&module.name, &module.constructable_data)?;
            check::<DockingModuleData>(
                &module.name,
                module.ship_capacity > 0 && module.simultaneous_interactions > 0,
                "Ships wouldn't be able to dock at a station which only has this module",
            )?;
        }

        for (_, hull) in self.ship_hulls.iter() {
            self.check_items::<ShipHullData>(&hull.name, &hull.required_materials)?;
        }

        for (id, weapon) in self.ship_weapons.iter() {
            self.check_items::<ShipWeaponData>(&format!("{id:?}"), &weapon.required_materials)?;
        }

        for (_, asteroid) in self.asteroids.iter() {
            check::<AsteroidData>(
                &asteroid.name,
                self.items.get(&asteroid.material).is_some(),
                "It consists of an item that doesn't exist",
            )?;
        }

        Ok(())
    }

    fn check_construction<T: ManifestEntry>(
        &self,
        entry: &str,
        data: &ConstructableSiteData,
    ) -> Result<(), GameDataError> {
        check::<T>(
            entry,
            data.required_build_power > 0,
            "Building it needs to require some build power",
        )?;
        self.check_items::<T>(entry, &data.required_materials)
    }

    fn check_items<T: ManifestEntry>(
        &self,
        entry: &str,
        items: &[RecipeElement],
    ) -> Result<(), GameDataError> {
        check::<T>(
            entry,
            items.iter().all(|x| self.items.get(&x.item_id).is_some()),
            "It requires or produces an item that doesn't exist",
        )
    }
}

fn check<T: ManifestEntry>(entry: &str, is_valid: bool, reason: &str) -> Result<(), GameDataError> {
    if is_valid {
        Ok(())
    } else {
        Err(GameDataError::InvalidEntry {
            file: T::FILE_NAME,
            entry: entry.into(),
            reason: reason.into(),
        })
    }
}

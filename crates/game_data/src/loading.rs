use crate::{
    AsteroidManifest, ConstructableSiteData, DockingModuleManifest, ItemManifest,
    ProductionModuleManifest, RecipeElement, RecipeManifest, ShipHullManifest, ShipWeaponManifest,
    ShipyardModuleManifest, StorageModuleManifest,
};
use bevy::platform::collections::HashMap;
use bevy::prelude::World;
use leafwing_manifest::identifier::Id;
use leafwing_manifest::manifest::Manifest;
use serde::Deserialize;
use std::fmt::{Display, Formatter};
use std::path::{Path, PathBuf};

/// A manifest that's stored as a list of entries in a file.
pub(crate) trait ManifestFile: Manifest {
    const FILE_NAME: &'static str;
}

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

/// Every entry needs to have its own id.
#[derive(Debug)]
pub struct DuplicateIdError {
    name: String,
}

impl Display for DuplicateIdError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "There's more than one entry with the id of '{}'",
            self.name
        )
    }
}

impl std::error::Error for DuplicateIdError {}

/// Collects all entries, which consist of their id, their name and the actual data.
pub(crate) fn collect_unique<T>(
    entries: impl Iterator<Item = (Id<T>, String, T)>,
) -> Result<HashMap<Id<T>, T>, DuplicateIdError> {
    let mut result = HashMap::new();
    for (id, name, entry) in entries {
        if result.insert(id, entry).is_some() {
            return Err(DuplicateIdError { name });
        }
    }
    Ok(result)
}

pub(crate) fn load_manifest<M: ManifestFile>(
    directory: &Path,
    world: &mut World,
) -> Result<M, GameDataError> {
    let path = directory.join(M::FILE_NAME);
    let text = std::fs::read_to_string(&path)
        .map_err(|error| GameDataError::UnableToRead(path.clone(), error))?;
    let raw_manifest = parse::<M::RawManifest>(&text)
        .map_err(|error| GameDataError::UnableToParse(path.clone(), error))?;

    M::from_raw_manifest(raw_manifest, world)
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
            check::<ItemManifest>(&item.name, is_valid, "The size or price range is invalid")?;
        }

        for (_, recipe) in self.item_recipes.iter() {
            self.check_items::<RecipeManifest>(&recipe.name, &recipe.input)?;
            self.check_items::<RecipeManifest>(&recipe.name, &recipe.output)?;
        }

        for (_, module) in self.production_modules.iter() {
            self.check_construction::<ProductionModuleManifest>(
                &module.name,
                &module.constructable_data,
            )?;
            check::<ProductionModuleManifest>(
                &module.name,
                module
                    .available_recipes
                    .iter()
                    .all(|x| self.item_recipes.get_by_ref(x).is_some()),
                "It uses a recipe that doesn't exist",
            )?;
        }

        for (_, module) in self.shipyard_modules.iter() {
            self.check_construction::<ShipyardModuleManifest>(
                &module.name,
                &module.constructable_data,
            )?;
        }

        for (_, module) in self.storage_modules.iter() {
            self.check_construction::<StorageModuleManifest>(
                &module.name,
                &module.constructable_data,
            )?;
            check::<StorageModuleManifest>(
                &module.name,
                module.capacity > 0,
                "It doesn't provide any storage space",
            )?;
        }

        for (_, module) in self.docking_modules.iter() {
            self.check_construction::<DockingModuleManifest>(
                &module.name,
                &module.constructable_data,
            )?;
            check::<DockingModuleManifest>(
                &module.name,
                module.ship_capacity > 0 && module.simultaneous_interactions > 0,
                "Ships wouldn't be able to dock at a station which only has this module",
            )?;
        }

        for (_, hull) in self.ship_hulls.iter() {
            self.check_items::<ShipHullManifest>(&hull.name, &hull.required_materials)?;
        }

        for (id, weapon) in self.ship_weapons.iter() {
            self.check_items::<ShipWeaponManifest>(&format!("{id:?}"), &weapon.required_materials)?;
        }

        for (_, asteroid) in self.asteroids.iter() {
            check::<AsteroidManifest>(
                &asteroid.name,
                self.items.get_by_ref(&asteroid.material).is_some(),
                "It consists of an item that doesn't exist",
            )?;
        }

        Ok(())
    }

    fn check_construction<M: ManifestFile>(
        &self,
        entry: &str,
        data: &ConstructableSiteData,
    ) -> Result<(), GameDataError> {
        check::<M>(
            entry,
            data.required_build_power > 0,
            "Building it needs to require some build power",
        )?;
        self.check_items::<M>(entry, &data.required_materials)
    }

    fn check_items<M: ManifestFile>(
        &self,
        entry: &str,
        items: &[RecipeElement],
    ) -> Result<(), GameDataError> {
        check::<M>(
            entry,
            items
                .iter()
                .all(|x| self.items.get_by_ref(&x.item_id).is_some()),
            "It requires or produces an item that doesn't exist",
        )
    }
}

fn check<M: ManifestFile>(entry: &str, is_valid: bool, reason: &str) -> Result<(), GameDataError> {
    if is_valid {
        Ok(())
    } else {
        Err(GameDataError::InvalidEntry {
            file: M::FILE_NAME,
            entry: entry.into(),
            reason: reason.into(),
        })
    }
}

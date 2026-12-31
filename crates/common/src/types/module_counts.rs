use crate::components::StationExtensions;
use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::constants;
use game_data::{ConstructableModuleId, ConstructableModules, RecipeElement, SPACEPORT_ID};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

/// How many modules of each kind a station has, no matter which of its components they belong to.
///
/// Decides which of them can be torn down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModuleCounts(BTreeMap<ConstructableModuleId, u32>);

/// Why a module has to stay.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TearDownError {
    DoesNotExist,
    /// There wouldn't be any space for the goods inside.
    LastStorageModule,
    /// Docked ships would be stuck, and nobody could get to the goods anymore.
    LastDockingModule,
    /// Same as for docking modules, and it's also the reason why the planet belongs to somebody.
    LastSpaceport,
}

impl Display for TearDownError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DoesNotExist => write!(f, "The station doesn't have a module like that"),
            Self::LastStorageModule => write!(f, "Stations need to keep some storage"),
            Self::LastDockingModule => write!(f, "Stations need to keep a docking bay"),
            Self::LastSpaceport => write!(f, "Colonies need to keep a spaceport"),
        }
    }
}

impl ModuleCounts {
    pub fn new(
        extensions: &StationExtensions,
        production: Option<&ProductionFacility>,
        shipyard: Option<&Shipyard>,
    ) -> Self {
        let production = production.into_iter().flat_map(|x| &x.modules);
        let production = production.map(|(id, x)| (ConstructableModuleId::from(*id), x.amount));
        let shipyard = shipyard.into_iter().flat_map(|x| &x.modules);
        let shipyard =
            shipyard.map(|(id, x)| (ConstructableModuleId::ShipyardModule(*id), x.amount));
        let storage = extensions.storage_modules.iter();
        let storage = storage.map(|(id, x)| (ConstructableModuleId::StorageModule(*id), *x));
        let docking = extensions.docking_modules.iter();
        let docking = docking.map(|(id, x)| (ConstructableModuleId::DockingModule(*id), *x));
        let buildings = extensions.buildings.iter();
        let buildings = buildings.map(|(id, x)| (ConstructableModuleId::PlanetBuilding(*id), *x));

        production
            .chain(shipyard)
            .chain(storage)
            .chain(docking)
            .chain(buildings)
            .collect()
    }

    pub fn get(&self, module: &ConstructableModuleId) -> u32 {
        self.0.get(module).copied().unwrap_or(0)
    }

    /// How many buildings there are on this planet.
    pub fn buildings(&self) -> u32 {
        let buildings = self.0.iter().filter(|(id, _)| is_building(id));
        buildings.map(|(_, amount)| amount).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }

    /// Everything that's there, in the order of its id.
    pub fn iter(&self) -> impl Iterator<Item = (ConstructableModuleId, u32)> {
        let modules = self.0.iter().filter(|(_, amount)| **amount > 0);
        modules.map(|(id, amount)| (*id, *amount))
    }

    /// How many hull points a station with these modules has.
    pub fn hull_points(&self, modules: &ConstructableModules) -> u32 {
        let of_modules = self.iter().map(|(id, amount)| {
            let build_power = modules.get(&id).map_or(0, |x| x.required_build_power);
            u64::from(build_power) * u64::from(amount)
        });
        let of_modules =
            of_modules.sum::<u64>() * u64::from(constants::HULL_POINTS_PER_BUILD_POWER);
        let total = u64::from(constants::BASE_HULL_POINTS_OF_STATIONS) + of_modules;
        total.min(u32::MAX.into()) as u32
    }

    /// Everything that was used to build these modules in space. The same item might be there more than once.
    pub fn materials(&self, modules: &ConstructableModules) -> Vec<RecipeElement> {
        let materials = self.iter().flat_map(|(id, amount)| {
            let materials = modules.get(&id).map(|x| x.required_materials.clone());
            let materials = materials.unwrap_or_default().into_iter();
            materials.map(move |x| RecipeElement {
                item_id: x.item_id,
                amount: x.amount.saturating_mul(amount),
            })
        });
        materials.collect()
    }

    /// Whether this module could be torn down right now.
    pub fn check_tear_down(&self, module: &ConstructableModuleId) -> Result<(), TearDownError> {
        if self.get(module) == 0 {
            return Err(TearDownError::DoesNotExist);
        }

        let is_last = |is_same_kind: fn(&ConstructableModuleId) -> bool| {
            let modules = self.0.iter().filter(|(id, _)| is_same_kind(id));
            modules.map(|(_, amount)| amount).sum::<u32>() == 1
        };
        match module {
            ConstructableModuleId::StorageModule(_)
                if is_last(|x| matches!(x, ConstructableModuleId::StorageModule(_))) =>
            {
                Err(TearDownError::LastStorageModule)
            }
            ConstructableModuleId::DockingModule(_)
                if is_last(|x| matches!(x, ConstructableModuleId::DockingModule(_))) =>
            {
                Err(TearDownError::LastDockingModule)
            }
            ConstructableModuleId::PlanetBuilding(id)
                if *id == SPACEPORT_ID && self.get(module) == 1 =>
            {
                Err(TearDownError::LastSpaceport)
            }
            _ => Ok(()),
        }
    }

    /// Removes a single module, unless it has to stay.
    pub fn tear_down(&mut self, module: &ConstructableModuleId) -> Result<(), TearDownError> {
        self.check_tear_down(module)?;
        if let Some(amount) = self.0.get_mut(module) {
            *amount -= 1;
        }
        Ok(())
    }
}

fn is_building(id: &ConstructableModuleId) -> bool {
    matches!(id, ConstructableModuleId::PlanetBuilding(_))
}

impl FromIterator<(ConstructableModuleId, u32)> for ModuleCounts {
    fn from_iter<T: IntoIterator<Item = (ConstructableModuleId, u32)>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::components::shipyard::ShipyardModule;
    use game_data::{
        DOCKING_MODULE_T0_ID, DockingModuleId, PlanetBuildingId, SHIPYARD_MODULE_T0_ID,
        SILICA_PRODUCTION_MODULE_T0_ID, STORAGE_MODULE_T0_ID, StorageModuleId,
    };
    use rstest::rstest;

    const SILICA: ConstructableModuleId =
        ConstructableModuleId::ProductionModule(SILICA_PRODUCTION_MODULE_T0_ID);
    const SHIPYARD: ConstructableModuleId =
        ConstructableModuleId::ShipyardModule(SHIPYARD_MODULE_T0_ID);
    const STORAGE: ConstructableModuleId =
        ConstructableModuleId::StorageModule(STORAGE_MODULE_T0_ID);
    const BETTER_STORAGE: ConstructableModuleId =
        ConstructableModuleId::StorageModule(StorageModuleId::from_name("storage_module_t1"));
    const DOCKING: ConstructableModuleId =
        ConstructableModuleId::DockingModule(DOCKING_MODULE_T0_ID);
    const BETTER_DOCKING: ConstructableModuleId =
        ConstructableModuleId::DockingModule(DockingModuleId::from_name("docking_module_t1"));

    const SPACEPORT: ConstructableModuleId = ConstructableModuleId::PlanetBuilding(SPACEPORT_ID);
    const MINE: ConstructableModuleId =
        ConstructableModuleId::PlanetBuilding(PlanetBuildingId::from_name("iron_ore_mine"));

    #[test]
    fn counts_everything() {
        let extensions = StationExtensions::default().with_modules([STORAGE, STORAGE, DOCKING]);
        let shipyard = Shipyard {
            modules: [(SHIPYARD_MODULE_T0_ID, ShipyardModule::default())].into(),
            queue: Vec::new(),
        };
        let counts = ModuleCounts::new(&extensions, None, Some(&shipyard));
        let expected = [(STORAGE, 2), (DOCKING, 1), (SHIPYARD, 1)];
        assert_eq!(expected.into_iter().collect::<ModuleCounts>(), counts);
        assert_eq!(0, counts.get(&SILICA));
        assert_eq!(0, counts.buildings());
        let counts: ModuleCounts = [(SPACEPORT, 1), (MINE, 2)].into_iter().collect();
        assert_eq!(3, counts.buildings());
    }

    #[rstest]
    #[case::production(&[(SILICA, 1)], SILICA, Ok(()))]
    #[case::shipyard(&[(SHIPYARD, 1)], SHIPYARD, Ok(()))]
    #[case::missing(&[(SHIPYARD, 1)], SILICA, Err(TearDownError::DoesNotExist))]
    #[case::already_gone(&[(SILICA, 0)], SILICA, Err(TearDownError::DoesNotExist))]
    #[case::one_of_two_storages(&[(STORAGE, 2)], STORAGE, Ok(()))]
    #[case::replaced_storage(&[(STORAGE, 1), (BETTER_STORAGE, 1)], STORAGE, Ok(()))]
    #[case::last_storage(&[(STORAGE, 1), (DOCKING, 5)], STORAGE, Err(TearDownError::LastStorageModule))]
    #[case::last_storage_after_replacing_it(
        &[(STORAGE, 0), (BETTER_STORAGE, 1)], BETTER_STORAGE, Err(TearDownError::LastStorageModule)
    )]
    #[case::replaced_docking(&[(DOCKING, 1), (BETTER_DOCKING, 1)], DOCKING, Ok(()))]
    #[case::building(&[(SPACEPORT, 1), (MINE, 1)], MINE, Ok(()))]
    #[case::one_of_two_spaceports(&[(SPACEPORT, 2)], SPACEPORT, Ok(()))]
    #[case::last_spaceport(&[(SPACEPORT, 1), (MINE, 5)], SPACEPORT, Err(TearDownError::LastSpaceport))]
    #[case::last_docking(&[(DOCKING, 1), (STORAGE, 5)], DOCKING, Err(TearDownError::LastDockingModule))]
    fn tear_down(
        #[case] modules: &[(ConstructableModuleId, u32)],
        #[case] module: ConstructableModuleId,
        #[case] expected: Result<(), TearDownError>,
    ) {
        let mut counts: ModuleCounts = modules.iter().copied().collect();
        let before = counts.clone();
        assert_eq!(expected, counts.tear_down(&module));
        let removed = u32::from(expected.is_ok());
        assert_eq!(before.get(&module) - removed, counts.get(&module));
    }
}

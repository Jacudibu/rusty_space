use crate::constants::{HULL_POINTS_PER_BUILD_POWER, REPAIR_COST_PERCENTAGE};
use crate::types::module_counts::ModuleCounts;
use game_data::{ConstructableModules, ConstructableSiteData, ItemId, RecipeElement};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const PERCENT: u64 = 100;

/// Builders restore the hull points of a station bit by bit. That needs the same materials as building its modules, but always
/// less of them, and less time.
///
/// All of this is decided once at the start. If there's more damage after that, somebody has to begin all over again.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StationRepairs {
    pub hull_points: u32,
    pub required_build_power: u32,
    pub materials: Vec<(ItemId, u32)>,
    /// The total amount of build power that has already been applied.
    pub progress: f32,
    /// Which materials are going to be consumed next.
    pub next_step: usize,
}

impl StationRepairs {
    /// What it takes to repair this much damage of a station with these modules.
    pub fn new(missing_hull: u32, station: &ModuleCounts, modules: &ConstructableModules) -> Self {
        let max_hull = u64::from(station.hull_points(modules).max(1));
        let mut materials = BTreeMap::<ItemId, u64>::new();
        for material in station.materials(modules) {
            *materials.entry(material.item_id).or_default() += u64::from(material.amount);
        }
        let share = |amount: u64| {
            let for_everything = amount * REPAIR_COST_PERCENTAGE;
            (for_everything * u64::from(missing_hull)).div_ceil(PERCENT * max_hull) as u32
        };
        let build_power = u64::from(max_hull as u32 / HULL_POINTS_PER_BUILD_POWER);
        Self {
            hull_points: missing_hull,
            required_build_power: share(build_power).max(1),
            materials: (materials.into_iter())
                .map(|(item, amount)| (item, share(amount)))
                .filter(|(_, amount)| *amount > 0)
                .collect(),
            progress: 0.0,
            next_step: 0,
        }
    }

    /// Works just like building a module.
    pub fn data(&self) -> ConstructableSiteData {
        let materials = self.materials.iter();
        let materials = materials.map(|(item_id, amount)| RecipeElement {
            item_id: *item_id,
            amount: *amount,
        });
        ConstructableSiteData::new(self.required_build_power, materials.collect())
    }

    /// How many hull points have been restored so far.
    pub fn restored(&self) -> u32 {
        let progress = self.progress / self.required_build_power as f32;
        if progress >= 1.0 {
            self.hull_points
        } else {
            (self.hull_points as f32 * progress) as u32
        }
    }

    pub fn remaining_materials(&self) -> BTreeMap<ItemId, u32> {
        let mut result = BTreeMap::new();
        let data = self.data();
        let steps = data.required_materials_per_step.iter();
        for material in steps.skip(self.next_step).flatten() {
            *result.entry(material.item_id).or_default() += material.amount;
        }
        result
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::components::StationExtensions;
    use bevy::ecs::system::SystemState;
    use bevy::prelude::World;
    use game_data::GameData;
    use std::path::Path;

    const GAME_DATA_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data");

    #[test]
    fn repairs_are_cheaper_and_faster_than_new_modules() {
        let mut world = World::new();
        GameData::load(Path::new(GAME_DATA_DIRECTORY), &mut world).unwrap();
        let mut state = SystemState::<ConstructableModules>::new(&mut world);
        let modules = state.get(&world).unwrap();

        let mut extensions = StationExtensions::default();
        for (id, _) in world
            .resource::<game_data::StorageModuleManifest>()
            .iter()
            .take(2)
        {
            extensions.add_storage_module(*id);
        }
        let station = ModuleCounts::new(&extensions, None, None);
        let max_hull = station.hull_points(&modules);
        let materials: u32 = station.materials(&modules).iter().map(|x| x.amount).sum();
        let total = |x: &StationRepairs| x.materials.iter().map(|(_, amount)| amount).sum::<u32>();

        let mut previous = StationRepairs::new(1, &station, &modules);
        assert!(total(&previous) > 0, "Nobody works for free");
        for missing in [max_hull / 2, max_hull - 1] {
            let repairs = StationRepairs::new(missing, &station, &modules);
            assert!(total(&repairs) > total(&previous));
            assert!(repairs.required_build_power > previous.required_build_power);
            assert!(total(&repairs) < materials * 6 / 10);
            assert_eq!(
                total(&repairs),
                repairs.remaining_materials().values().sum()
            );
            previous = repairs;
        }

        assert_eq!(0, previous.restored());
        previous.progress = previous.required_build_power as f32 / 2.0;
        assert_eq!((max_hull - 1) / 2, previous.restored());
        previous.progress = previous.required_build_power as f32;
        assert_eq!(max_hull - 1, previous.restored());
    }
}

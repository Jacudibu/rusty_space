use crate::components::Workforce;
use crate::components::production_facility::ProductionFacility;
use crate::components::shipyard::Shipyard;
use crate::constants::{
    MILLISECONDS_PER_MINUTE, SUPPLIES_PER_MODULE_AND_MINUTE, SUPPLY_STORAGE_IN_MINUTES,
};
use crate::producers::Producers;
use crate::simulation_time::Milliseconds;
use bevy::ecs::system::SystemParam;
use bevy::prelude::Res;
use game_data::{
    ConstructableModuleId, GADGET_ITEM_ID, ItemId, MEAL_ITEM_ID, ProducerId, ShipyardModuleManifest,
};
use std::collections::BTreeMap;

/// Figures out who works on a station, and what they want.
#[derive(SystemParam)]
pub struct WorkforceDemand<'w> {
    pub producers: Producers<'w>,
    shipyard_modules: Res<'w, ShipyardModuleManifest>,
}

impl WorkforceDemand<'_> {
    pub fn workers_of(
        &self,
        production: Option<&ProductionFacility>,
        shipyard: Option<&Shipyard>,
    ) -> Workers {
        let mut result = Workers::default();
        for (id, module) in production.iter().flat_map(|x| &x.modules) {
            self.add_module(&mut result, (*id).into(), module.amount);
        }
        for (id, module) in shipyard.iter().flat_map(|x| &x.modules) {
            self.add_module(
                &mut result,
                ConstructableModuleId::ShipyardModule(*id),
                module.amount,
            );
        }
        result
    }

    /// Storage, docking, defense and recycling modules don't have any workers, and neither do spaceports.
    pub fn add_module(&self, workers: &mut Workers, module: ConstructableModuleId, amount: u32) {
        let utilities = match module {
            ConstructableModuleId::ProductionModule(id) => {
                self.producers.utilities_of(&ProducerId::Module(id))
            }
            ConstructableModuleId::ShipyardModule(id) => {
                self.shipyard_modules.get(&id).map(|x| x.utilities)
            }
            ConstructableModuleId::PlanetBuilding(id) => {
                self.producers.utilities_of(&ProducerId::Building(id))
            }
            ConstructableModuleId::StorageModule(_)
            | ConstructableModuleId::DockingModule(_)
            | ConstructableModuleId::DefenseModule(_)
            | ConstructableModuleId::RecyclingModule(_) => None,
        };
        if let Some(utilities) = utilities {
            *workers.modules_by_utilities.entry(utilities).or_default() += amount;
        }
    }

    /// Whether there are any workers at all who might want this.
    pub fn is_supply(&self, item: &ItemId) -> bool {
        let mut shipyards = self.shipyard_modules.iter().map(|(_, x)| x.utilities);
        [MEAL_ITEM_ID, GADGET_ITEM_ID].contains(item)
            || self.producers.is_utility(item)
            || shipyards.any(|x| x == *item)
    }
}

/// Everyone who works on a station. All modules have the same amount of workers, so this only counts modules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workers {
    modules_by_utilities: BTreeMap<ItemId, u32>,
}

/// Something that makes workers happy.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Supply {
    pub item: ItemId,
    /// How many modules there are with workers who want this.
    pub modules: u32,
}

impl Workers {
    /// Food, utilities and entertainment are equally important.
    const KINDS_OF_SUPPLIES: u32 = 3;

    /// How many modules have any workers.
    pub fn modules(&self) -> u32 {
        self.modules_by_utilities.values().sum()
    }

    /// Everything that somebody wants: food, utilities and entertainment.
    /// There may be more than one kind of utilities, but everyone only wants one of them.
    pub fn supplies(&self) -> impl Iterator<Item = Supply> {
        let modules = self.modules();
        let for_everyone = |item| (modules > 0).then_some(Supply { item, modules });
        let utilities = self.modules_by_utilities.iter();
        let utilities = utilities.map(|(item, modules)| Supply {
            item: *item,
            modules: *modules,
        });

        for_everyone(MEAL_ITEM_ID)
            .into_iter()
            .chain(utilities)
            .chain(for_everyone(GADGET_ITEM_ID))
    }

    /// How happy they are going to be after a while if this is all they get.
    pub fn happiness_with(&self, supplies: impl IntoIterator<Item = Supply>) -> u32 {
        let supplied: u32 = supplies.into_iter().map(|x| x.modules).sum();
        let wanted = self.modules() * Self::KINDS_OF_SUPPLIES;
        supplied * Workforce::MAX_HAPPINESS / wanted.max(1)
    }
}

impl Supply {
    pub fn units_per_minute(&self) -> u32 {
        self.modules * SUPPLIES_PER_MODULE_AND_MINUTE
    }

    /// How long a single unit of it lasts for all of them.
    pub fn duration_per_unit(&self) -> Milliseconds {
        (MILLISECONDS_PER_MINUTE / Milliseconds::from(self.units_per_minute().max(1))).max(1)
    }

    /// How much of it a station should have in stock.
    pub fn units_in_stock(&self) -> u32 {
        self.units_per_minute() * SUPPLY_STORAGE_IN_MINUTES
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use game_data::{LAB_SUPPLIES_ITEM_ID, TOOL_ITEM_ID};
    use rstest::rstest;

    fn workers(tools: u32, lab_supplies: u32) -> Workers {
        let modules = [(TOOL_ITEM_ID, tools), (LAB_SUPPLIES_ITEM_ID, lab_supplies)];
        Workers {
            modules_by_utilities: modules.into_iter().filter(|x| x.1 > 0).collect(),
        }
    }

    #[test]
    fn everyone_wants_three_things() {
        let supplies: Vec<_> = workers(2, 0).supplies().collect();
        let expected = [MEAL_ITEM_ID, TOOL_ITEM_ID, GADGET_ITEM_ID];
        assert_eq!(expected.map(|item| Supply { item, modules: 2 }), *supplies);

        assert_eq!(0, workers(0, 0).supplies().count());
    }

    #[rstest]
    #[case::nothing(2, 0, &[], 0)]
    #[case::food(2, 0, &[MEAL_ITEM_ID], 333)]
    #[case::food_and_utilities(2, 0, &[MEAL_ITEM_ID, TOOL_ITEM_ID], 666)]
    #[case::everything(2, 0, &[MEAL_ITEM_ID, TOOL_ITEM_ID, GADGET_ITEM_ID], 1000)]
    #[case::only_some_have_utilities(3, 1, &[TOOL_ITEM_ID], 250)]
    #[case::only_a_few_have_utilities(3, 1, &[LAB_SUPPLIES_ITEM_ID], 83)]
    #[case::nobody_needs_these(1, 0, &[LAB_SUPPLIES_ITEM_ID], 0)]
    #[case::nobody_is_there(0, 0, &[MEAL_ITEM_ID], 0)]
    #[case::both_kinds_of_utilities(
        3, 1, &[MEAL_ITEM_ID, TOOL_ITEM_ID, LAB_SUPPLIES_ITEM_ID, GADGET_ITEM_ID], 1000
    )]
    fn happiness_depends_on_what_is_there(
        #[case] tools: u32,
        #[case] lab_supplies: u32,
        #[case] available: &[ItemId],
        #[case] expected: u32,
    ) {
        let workers = workers(tools, lab_supplies);
        let supplies = workers.supplies().filter(|x| available.contains(&x.item));
        assert_eq!(expected, workers.happiness_with(supplies));
    }
}

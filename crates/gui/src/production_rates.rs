use common::components::Workforce;
use common::constants::MILLISECONDS_PER_MINUTE;
use common::producers::{LocalConditions, Producers};
use common::sector_upgrades::SectorUpgrades;
use common::types::entity_wrappers::SectorEntity;
use game_data::{
    ConstructableModuleId, GameData, ItemId, ProducerId, RecipeElement, UpgradeEffect,
};
use std::collections::BTreeMap;

/// How much of everything is produced and used up per minute, as long as nobody has to wait for anything.
/// Doesn't include whatever the workers want.
pub struct ProductionRates {
    made: BTreeMap<ItemId, f32>,
    used: BTreeMap<ItemId, f32>,
}

/// How much faster the generator of the sector and happy workers make all production and shipyard modules of a station.
/// Nobody is happy if there are no workers yet.
pub fn speed_of_station(
    upgrades: &SectorUpgrades,
    sector: SectorEntity,
    workforce: Option<&Workforce>,
) -> f32 {
    let bonus = upgrades.bonus(sector, UpgradeEffect::ProductionSpeed);
    (100 + bonus) as f32 / 100.0 * workforce.map_or(1.0, Workforce::speed)
}

impl ProductionRates {
    /// The speed is what's the same for all modules of the station, see [speed_of_station].
    pub fn new(
        data: &GameData,
        producers: &Producers,
        conditions: LocalConditions,
        speed: f32,
        modules: impl IntoIterator<Item = (ConstructableModuleId, u32)>,
    ) -> Self {
        let mut result = Self {
            made: BTreeMap::new(),
            used: BTreeMap::new(),
        };
        for (module, amount) in modules {
            let producer = match module {
                ConstructableModuleId::ProductionModule(id) => ProducerId::Module(id),
                ConstructableModuleId::PlanetBuilding(id) => ProducerId::Building(id),
                _ => continue,
            };
            let speed = speed * producers.speed_of(&producer, conditions) as f32 / 100.0;
            let recipes = producers.recipes_of(&producer).iter();
            let recipes: Vec<_> = recipes.filter_map(|x| data.item_recipes.get(x)).collect();
            // They take turns
            let duration = recipes.iter().map(|x| x.duration).sum::<u64>().max(1);
            let runs = amount as f32 * speed * MILLISECONDS_PER_MINUTE as f32 / duration as f32;

            let add = |rates: &mut BTreeMap<ItemId, f32>, elements: &[RecipeElement]| {
                for element in elements {
                    *rates.entry(element.item_id).or_default() += element.amount as f32 * runs;
                }
            };
            for recipe in recipes {
                add(&mut result.made, &recipe.output);
                add(&mut result.used, &recipe.input);
            }
        }
        result
    }

    pub fn iter_made(&self) -> impl Iterator<Item = (ItemId, f32)> {
        self.made.iter().map(|(item, amount)| (*item, *amount))
    }

    pub fn iter_used(&self) -> impl Iterator<Item = (ItemId, f32)> {
        self.used.iter().map(|(item, amount)| (*item, *amount))
    }

    pub fn made(&self, item: &ItemId) -> f32 {
        self.made.get(item).copied().unwrap_or(0.0)
    }

    pub fn used(&self, item: &ItemId) -> f32 {
        self.used.get(item).copied().unwrap_or(0.0)
    }

    /// How much has to be sold or bought in the end, starting with what's sold the most.
    /// Negative numbers have to be bought.
    pub fn balance(&self) -> Vec<(ItemId, f32)> {
        let mut result = self.made.clone();
        for (item, amount) in &self.used {
            *result.entry(*item).or_default() -= amount;
        }
        let mut result: Vec<_> = result.into_iter().filter(|(_, x)| x.abs() > 0.05).collect();
        result.sort_by(|(_, a), (_, b)| b.total_cmp(a));
        result
    }
}

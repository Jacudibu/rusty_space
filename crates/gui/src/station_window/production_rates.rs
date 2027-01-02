use common::constants::MILLISECONDS_PER_MINUTE;
use common::producers::{LocalConditions, Producers};
use game_data::{ConstructableModuleId, GameData, ItemId, ProducerId, RecipeElement};
use std::collections::BTreeMap;

/// How much of everything is produced and used up per minute, as long as nobody has to wait for anything.
/// Doesn't include whatever the workers do or want.
pub struct ProductionRates {
    made: BTreeMap<ItemId, f32>,
    used: BTreeMap<ItemId, f32>,
}

impl ProductionRates {
    /// The bonus is for everything inside the sector, in percent.
    pub fn new(
        data: &GameData,
        producers: &Producers,
        conditions: LocalConditions,
        bonus: u32,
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
            let speed = producers.speed_of(&producer, conditions) * (100 + bonus);
            let speed = speed as f32 / 10_000.0;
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

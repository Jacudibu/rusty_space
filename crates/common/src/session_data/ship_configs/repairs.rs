//! Repairs need the same materials as building a new ship, but always less of them, and less time.

use crate::constants::REPAIR_COST_PERCENTAGE;
use crate::session_data::ship_configs::ShipConfigurationComputedStats;
use crate::simulation_time::Milliseconds;
use game_data::{ItemId, RecipeElement};

const PERCENT: u64 = 100;

impl ShipConfigurationComputedStats {
    /// What it takes to restore this many hull points.
    #[must_use]
    pub fn repair_materials(&self, hull_points: u32) -> Vec<RecipeElement> {
        let materials = self.building_materials.iter().map(|x| {
            let for_everything = u64::from(x.amount) * REPAIR_COST_PERCENTAGE;
            let amount = for_everything * u64::from(hull_points);
            RecipeElement {
                item_id: x.item_id,
                amount: amount.div_ceil(PERCENT * self.max_hull()) as u32,
            }
        });
        materials.filter(|x| x.amount > 0).collect()
    }

    #[must_use]
    pub fn repair_time(&self, hull_points: u32) -> Milliseconds {
        let for_everything = self.build_time * REPAIR_COST_PERCENTAGE;
        for_everything * u64::from(hull_points) / (PERCENT * self.max_hull())
    }

    /// How many of the missing hull points can be restored with whatever is available.
    #[must_use]
    pub fn affordable_repairs(&self, missing: u32, available: impl Fn(ItemId) -> u32) -> u32 {
        let materials = self.building_materials.iter().filter(|x| x.amount > 0);
        let limits = materials.map(|x| {
            let available = u64::from(available(x.item_id)) * PERCENT * self.max_hull();
            available / (u64::from(x.amount) * REPAIR_COST_PERCENTAGE)
        });
        limits.min().unwrap_or(u64::MAX).min(missing.into()) as u32
    }

    fn max_hull(&self) -> u64 {
        self.hull_points.max(1).into()
    }
}

#[cfg(test)]
mod test {
    use crate::session_data::ShipConfigurationManifest;
    use crate::types::persistent_entity_id::PersistentFactionId;
    use bevy::prelude::World;
    use game_data::{GameData, RecipeElement};
    use std::path::Path;

    const GAME_DATA_DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/data");

    fn total(materials: &[RecipeElement]) -> u32 {
        materials.iter().map(|x| x.amount).sum()
    }

    #[test]
    fn repairs_are_cheaper_and_faster_than_a_new_ship() {
        let mut world = World::new();
        GameData::load(Path::new(GAME_DATA_DIRECTORY), &mut world).unwrap();
        let mut templates = ShipConfigurationManifest::default();
        let faction = PersistentFactionId::next();
        templates.add_starting_templates(faction, world.resource(), world.resource());

        let mut amount = 0;
        for (_, template) in templates.iter() {
            let stats = &template.latest().computed_stats;
            for missing in [1, stats.hull_points / 2, stats.hull_points - 1] {
                let materials = stats.repair_materials(missing);
                assert!(total(&materials) < total(&stats.building_materials));
                assert!(stats.repair_time(missing) < stats.build_time);

                // Exactly these materials are enough, but nobody works for free
                let available = |id| {
                    let element = materials.iter().find(|x| x.item_id == id);
                    element.map_or(0, |x| x.amount)
                };
                assert_eq!(missing, stats.affordable_repairs(missing, available));
                assert_eq!(0, stats.affordable_repairs(missing, |_| 0));
                assert_eq!(missing, stats.affordable_repairs(missing, |_| u32::MAX));
            }
            assert!(stats.repair_materials(0).is_empty());
            amount += 1;
        }
        assert!(amount > 0);
    }
}

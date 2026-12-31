use crate::Inventory;
use game_data::{ItemId, RecipeElement};
use rand::RngExt;
use std::collections::BTreeMap;

/// A random part of the cargo and of whatever a ship or a station was made of survives, up to half of each item.
///
/// The random numbers have to depend on nothing else than who it was, so all players end up with the same result.
pub fn choose_remains(
    inventory: &Inventory,
    materials: &[RecipeElement],
    mut rng: impl RngExt,
) -> Vec<(ItemId, u32)> {
    let cargo = inventory.inventory().iter().map(|(x, y)| (*x, y.current));
    let mut total_materials = BTreeMap::<_, u32>::new();
    for material in materials {
        let total = total_materials.entry(material.item_id).or_default();
        *total = total.saturating_add(material.amount);
    }

    let mut remains = BTreeMap::new();
    for items in [cargo.collect::<BTreeMap<_, _>>(), total_materials] {
        for (item, amount) in items {
            let survived = rng.random_range(0..=amount / 2);
            let total = remains.entry(item).or_insert(0_u32);
            *total = total.saturating_add(survived);
        }
    }
    remains.into_iter().filter(|(_, x)| *x > 0).collect()
}

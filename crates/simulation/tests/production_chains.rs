//! Whether it's really possible to get from raw resources to better station modules, without telling the ships what to do.

mod helpers;

use bevy::prelude::{App, Vec2, World};
use common::components::production_facility::ProductionFacility;
use common::session_data::ship_configs::{
    MOCK_CONSTRUCTION_SHIP_CONFIG_ID, MOCK_TRANSPORT_SHIP_CONFIG_ID,
};
use common::types::persistent_entity_id::PersistentFactionId;
use game_data::{
    ConstructableModuleId, GameData, ItemId, ItemManifest, ProducerId, ProductionModuleId,
    ProductionModuleManifest, RecipeId, RecipeManifest, Tier,
};
use helpers::*;
use persistence::data::{InventorySaveData, ShipBehaviorSaveData};
use rstest::rstest;
use std::collections::BTreeSet;
use std::f32::consts::TAU;
use std::path::Path;

/// A couple of production modules, and the raw resources they need.
struct Production {
    modules: Vec<(ProductionModuleId, RecipeId)>,
    raw_resources: Vec<ItemId>,
}

impl Production {
    /// All kinds of modules up to that tier.
    fn up_to(tier: Tier) -> Self {
        Self::new(|modules, _| {
            let modules = modules.iter().filter(|(_, x)| x.tier <= tier);
            modules.map(|(id, _)| *id).collect()
        })
    }

    /// Only the T2 modules that are needed to make these goods out of raw resources.
    fn chains_of(goods: &[ItemId]) -> Self {
        Self::new(|modules, recipes| {
            let mut result = BTreeSet::new();
            let mut needed = goods.to_vec();
            while let Some(item) = needed.pop() {
                for (id, module) in modules.iter().filter(|(_, x)| x.tier == Tier::T2) {
                    let recipe = &recipes[module.available_recipes[0]];
                    if recipe.output.iter().any(|x| x.item_id == item) && result.insert(*id) {
                        needed.extend(recipe.input.iter().map(|x| x.item_id));
                    }
                }
            }
            result
        })
    }

    fn new(
        choose: impl FnOnce(&ProductionModuleManifest, &RecipeManifest) -> BTreeSet<ProductionModuleId>,
    ) -> Self {
        let mut world = World::new();
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
        GameData::load(&data, &mut world).unwrap();
        let definitions = world.resource::<ProductionModuleManifest>();
        let recipes = world.resource::<RecipeManifest>();

        let modules = choose(definitions, recipes).into_iter();
        let modules: Vec<_> = modules
            .map(|id| (id, definitions[id].available_recipes[0]))
            .collect();

        let recipes: Vec<_> = modules.iter().map(|(_, x)| &recipes[x]).collect();
        let mut resources = BTreeSet::new();
        resources.extend(recipes.iter().flat_map(|x| &x.input).map(|x| x.item_id));
        for output in recipes.iter().flat_map(|x| &x.output) {
            resources.remove(&output.item_id);
        }
        // Otherwise, nobody would notice if a part of the chain is missing
        let items = world.resource::<ItemManifest>();
        for item in resources.iter().map(|x| &items[*x]) {
            assert!(item.is_ore || item.is_gas, "Nobody makes {}", item.name);
        }
        Self {
            modules,
            raw_resources: resources.into_iter().collect(),
        }
    }
}

/// There's a station for every single module, and none of them have anything in stock except for raw resources.
fn create_universe(production: Production, next_module: Option<ProductionModuleId>) -> App {
    let Production {
        modules,
        raw_resources,
    } = production;
    let mut universe = create_test_app();
    let faction = PersistentFactionId::next();
    universe
        .sectors
        .add(LEFT_SECTOR)
        .with_owner(faction)
        .with_energy_cells(1_000_000);

    // Nobody is going to refill them, so there has to be enough for everyone
    for i in 0..3 {
        universe
            .stations
            .add(left(i as f32 * 50.0, 100.0), format!("Mine {i}"), faction)
            .with_basic_modules()
            .with_sells(raw_resources.clone());
    }
    let step = TAU / modules.len() as f32;
    for (i, (module, recipe)) in modules.into_iter().enumerate() {
        let position = Vec2::from_angle(i as f32 * step) * 250.0;
        let name = format!("Factory {i}");
        let factory = universe
            .stations
            .add(left(position.x, position.y), name, faction)
            .with_basic_modules()
            .with_production(3, module, recipe);
        factory.inventory = Some(InventorySaveData::default());
    }
    if let Some(next_module) = next_module {
        let queue = vec![ConstructableModuleId::ProductionModule(next_module)];
        universe
            .stations
            .add(left(0.0, 0.0), "New Station", faction)
            .with_basic_modules()
            .with_construction_site(queue);
    }

    universe.add_ship(
        MOCK_CONSTRUCTION_SHIP_CONFIG_ID,
        left(0.0, 50.0),
        "Builder",
        ShipBehaviorSaveData::AutoConstruct,
    );
    for i in 0..20 {
        universe.add_ship(
            MOCK_TRANSPORT_SHIP_CONFIG_ID,
            left(i as f32 * 10.0, 50.0),
            &format!("Trader {i}"),
            ShipBehaviorSaveData::AutoTrade,
        );
    }
    universe.build()
}

#[rstest]
#[case::t0(Tier::T0, "refined_metals_production_module_t1")]
#[case::t1(Tier::T1, "refined_metals_production_module_t2")]
fn every_tier_builds_the_next_one(#[case] tier: Tier, #[case] next_module: &'static str) {
    let next_module = ProductionModuleId::from_name(next_module);
    let mut app = create_universe(Production::up_to(tier), Some(next_module));
    let station = find_by_name(&mut app, "New Station");
    run_until(&mut app, 20_000, "the new module", |app| {
        let facility = app.world().get::<ProductionFacility>(station);
        facility.is_some_and(|x| x.modules.contains_key(&ProducerId::from(next_module)))
    });
}

/// There's nothing to build with these yet, but the most expensive gates need most of them.
#[test]
fn t2_modules_make_everything_for_t3() {
    let goods = [
        "smart_plating_item",
        "superconductor_item",
        "battery_item",
        "fusion_core_item",
    ]
    .map(ItemId::from_name);
    let mut app = create_universe(Production::chains_of(&goods), None);
    run_until(&mut app, 20_000, "one of each", |app| {
        goods.iter().all(|x| total_stored(app, *x) > 0)
    });
}

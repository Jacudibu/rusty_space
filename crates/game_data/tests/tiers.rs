//! Nobody should ever get stuck in one tier of station modules, because of something that's only made in a better one.

use bevy::ecs::system::SystemState;
use bevy::prelude::World;
use game_data::{
    AMMUNITION_ITEM_ID, AsteroidManifest, Constructable, ConstructableModuleId,
    ConstructableModules, ENERGY_CELL_ITEM_ID, GameData, ItemId, ItemManifest,
    ProductionModuleData, RecipeData, RecyclingModuleData, ShipSize, ShipyardModuleManifest,
    StorageModuleManifest, Tier, TurretSet,
};
use rstest::rstest;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn load() -> World {
    let mut world = World::new();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
    GameData::load(&data, &mut world).unwrap();
    world
}

fn with_data(check: impl FnOnce(&GameData)) {
    let mut world = load();
    let mut state = SystemState::<GameData>::new(&mut world);
    check(&state.get(&world).unwrap());
}

/// Everything that ships are able to get without any stations.
fn raw_resources(asteroids: &AsteroidManifest, items: &ItemManifest) -> BTreeSet<ItemId> {
    let ores = asteroids.iter().map(|(_, x)| x.material);
    let gases = items.iter().filter(|(_, x)| x.is_gas).map(|(id, _)| *id);
    ores.chain(gases).collect()
}

/// What mines on planets dig up. Some of that doesn't exist anywhere else.
fn ores_on_planets(data: &GameData) -> impl Iterator<Item = ItemId> {
    let climates = data.planet_climates.iter();
    climates.flat_map(|(_, x)| x.guaranteed_ores.iter().chain(&x.possible_ores).copied())
}

/// Everything that players are able to get their hands on without any modules above the given tier. Nobody should need a
/// colony before they've got T2 modules.
fn available_goods(data: &GameData, tier: Option<Tier>) -> BTreeSet<ItemId> {
    let mut result = raw_resources(&data.asteroids, &data.items);
    if tier >= Some(Tier::T2) {
        result.extend(ores_on_planets(data));
    }
    let recipes: Vec<_> = (data.production_modules.iter())
        .filter(|(_, x)| Some(x.tier) <= tier)
        .flat_map(|(_, x)| recipes_of(x, data))
        .collect();
    loop {
        let amount = result.len();
        for recipe in &recipes {
            if recipe.input.iter().all(|x| result.contains(&x.item_id)) {
                result.extend(recipe.output.iter().map(|x| x.item_id));
            }
        }
        if result.len() == amount {
            return result;
        }
    }
}

fn recipes_of<'a>(
    module: &'a ProductionModuleData,
    data: &'a GameData,
) -> impl Iterator<Item = &'a RecipeData> {
    let recipes = module.available_recipes.iter();
    recipes.map(|x| &data.item_recipes[x])
}

#[rstest]
#[case::t0(Tier::T0, None)]
#[case::t1(Tier::T1, Some(Tier::T0))]
#[case::t2(Tier::T2, Some(Tier::T1))]
fn modules_are_made_of_goods_from_the_previous_tier(
    #[case] tier: Tier,
    #[case] previous: Option<Tier>,
) {
    let mut world = load();
    let mut state = SystemState::<(GameData, ConstructableModules)>::new(&mut world);
    let (data, modules) = state.get(&world).unwrap();
    let available = available_goods(&data, previous);
    let goods_of_same_tier = available_goods(&data, Some(tier));

    let modules_of_tier = modules.of_tier(tier);
    assert!(!modules_of_tier.is_empty());
    for (id, name) in modules_of_tier {
        // Weapon parts are only made in T1 modules, and nobody needs any turrets to build those
        let available = match id {
            ConstructableModuleId::DefenseModule(_) => &goods_of_same_tier,
            _ => &available,
        };
        for material in &modules.get(&id).unwrap().required_materials {
            let item = &data.items[material.item_id].name;
            assert!(available.contains(&material.item_id), "{name}: {item}");
        }
    }
}

/// There aren't any T3 modules yet, but the most expensive gates already need what they are going to be made of.
#[test]
fn t2_modules_make_everything_for_t3() {
    with_data(|data| {
        let t1 = available_goods(data, Some(Tier::T1));
        let t2 = available_goods(data, Some(Tier::T2));
        for name in [
            "smart_plating_item",
            "superconductor_item",
            "battery_item",
            "fusion_core_item",
        ] {
            let item = ItemId::from_name(name);
            assert!(!t1.contains(&item), "{name}");
            assert!(t2.contains(&item), "{name}");
        }
    });
}

/// Otherwise, they'd never do anything.
#[test]
fn all_modules_can_be_used() {
    with_data(|data| {
        for tier in Tier::ALL {
            let available = available_goods(data, Some(tier));
            for (_, module) in data.production_modules.iter().filter(|x| x.1.tier == tier) {
                for ingredient in recipes_of(module, data).flat_map(|x| &x.input) {
                    let is_available = available.contains(&ingredient.item_id);
                    assert!(is_available, "{}", module.name_with_tier());
                }
            }
        }
    });
}

/// Better goods lead to larger ships, but nobody needs them to get started.
#[test]
fn hulls_are_made_of_goods_that_fit_their_size() {
    with_data(|data| {
        for (_, hull) in data.ship_hulls.iter() {
            let tier = match hull.ship_size {
                ShipSize::S | ShipSize::M => Tier::T0,
                ShipSize::L => Tier::T1,
                ShipSize::XL => Tier::T2,
            };
            let available = available_goods(data, Some(tier));
            for material in &hull.required_materials {
                assert!(available.contains(&material.item_id), "{}", hull.name);
            }
        }
    });
}

/// Otherwise, players could design ships that nobody is ever able to build.
#[test]
fn all_ship_modules_can_be_built() {
    with_data(|data| {
        let available = available_goods(data, Some(Tier::T1));
        assert!(available.contains(&AMMUNITION_ITEM_ID));
        for (_, module) in data.ship_modules.iter() {
            let materials = module.sizes.values().flat_map(|x| &x.required_materials);
            for material in materials {
                assert!(available.contains(&material.item_id), "{}", module.name);
            }
        }
    });
}

/// Everything that's required to mine, trade and build, and at least something to defend it.
#[test]
fn simple_ship_modules_do_not_need_anything_above_t0() {
    with_data(|data| {
        let available = available_goods(data, Some(Tier::T0));
        let modules = data.ship_modules.iter().map(|(_, x)| x);
        let small: Vec<_> = modules
            .filter_map(|x| Some((&x.name, x.sizes.get(&ShipSize::S)?)))
            .filter(|(_, x)| (x.required_materials.iter()).all(|x| available.contains(&x.item_id)))
            .collect();
        for name in [
            "Armor Plating",
            "Cargo Bay",
            "Construction Tool",
            "Gas Collector",
            "Gas Tank",
            "Mining Laser",
            "Ore Bay",
            "Pea Shooter",
            "Tractor Beam",
        ] {
            assert!(small.iter().any(|x| x.0 == name), "{name}");
        }
    });
}

/// They wouldn't be worth it otherwise. Energy cells don't count, because better modules are the ones that need them.
#[test]
fn better_modules_are_faster_and_waste_less() {
    with_data(|data| {
        let modules = &data.production_modules;
        for (_, worse) in modules.iter() {
            for (_, better) in modules.iter() {
                if worse.name != better.name || worse.tier >= better.tier {
                    continue;
                }
                assert_eq!(worse.requires_star, better.requires_star);
                let recipes = recipes_of(worse, data).zip(recipes_of(better, data));
                for (worse, better) in recipes {
                    let name = &better.name;
                    assert!(output_of(worse).0 == output_of(better).0, "{name}");
                    assert!(better.duration < worse.duration, "{name}");
                    assert!(yields(worse) < yields(better), "{name}");
                }
            }
        }

        let shipyards: &ShipyardModuleManifest = &data.shipyard_modules;
        let speeds = shipyards.iter().map(|(_, x)| (x.tier, x.build_speed));
        assert_gets_better(speeds.collect());
        let storages: &StorageModuleManifest = &data.storage_modules;
        let capacities = storages.iter().map(|(_, x)| (x.tier, x.capacity));
        assert_gets_better(capacities.collect());
        let docks = data.docking_modules.iter();
        assert_gets_better(docks.map(|(_, x)| (x.tier, x.ship_capacity)).collect());
    });
}

/// Otherwise, nobody would build a ship to defend something.
#[test]
fn turrets_are_as_expensive_as_the_weapons_of_ships() {
    let mut world = load();
    let mut state = SystemState::<(GameData, ConstructableModules)>::new(&mut world);
    let (data, modules) = state.get(&world).unwrap();
    let of_modules = data.defense_modules.iter();
    let of_modules = of_modules.map(|(id, _)| ConstructableModuleId::DefenseModule(*id));
    let buildings = data.planet_buildings.iter();
    let buildings = buildings.map(|(id, _)| ConstructableModuleId::PlanetBuilding(*id));

    let mut amount = 0;
    for id in of_modules.chain(buildings) {
        let Some(turrets) = modules.turrets_of(&id) else {
            continue;
        };
        amount += 1;
        let mut weapons = BTreeMap::<ItemId, u32>::new();
        for (size, amount) in turrets.amounts() {
            for x in &data.ship_modules[turrets.weapon].sizes[&size].required_materials {
                *weapons.entry(x.item_id).or_default() += x.amount * amount;
            }
        }
        let costs = modules.required_materials([id], None);
        for (item, amount) in weapons {
            assert!(costs[&item] >= amount, "{}", modules.name(&id));
        }
    }
    // Three kinds of weapons, in two tiers and on planets
    assert_eq!(9, amount);
}

#[test]
fn better_defense_modules_do_more_damage() {
    with_data(|data| {
        for (_, worse) in data.defense_modules.iter() {
            for (_, better) in data.defense_modules.iter() {
                if worse.name == better.name && worse.tier < better.tier {
                    let damage = |x: TurretSet| x.damage_per_minute(&data.ship_modules);
                    assert!(damage(worse.turrets) < damage(better.turrets));
                }
            }
        }
    });
}

#[test]
fn better_recycling_modules_are_faster_and_need_less_energy() {
    with_data(|data| {
        let modules = || data.recycling_modules.iter().map(|(_, x)| x);
        assert_eq!(2, modules().count());
        for worse in modules() {
            for better in modules().filter(|x| x.tier > worse.tier) {
                let speed = |x: &RecyclingModuleData| x.items as f32 / x.duration as f32;
                let costs = |x: &RecyclingModuleData| x.energy_cells as f32 / x.items as f32;
                assert!(speed(worse) < speed(better));
                assert!(costs(better) < costs(worse));
            }
        }
    });
}

fn output_of(recipe: &RecipeData) -> (ItemId, u32) {
    let [output] = recipe.output.as_slice() else {
        panic!("There's more than one result: {}", recipe.name);
    };
    (output.item_id, output.amount)
}

/// How much comes out of a single unit of ingredients. Sunlight is free, so solar panels count as if they had one.
fn yields(recipe: &RecipeData) -> f32 {
    let ingredients = recipe.input.iter();
    let ingredients = ingredients.filter(|x| x.item_id != ENERGY_CELL_ITEM_ID);
    let ingredients: u32 = ingredients.map(|x| x.amount).sum();
    output_of(recipe).1 as f32 / ingredients.max(1) as f32
}

fn assert_gets_better(mut values: Vec<(Tier, u32)>) {
    values.sort();
    assert_eq!(
        Tier::ALL.to_vec(),
        values.iter().map(|x| x.0).collect::<Vec<_>>()
    );
    assert!(values.is_sorted_by(|a, b| a.1 < b.1), "{values:?}");
}

/// T0 only needs miners, everything above it also needs a steady supply of energy cells. A few goods that nobody can make in
/// T0 modules are the only exception.
#[test]
fn only_better_modules_need_energy_cells() {
    let exceptions = ["tool_item", "lab_supplies_item", "ammunition_item"].map(ItemId::from_name);
    with_data(|data| {
        for (_, module) in data.production_modules.iter() {
            for recipe in recipes_of(module, data).filter(|x| !x.input.is_empty()) {
                let mut ingredients = recipe.input.iter().map(|x| x.item_id);
                let needs_energy = ingredients.any(|x| x == ENERGY_CELL_ITEM_ID);
                let is_exception = exceptions.contains(&output_of(recipe).0);
                let expected = module.tier > Tier::T0 && !is_exception;
                assert_eq!(expected, needs_energy, "{}", recipe.name);
            }
        }
    });
}

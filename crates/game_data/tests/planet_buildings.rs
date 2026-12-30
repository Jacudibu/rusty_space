//! What can be built on which planet, how much that costs, and whether it's worth it.

use bevy::ecs::system::SystemState;
use bevy::prelude::World;
use game_data::{
    BuildingCosts, COLD_CLIMATE_ID, COPPER_ORE_ITEM_ID, ConstructableModuleId,
    ConstructableModules, ENERGY_CELL_ITEM_ID, GameData, HOT_CLIMATE_ID, IRON_ORE_ITEM_ID, ItemId,
    MOLTEN_CLIMATE_ID, PlanetBuildingError, PlanetBuildingId, PlanetClimateId, RecipeData,
    SPACEPORT_ID, TEMPERATE_CLIMATE_ID,
};
use rstest::rstest;
use std::collections::BTreeMap;
use std::path::Path;

fn with_data(check: impl FnOnce(&GameData, &ConstructableModules)) {
    let mut world = World::new();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
    GameData::load(&data, &mut world).unwrap();
    let mut state = SystemState::<(GameData, ConstructableModules)>::new(&mut world);
    let (data, modules) = state.get(&world).unwrap();
    check(&data, &modules);
}

const PUMP: PlanetBuildingId = PlanetBuildingId::from_name("pump");
const STORAGE: PlanetBuildingId = PlanetBuildingId::from_name("storage");
const IRON_MINE: PlanetBuildingId = PlanetBuildingId::from_name("iron_ore_mine");

#[rstest]
#[case::everywhere(STORAGE, COLD_CLIMATE_ID, Ok(()))]
#[case::oceans(PUMP, TEMPERATE_CLIMATE_ID, Ok(()))]
#[case::no_oceans(PUMP, HOT_CLIMATE_ID, Err(PlanetBuildingError::WrongClimate))]
#[case::mine(IRON_MINE, HOT_CLIMATE_ID, Ok(()))]
#[case::no_ore(
    PlanetBuildingId::from_name("copper_ore_mine"),
    HOT_CLIMATE_ID,
    Err(PlanetBuildingError::MissingOre)
)]
fn some_buildings_only_work_on_some_planets(
    #[case] building: PlanetBuildingId,
    #[case] climate: PlanetClimateId,
    #[case] expected: Result<(), PlanetBuildingError>,
) {
    with_data(|data, _| {
        let building = &data.planet_buildings[building];
        assert_eq!(expected, building.check(&climate, &[IRON_ORE_ITEM_ID]));
    });
}

fn materials(expected: &[(&str, u32)]) -> BTreeMap<ItemId, u32> {
    let expected = expected.iter();
    let expected = expected.map(|(name, x)| (ItemId::from_name(&format!("{name}_item")), *x));
    expected.collect()
}

#[rstest]
#[case::first(STORAGE, TEMPERATE_CLIMATE_ID, 0, &[("steel_beam", 40), ("panel", 20)])]
#[case::second(STORAGE, TEMPERATE_CLIMATE_ID, 1, &[("steel_beam", 44), ("panel", 22)])]
#[case::many(STORAGE, TEMPERATE_CLIMATE_ID, 15, &[("steel_beam", 100), ("panel", 50)])]
#[case::cold(STORAGE, COLD_CLIMATE_ID, 1, &[("steel_beam", 44), ("panel", 22), ("composite", 11)])]
#[case::molten(STORAGE, MOLTEN_CLIMATE_ID, 0, &[("steel_beam", 40), ("panel", 20), ("superalloy", 10)])]
#[case::spaceports_are_the_same_everywhere(
    SPACEPORT_ID, COLD_CLIMATE_ID, 0, &[("superalloy", 80), ("composite", 30), ("control_unit", 20)]
)]
fn costs_depend_on_the_planet(
    #[case] building: PlanetBuildingId,
    #[case] climate: PlanetClimateId,
    #[case] existing_buildings: u32,
    #[case] expected: &[(&str, u32)],
) {
    with_data(|_, modules| {
        let costs = BuildingCosts {
            climate,
            existing_buildings,
        };
        let building = ConstructableModuleId::PlanetBuilding(building);
        assert_eq!(
            materials(expected),
            modules.required_materials([building], Some(costs))
        );
    });
}

#[test]
fn everything_in_the_queue_makes_the_next_one_more_expensive() {
    with_data(|_, modules| {
        let costs = BuildingCosts {
            climate: TEMPERATE_CLIMATE_ID,
            existing_buildings: 1,
        };
        let queue = [ConstructableModuleId::PlanetBuilding(STORAGE); 2];
        assert_eq!(
            materials(&[("steel_beam", 44 + 48), ("panel", 22 + 24)]),
            modules.required_materials(queue, Some(costs))
        );
    });
}

#[test]
fn mines_are_faster_on_molten_planets_except_for_lithium() {
    with_data(|data, _| {
        let speed = |climate: PlanetClimateId, ore: ItemId| {
            data.planet_climates[climate].mining_speed_for(&ore)
        };
        let lithium = ItemId::from_name("lithium_item");
        assert_eq!(200, speed(MOLTEN_CLIMATE_ID, COPPER_ORE_ITEM_ID));
        assert_eq!(50, speed(MOLTEN_CLIMATE_ID, lithium));
        assert_eq!(100, speed(HOT_CLIMATE_ID, lithium));
    });
}

/// Every climate has something that's worth the trip.
#[test]
fn forges_and_cold_fabs_waste_less_than_any_station() {
    with_data(|data, _| {
        let buildings = data.planet_buildings.iter().map(|(_, x)| x);
        let special = buildings.filter(|x| x.name.contains("Forge") || x.name.contains("Cold Fab"));
        let special: Vec<_> = special.collect();
        assert_eq!(5, special.len());

        for building in special {
            let recipe = &data.item_recipes[*building.kind.recipe().unwrap()];
            let (item, _) = output_of(recipe);
            let modules = data.production_modules.iter();
            let recipes = modules.flat_map(|(_, x)| &x.available_recipes);
            let recipes = recipes.map(|x| &data.item_recipes[*x]);
            let same_item: Vec<_> = recipes.filter(|x| output_of(x).0 == item).collect();
            assert!(!same_item.is_empty());
            for other in same_item {
                assert!(yields(other) < yields(recipe), "{}", building.name);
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

fn yields(recipe: &RecipeData) -> f32 {
    let ingredients = recipe.input.iter();
    let ingredients = ingredients.filter(|x| x.item_id != ENERGY_CELL_ITEM_ID);
    let ingredients: u32 = ingredients.map(|x| x.amount).sum();
    output_of(recipe).1 as f32 / ingredients.max(1) as f32
}

/// Power plants need to be able to start on their own, otherwise colonies could get stuck.
#[test]
fn only_power_plants_work_without_energy_cells() {
    with_data(|data, _| {
        for (_, building) in data.planet_buildings.iter() {
            let Some(recipe) = building.kind.recipe() else {
                continue;
            };
            let recipe = &data.item_recipes[*recipe];
            let is_power_plant = output_of(recipe).0 == ENERGY_CELL_ITEM_ID;
            let mut ingredients = recipe.input.iter();
            let needs_energy = ingredients.any(|x| x.item_id == ENERGY_CELL_ITEM_ID);
            assert_eq!(!is_power_plant, needs_energy, "{}", building.name);
        }
    });
}

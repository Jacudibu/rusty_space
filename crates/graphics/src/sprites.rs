use crate::simulation_transform::SimulatedPlacement;
use crate::sprite_handles::ICON_SIZE;
use crate::{SpriteHandles, z_layers};
use bevy::asset::Handle;
use bevy::color::Color;
use bevy::image::Image;
use bevy::math::{Vec2, Vec3};
use bevy::prelude::{
    Added, Commands, Entity, Has, Name, Or, Query, RemovedComponents, Res, Sprite, Transform,
    Visibility, With,
};
use bevy::sprite::Anchor;
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    ClosedGate, ConstructionSite, IsDocked, Sector, SelectableEntity, Station,
};
use common::constants;
use common::session_data::ShipConfigurationManifest;
use common::stock_planner::StockPlanner;
use economy::{SellOrders, StockUsage, TradeOrder};
use game_data::{AsteroidManifest, ItemManifest};

/// Nobody should fly there by accident, but it still has to be visible.
const CLOSED_GATE_COLOR: Color = Color::srgb(0.45, 0.45, 0.45);

/// The only things without an entry in here are construction sites, as nobody is able to select them.
fn z_layer(entity: &SelectableEntity) -> f32 {
    match entity {
        SelectableEntity::Asteroid(_) => z_layers::ASTEROID,
        SelectableEntity::Gate => z_layers::GATE,
        SelectableEntity::Generator => z_layers::GENERATOR,
        SelectableEntity::Celestial | SelectableEntity::Star => z_layers::PLANET_AND_STARS,
        SelectableEntity::Ship(_) => z_layers::SHIP,
        SelectableEntity::Station => z_layers::STATION,
    }
}

/// Takes care of everything apart from [planets and stars](crate::celestials).
#[allow(clippy::type_complexity)]
pub fn add_sprites_to_selectable_entities(
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    asteroids: Res<AsteroidManifest>,
    items: Res<ItemManifest>,
    ship_configurations: Res<ShipConfigurationManifest>,
    new_entities: Query<
        (
            Entity,
            &SelectableEntity,
            SimulatedPlacement,
            Has<ClosedGate>,
        ),
        Added<SelectableEntity>,
    >,
    sectors: Query<&Sector>,
) {
    for (entity, selectable, placement, is_closed) in &new_entities {
        let Some(sprite) = sprites.get(selectable, &ship_configurations) else {
            continue;
        };
        let Some(transforms) = placement.create_transforms(&sectors, z_layer(selectable)) else {
            continue;
        };
        let color = match selectable {
            SelectableEntity::Asteroid(id) => items[asteroids[id].material].color,
            SelectableEntity::Generator => constants::NEUTRAL_COLOR,
            SelectableEntity::Gate if is_closed => CLOSED_GATE_COLOR,
            _ => Color::WHITE,
        };

        commands
            .entity(entity)
            .insert((sprite.create_sprite(color), transforms));
    }
}

pub fn light_up_opened_gates(
    mut sprites: Query<&mut Sprite>,
    mut opened_gates: RemovedComponents<ClosedGate>,
) {
    for entity in opened_gates.read() {
        if let Ok(mut sprite) = sprites.get_mut(entity) {
            sprite.color = Color::WHITE;
        }
    }
}

fn create_icon(image: &Handle<Image>, color: Color) -> Sprite {
    Sprite {
        image: image.clone(),
        color,
        custom_size: Some(ICON_SIZE),
        ..Default::default()
    }
}

pub fn add_sprites_to_construction_sites(
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    new_sites: Query<(Entity, SimulatedPlacement), Added<ConstructionSite>>,
    sectors: Query<&Sector>,
) {
    for (entity, placement) in &new_sites {
        let Some(transforms) = placement.create_transforms(&sectors, z_layers::BUILD_SITE) else {
            continue;
        };
        commands.entity(entity).insert((
            create_icon(&sprites.construction_site, Color::WHITE),
            // The station itself should still be visible
            Anchor(Vec2::splat(-0.7)),
            transforms,
        ));
    }
}

/// Stations display whatever they are selling, or what they are going to sell once everything has been built.
#[allow(clippy::type_complexity)]
pub fn add_icons_to_stations(
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    stock_planner: StockPlanner,
    construction_sites: Query<&ConstructionSite>,
    new_stations: Query<
        (
            Entity,
            &Name,
            &Station,
            Option<&SellOrders>,
            Option<&ProductionFacility>,
            Option<&Shipyard>,
        ),
        Added<Station>,
    >,
) {
    for (entity, name, station, sell_orders, production, shipyard) in &new_stations {
        let sold_item = sell_orders
            .and_then(|x| x.orders().keys().min().copied())
            .or_else(|| {
                let planned_modules = station
                    .construction_site
                    .and_then(|x| construction_sites.get(x.into()).ok())
                    .map_or(&[][..], |x| &x.build_order)
                    .iter()
                    .map(|x| x.module);
                stock_planner
                    .create_plan(production, shipyard, None, planned_modules)
                    .items()
                    .find(|(_, usage)| matches!(usage, StockUsage::Sell | StockUsage::SellSurplus))
                    .map(|(item, _)| item)
            });

        let (icon, color) = match sold_item {
            Some(item) => (&sprites.items[&item], stock_planner.items[item].color),
            None if shipyard.is_some() => (&sprites.icon_ship, Color::WHITE),
            None => (&sprites.icon_unknown, Color::WHITE),
        };

        // TODO: Players should be able to change this icon, so it needs to become a part of the simulation and its save files
        commands.entity(entity).with_child((
            Name::new(format!("{name} (Icon)")),
            create_icon(icon, color),
            Transform::from_translation(Vec3::new(0.0, 0.0, z_layers::STATION_ICON)),
        ));
    }
}

#[allow(clippy::type_complexity)]
pub fn hide_docked_ships(
    mut visibilities: Query<&mut Visibility>,
    new_docked_ships: Query<Entity, (With<IsDocked>, Or<(Added<Sprite>, Added<IsDocked>)>)>,
    mut undocked_ships: RemovedComponents<IsDocked>,
) {
    for entity in undocked_ships.read() {
        if let Ok(mut visibility) = visibilities.get_mut(entity) {
            *visibility = Visibility::Inherited;
        }
    }

    // Ships might leave and dock again within the same frame, so this needs to happen last.
    for entity in &new_docked_ships {
        if let Ok(mut visibility) = visibilities.get_mut(entity) {
            *visibility = Visibility::Hidden;
        }
    }
}

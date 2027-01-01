use crate::{SpriteHandles, z_layers};
use bevy::color::Color;
use bevy::math::Vec2;
use bevy::platform::collections::HashSet;
use bevy::prelude::{
    Added, Changed, Children, Commands, Component, Entity, MessageReader, Name, Or, Query,
    RemovedComponents, Res, Sprite, Transform, With, Without,
};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    ConstructionSite, HasColony, IconImage, OnPlanet, Station, StationExtensions, StationIcon,
};
use common::events::StationModulesChangedEvent;
use common::stock_planner::StockPlanner;
use common::types::module_counts::ModuleCounts;
use economy::{SellOrders, TradeOrder};
use game_data::ENERGY_CELL_ITEM_ID;

/// Part of the icon on top of a station.
#[derive(Component)]
pub struct StationIconSprite;

/// The icons of a colony are part of its planet, so they don't disappear on their own once the colony has been destroyed.
pub fn remove_icons_of_destroyed_colonies(
    mut commands: Commands,
    mut without_colony: RemovedComponents<HasColony>,
    planets: Query<&Children, Without<HasColony>>,
    icons: Query<(), With<StationIconSprite>>,
) {
    for planet in without_colony.read() {
        let children = planets.get(planet).into_iter().flatten();
        for child in children.filter(|x| icons.contains(**x)) {
            commands.entity(*child).despawn();
        }
    }
}

/// Draws the icons again whenever somebody has changed them. Colonies have theirs on top of their planet, as soon as
/// there's a spaceport.
///
/// If the owner hasn't chosen anything, stations display whatever they are selling, or what they are going to sell once
/// everything has been built. That might be something else as soon as their modules change.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_station_icons(
    mut commands: Commands,
    sprites: Res<SpriteHandles>,
    stock_planner: StockPlanner,
    construction_sites: Query<&ConstructionSite>,
    mut changed_modules: MessageReader<StationModulesChangedEvent>,
    changed_stations: Query<Entity, Or<(Added<Station>, Changed<Station>, Changed<StationIcon>)>>,
    stations: Query<(
        &Name,
        &Station,
        &StationIcon,
        Option<&SellOrders>,
        &StationExtensions,
        Option<&ProductionFacility>,
        Option<&Shipyard>,
        Option<&OnPlanet>,
    )>,
    children: Query<&Children>,
    old_sprites: Query<(), With<StationIconSprite>>,
) {
    let changed_modules = changed_modules.read().map(|x| x.station.into());
    let changed: HashSet<Entity> = changed_modules.chain(&changed_stations).collect();

    for entity in changed {
        let Ok((name, station, icon, sell_orders, extensions, production, shipyard, on_planet)) =
            stations.get(entity)
        else {
            continue;
        };
        let parent = on_planet.map_or(entity, |x| x.planet().into());
        for child in children.iter_descendants(parent) {
            if old_sprites.contains(child) {
                commands.entity(child).despawn();
            }
        }
        if on_planet.is_some() && !extensions.has_spaceport() {
            continue;
        }

        let main_image = icon.main_image.unwrap_or_else(|| {
            let sold_items = sell_orders.into_iter().flat_map(|x| x.orders().keys());
            // Most colonies sell some energy cells, so everything else says more about them
            let sold_item = sold_items
                .filter(|x| on_planet.is_none() || **x != ENERGY_CELL_ITEM_ID)
                .min();
            sold_item.map_or_else(
                || {
                    let site = station.construction_site;
                    let site = site.and_then(|x| construction_sites.get(x.into()).ok());
                    let planned = site.into_iter().flat_map(|x| &x.build_order);
                    let built = ModuleCounts::new(extensions, production, shipyard);
                    let built: Vec<_> = built.iter().map(|(module, _)| module).collect();
                    stock_planner.choose_icon(planned.map(|x| x.module).chain(built))
                },
                |item| IconImage::Item(*item),
            )
        });
        let main_icon = (main_image, icon.main_position, StationIcon::MAIN_SIZE);
        let sub_icons = icon.sub_icons.iter();
        let sub_icons = sub_icons.map(|x| (x.image, x.position, x.size));

        for (index, (image, position, size)) in [main_icon].into_iter().chain(sub_icons).enumerate()
        {
            let color = match image {
                IconImage::Item(id) => stock_planner.items[id].color,
                IconImage::Picture(_) | IconImage::Sign(_) | IconImage::ShipModule(_) => {
                    Color::WHITE
                }
            };
            let layer = z_layers::STATION_ICON + index as f32 * z_layers::DISTANCE_BETWEEN_ICONS;
            commands.entity(parent).with_child((
                Name::new(format!("{name} (Icon)")),
                StationIconSprite,
                Sprite {
                    image: sprites.get_icon_image(&image).clone(),
                    color,
                    custom_size: Some(Vec2::splat(size)),
                    ..Default::default()
                },
                Transform::from_translation(position.extend(layer)),
            ));
        }
    }
}

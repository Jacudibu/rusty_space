use crate::{SpriteHandles, z_layers};
use bevy::color::Color;
use bevy::math::Vec2;
use bevy::platform::collections::HashSet;
use bevy::prelude::{
    Added, Changed, Children, Commands, Component, Entity, MessageReader, Name, Or, Query, Res,
    Sprite, Transform, With, Without,
};
use common::components::production_facility::ProductionFacility;
use common::components::shipyard::Shipyard;
use common::components::{
    ConstructionSite, IconImage, OnPlanet, Station, StationExtensions, StationIcon,
};
use common::events::StationModulesChangedEvent;
use common::stock_planner::StockPlanner;
use common::types::module_counts::ModuleCounts;
use economy::{SellOrders, TradeOrder};

/// Part of the icon on top of a station.
#[derive(Component)]
pub struct StationIconSprite;

/// Draws the icons again whenever somebody has changed them.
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
    stations: Query<
        (
            &Name,
            &Station,
            &StationIcon,
            Option<&SellOrders>,
            &StationExtensions,
            Option<&ProductionFacility>,
            Option<&Shipyard>,
            Option<&Children>,
        ),
        // Players look at the planet instead
        Without<OnPlanet>,
    >,
    old_sprites: Query<(), With<StationIconSprite>>,
) {
    let changed_modules = changed_modules.read().map(|x| x.station.into());
    let changed: HashSet<Entity> = changed_modules.chain(&changed_stations).collect();

    for entity in changed {
        let Ok((name, station, icon, sell_orders, extensions, production, shipyard, children)) =
            stations.get(entity)
        else {
            continue;
        };
        for child in children.into_iter().flatten() {
            if old_sprites.contains(*child) {
                commands.entity(*child).despawn();
            }
        }

        let main_image = icon.main_image.unwrap_or_else(|| {
            let sold_item = sell_orders.and_then(|x| x.orders().keys().min());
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
                IconImage::Picture(_) | IconImage::Sign(_) => Color::WHITE,
            };
            let layer = z_layers::STATION_ICON + index as f32 * z_layers::DISTANCE_BETWEEN_ICONS;
            commands.entity(entity).with_child((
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

use crate::simulation_transform::SimulatedPlacement;
use crate::sprite_handles::ICON_SIZE;
use crate::{SpriteHandles, z_layers};
use bevy::asset::Handle;
use bevy::color::Color;
use bevy::image::Image;
use bevy::math::Vec2;
use bevy::prelude::{
    Added, Commands, Entity, Has, Or, Query, RemovedComponents, Res, Sprite, Visibility, With,
    Without,
};
use bevy::sprite::Anchor;
use common::components::{
    ClosedGate, ConstructionSite, FoundingDeadline, IsDocked, OnPlanet, Sector, SelectableEntity,
    Ship,
};
use common::constants;
use common::session_data::ShipConfigurationManifest;
use common::types::persistent_entity_id::ComponentWithPersistentId;
use game_data::{AsteroidManifest, ItemManifest};

/// Nobody should fly there by accident, but it still has to be visible.
const CLOSED_GATE_COLOR: Color = Color::srgb(0.45, 0.45, 0.45);

/// The only things without an entry in here are construction sites, as nobody is able to select them.
fn z_layer(entity: &SelectableEntity, ship: Option<&Ship>) -> f32 {
    match entity {
        SelectableEntity::Asteroid(_) => z_layers::ASTEROID,
        SelectableEntity::CargoCrate => z_layers::CARGO_CRATE,
        SelectableEntity::Gate | SelectableEntity::EvilGate => z_layers::GATE,
        SelectableEntity::Generator => z_layers::GENERATOR,
        SelectableEntity::Celestial | SelectableEntity::Star => z_layers::PLANET_AND_STARS,
        SelectableEntity::Ship(_) => ship.map_or(z_layers::SHIP, |x| z_layers::of_ship(x.id())),
        SelectableEntity::Station => z_layers::STATION,
        SelectableEntity::Wreck(_) => z_layers::WRECK,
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
            Option<&Ship>,
        ),
        Added<SelectableEntity>,
    >,
    sectors: Query<&Sector>,
) {
    for (entity, selectable, placement, is_closed, ship) in &new_entities {
        let Some(sprite) = sprites.get(selectable, &ship_configurations) else {
            continue;
        };
        let Some(transforms) = placement.create_transforms(&sectors, z_layer(selectable, ship))
        else {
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
    new_sites: Query<
        (Entity, SimulatedPlacement),
        (Added<ConstructionSite>, Without<FoundingDeadline>),
    >,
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

/// There's nothing to see apart from the planet itself, but others need to know where they are.
#[allow(clippy::type_complexity)]
pub fn add_transforms_to_colonies(
    mut commands: Commands,
    new_colonies: Query<
        (Entity, SimulatedPlacement),
        Or<(Added<OnPlanet>, Added<FoundingDeadline>)>,
    >,
    sectors: Query<&Sector>,
) {
    for (entity, placement) in &new_colonies {
        if let Some(transforms) = placement.create_transforms(&sectors, z_layers::STATION) {
            commands.entity(entity).insert(transforms);
        }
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

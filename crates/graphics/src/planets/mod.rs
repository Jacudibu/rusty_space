//! Planets are the only things that aren't sprites. A shader draws them as pixel art instead, so all of them look
//! different, spin around their axis, and are lit by the star of their sector.

mod appearance;
mod material;

pub use material::PlanetMaterial;

use crate::planets::appearance::{PlanetProperties, StarProperties};
use crate::simulation_transform::SimulatedPlacement;
use crate::svg::Svg;
use crate::{highlighted_corners, z_layers};
use bevy::app::{App, Plugin, Startup, Update};
use bevy::asset::{Assets, Handle, embedded_asset};
use bevy::image::Image;
use bevy::math::Vec2;
use bevy::mesh::{Mesh, Mesh2d};
use bevy::prelude::{
    Added, ChildOf, Commands, Component, Entity, Has, Name, Or, Query, Rectangle,
    RemovedComponents, Res, ResMut, Resource, Sprite, Transform, With,
};
use bevy::sprite_render::{Material2dPlugin, MeshMaterial2d};
use common::components::celestials::{Celestial, GasGiant, Planet, Star};
use common::components::{Sector, SectorContents, SelectableEntity};
use common::types::sector_position::SectorPosition;
use player_input::EntityIsSelected;

pub struct PlanetPlugin;
impl Plugin for PlanetPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "planet.wesl");
        app.add_plugins(Material2dPlugin::<PlanetMaterial>::default());
        app.add_systems(Startup, create_assets);
        app.add_systems(Update, (draw_new_planets, highlight_selected_planets));
    }
}

/// Everything that only depends on the size, so planets are able to share it.
#[derive(Resource)]
struct PlanetAssets {
    planet: SharedAssets,
    gas_giant: SharedAssets,
}

struct SharedAssets {
    /// Large enough for the planet and its rings.
    mesh: Handle<Mesh>,
    corners: Sprite,
}

impl PlanetAssets {
    fn get(&self, is_gas_giant: bool) -> &SharedAssets {
        if is_gas_giant {
            &self.gas_giant
        } else {
            &self.planet
        }
    }
}

/// The highlighted corners around the planet this is a child of. Only exists as long as it is selected.
#[derive(Component)]
struct SelectedPlanetCorners;

fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut create = |kind: SelectableEntity| {
        let size = Vec2::splat(2.0 * kind.radius());
        SharedAssets {
            mesh: meshes.add(Rectangle::from_size(appearance::EXTENT * size)),
            corners: Sprite {
                image: images.add(highlighted_corners::generate(&Svg::empty(size))),
                custom_size: Some(size + 2.0 * highlighted_corners::BORDER),
                ..Default::default()
            },
        }
    };
    commands.insert_resource(PlanetAssets {
        planet: create(SelectableEntity::Planet),
        gas_giant: create(SelectableEntity::GasGiant),
    });
}

#[allow(clippy::type_complexity)]
fn draw_new_planets(
    mut commands: Commands,
    assets: Res<PlanetAssets>,
    mut materials: ResMut<Assets<PlanetMaterial>>,
    new_planets: Query<
        (
            Entity,
            &Celestial,
            &SectorPosition,
            SimulatedPlacement,
            Has<GasGiant>,
        ),
        Or<(Added<Planet>, Added<GasGiant>)>,
    >,
    sectors: Query<(&Sector, &SectorContents<Celestial>)>,
    all_sectors: Query<&Sector>,
    stars: Query<(&Celestial, &SectorPosition), With<Star>>,
) {
    for (entity, celestial, position, placement, is_gas_giant) in &new_planets {
        let Some(transforms) =
            placement.create_transforms(&all_sectors, z_layers::PLANET_AND_STARS)
        else {
            continue;
        };

        // Everything orbits around the heaviest star, so it's the only one that never moves.
        let star = sectors
            .get(position.sector.into())
            .ok()
            .and_then(|(sector, celestials)| {
                let (star, star_position) = celestials
                    .iter()
                    .filter_map(|x| stars.get(x.into()).ok())
                    .max_by(|(a, _), (b, _)| {
                        a.mass
                            .as_stellar_mass()
                            .total_cmp(&b.mass.as_stellar_mass())
                    })?;
                Some(StarProperties {
                    mass: star.mass,
                    position: sector.world_pos + star_position.local_position,
                    distance_to_planet: position
                        .local_position
                        .distance(star_position.local_position),
                })
            });

        let properties = PlanetProperties {
            seed: celestial.id.as_u32(),
            is_gas_giant,
            mass: celestial.mass,
            star,
        };
        commands.entity(entity).insert((
            Mesh2d(assets.get(is_gas_giant).mesh.clone()),
            MeshMaterial2d(materials.add(PlanetMaterial {
                planet: properties.appearance(),
            })),
            transforms,
        ));
    }
}

/// Planets don't have a sprite that could be swapped with a highlighted one.
#[allow(clippy::type_complexity)]
fn highlight_selected_planets(
    mut commands: Commands,
    assets: Res<PlanetAssets>,
    new_selections: Query<
        (Entity, Has<GasGiant>),
        (Added<EntityIsSelected>, Or<(With<Planet>, With<GasGiant>)>),
    >,
    mut removed_selections: RemovedComponents<EntityIsSelected>,
    corners: Query<(Entity, &ChildOf), With<SelectedPlanetCorners>>,
) {
    for planet in removed_selections.read() {
        for (entity, _) in corners.iter().filter(|(_, parent)| parent.0 == planet) {
            commands.entity(entity).despawn();
        }
    }

    for (planet, is_gas_giant) in &new_selections {
        commands.entity(planet).with_child((
            Name::new("Highlighted corners"),
            SelectedPlanetCorners,
            assets.get(is_gas_giant).corners.clone(),
            Transform::from_xyz(0.0, 0.0, z_layers::HIGHLIGHTED_CORNERS),
        ));
    }
}

//! Planets and stars are the only things that aren't sprites. Shaders draw them as pixel art instead, so all of them look
//! different and spin around their axis. Stars are boiling, and light up all the planets around them.

mod colors;
mod materials;
mod planets;
mod stars;

pub use materials::{PlanetMaterial, StarMaterial};

use crate::celestials::planets::{NearbyStar, PlanetProperties};
use crate::celestials::stars::StarProperties;
use crate::simulation_transform::SimulatedPlacement;
use crate::svg::Svg;
use crate::{highlighted_corners, z_layers};
use bevy::app::{App, Plugin, Startup, Update};
use bevy::asset::{Assets, Handle};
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

/// The pixels of our pixel art always have the same size, so larger things have more details.
const PIXEL_SIZE: f32 = 0.5;

pub struct CelestialPlugin;
impl Plugin for CelestialPlugin {
    fn build(&self, app: &mut App) {
        materials::add_shaders(app);
        app.add_plugins((
            Material2dPlugin::<PlanetMaterial>::default(),
            Material2dPlugin::<StarMaterial>::default(),
        ));
        app.add_systems(Startup, create_assets);
        app.add_systems(
            Update,
            (
                draw_new_planets,
                draw_new_stars,
                highlight_selected_celestials,
            ),
        );
    }
}

/// Everything that only depends on the size, so it can be shared.
#[derive(Resource)]
struct CelestialAssets {
    planet: SharedAssets,
    gas_giant: SharedAssets,
    star: SharedAssets,
}

struct SharedAssets {
    /// Also has some space for whatever is around it, like rings and flames.
    mesh: Handle<Mesh>,
    corners: Sprite,
}

impl CelestialAssets {
    fn get(&self, kind: &SelectableEntity) -> Option<&SharedAssets> {
        match kind {
            SelectableEntity::GasGiant => Some(&self.gas_giant),
            SelectableEntity::Planet => Some(&self.planet),
            SelectableEntity::Star => Some(&self.star),
            _ => None,
        }
    }
}

/// The highlighted corners around the celestial this is a child of. Only exists as long as it is selected.
#[derive(Component)]
struct SelectedCelestialCorners;

fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut create = |kind: SelectableEntity, extent: f32| {
        let size = Vec2::splat(2.0 * kind.radius());
        SharedAssets {
            mesh: meshes.add(Rectangle::from_size(extent * size)),
            corners: Sprite {
                image: images.add(highlighted_corners::generate(&Svg::empty(size))),
                custom_size: Some(size + 2.0 * highlighted_corners::BORDER),
                ..Default::default()
            },
        }
    };
    commands.insert_resource(CelestialAssets {
        planet: create(SelectableEntity::Planet, planets::EXTENT),
        gas_giant: create(SelectableEntity::GasGiant, planets::EXTENT),
        star: create(SelectableEntity::Star, stars::EXTENT),
    });
}

#[allow(clippy::type_complexity)]
fn draw_new_planets(
    mut commands: Commands,
    assets: Res<CelestialAssets>,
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
                Some(NearbyStar {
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
        let shared = if is_gas_giant {
            &assets.gas_giant
        } else {
            &assets.planet
        };
        commands.entity(entity).insert((
            Mesh2d(shared.mesh.clone()),
            MeshMaterial2d(materials.add(PlanetMaterial {
                planet: properties.appearance(),
            })),
            transforms,
        ));
    }
}

fn draw_new_stars(
    mut commands: Commands,
    assets: Res<CelestialAssets>,
    mut materials: ResMut<Assets<StarMaterial>>,
    new_stars: Query<(Entity, &Celestial, SimulatedPlacement), Added<Star>>,
    sectors: Query<&Sector>,
) {
    for (entity, celestial, placement) in &new_stars {
        let Some(transforms) = placement.create_transforms(&sectors, z_layers::PLANET_AND_STARS)
        else {
            continue;
        };
        let properties = StarProperties {
            seed: celestial.id.as_u32(),
            mass: celestial.mass,
        };
        commands.entity(entity).insert((
            Mesh2d(assets.star.mesh.clone()),
            MeshMaterial2d(materials.add(StarMaterial {
                star: properties.appearance(),
            })),
            transforms,
        ));
    }
}

/// They don't have a sprite that could be swapped with a highlighted one.
fn highlight_selected_celestials(
    mut commands: Commands,
    assets: Res<CelestialAssets>,
    new_selections: Query<(Entity, &SelectableEntity), Added<EntityIsSelected>>,
    mut removed_selections: RemovedComponents<EntityIsSelected>,
    corners: Query<(Entity, &ChildOf), With<SelectedCelestialCorners>>,
) {
    for celestial in removed_selections.read() {
        for (entity, _) in corners.iter().filter(|(_, parent)| parent.0 == celestial) {
            commands.entity(entity).despawn();
        }
    }

    for (celestial, kind) in &new_selections {
        let Some(shared) = assets.get(kind) else {
            continue;
        };
        commands.entity(celestial).with_child((
            Name::new("Highlighted corners"),
            SelectedCelestialCorners,
            shared.corners.clone(),
            Transform::from_xyz(0.0, 0.0, z_layers::HIGHLIGHTED_CORNERS),
        ));
    }
}

//! Every ship is a dot in the overview, and there might be hundreds of thousands of them.
//!
//! All of them are part of the same mesh, so Bevy has to draw a single thing instead of sorting one sprite per ship. Where
//! they are is part of a list that only changes once after every tick. The shader does the rest: it knows where each of
//! them was before and after that tick, and moves them in between on its own.

use super::overview_layer;
use crate::simulation_transform::SimulationTransform;
use crate::z_layers;
use bevy::app::{App, Plugin, Update};
use bevy::asset::io::AssetSourceId;
use bevy::asset::{
    Asset, AssetPath, Assets, Handle, RenderAssetUsages, embedded_asset, embedded_path,
};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::color::{Color, ColorToPacked};
use bevy::math::Vec2;
use bevy::mesh::{Indices, Mesh, Mesh2d, PrimitiveTopology};
use bevy::platform::collections::HashMap;
use bevy::prelude::{
    Added, Commands, DespawnOnExit, DetectChanges, Fixed, Has, IntoScheduleConfigs, Local, Name,
    OnEnter, Or, Query, RemovedComponents, Res, ResMut, Resource, State, Time, Transform, TypePath,
    With, Without, in_state, resource_exists,
};
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin, MeshMaterial2d};
use common::components::{Faction, IsDocked, Owner, Ship};
use common::constants::NEUTRAL_COLOR;
use common::simulation_time::SimulationTime;
use common::states::{ApplicationState, SimulationState};
use player_input::{EntityIsSelected, InSelectedFleet, MapOverview};

/// In pixels on the screen.
const DIAMETER: f32 = 2.5;
/// Nobody should have to search for their own ships.
const SELECTED_DIAMETER: f32 = 7.0;
const SELECTED_COLOR: Color = Color::WHITE;
/// Slightly transparent, so that it's brighter wherever there are lots of ships.
const ALPHA: f32 = 0.55;

/// The mesh always has some space left, so it doesn't change with every new ship.
const STEP_SIZE: usize = 4096;

/// Makes the shader a part of our executable.
pub(crate) fn add_dot_shader(app: &mut App) {
    embedded_asset!(app, "ship_dots.wesl");
}

pub struct ShipDotPlugin;
impl Plugin for ShipDotPlugin {
    fn build(&self, app: &mut App) {
        add_dot_shader(app);
        app.add_plugins(Material2dPlugin::<DotMaterial>::default());
        app.add_systems(OnEnter(ApplicationState::InGame), spawn_dots);
        app.add_systems(
            Update,
            (update_dots, move_dots)
                .chain()
                .run_if(in_state(ApplicationState::InGame))
                .run_if(resource_exists::<ShipDots>),
        );
    }
}

/// Everything that's needed to draw them.
#[derive(Resource)]
pub struct ShipDots {
    mesh: Handle<Mesh>,
    material: Handle<DotMaterial>,
    buffer: Handle<ShaderBuffer>,
    /// How many dots the mesh is made for.
    capacity: usize,
    /// Selected ships come last, so they are in front of all the others. Those that aren't needed are completely zero.
    dots: Vec<Dot>,
}

/// `Dot` in ship_dots.wesl has to look the same: the position before and after the last tick, the color, and the diameter
/// in pixels. Everything except for the color is a [f32].
type Dot = [u32; 6];

fn create_dot([before, after]: [Vec2; 2], color: Color, alpha: f32, diameter: f32) -> Dot {
    let [red, green, blue, _] = color.to_srgba().to_u8_array();
    [
        before.x.to_bits(),
        before.y.to_bits(),
        after.x.to_bits(),
        after.y.to_bits(),
        u32::from_le_bytes([red, green, blue, (alpha * 255.0) as u8]),
        diameter.to_bits(),
    ]
}

impl ShipDots {
    /// Where each of them is after the last tick, and whether it's selected.
    pub fn positions(&self) -> impl Iterator<Item = (Vec2, bool)> {
        let visible = self.dots.iter().filter(|x| x[4] != 0);
        visible.map(|x| {
            let position = Vec2::new(f32::from_bits(x[2]), f32::from_bits(x[3]));
            (position, f32::from_bits(x[5]) == SELECTED_DIAMETER)
        })
    }
}

/// Draws all dots at once.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct DotMaterial {
    #[uniform(0)]
    settings: DotUniform,
    #[storage(1, read_only)]
    dots: Handle<ShaderBuffer>,
}

/// `DotSettings` in ship_dots.wesl has to look the same.
#[derive(ShaderType, Clone, Debug, Default, PartialEq)]
pub struct DotUniform {
    /// 0.0 is where everything was before the last tick, 1.0 is where it is right now.
    progress: f32,
    /// The size of a pixel in world space.
    pixel_size: f32,
    alpha: f32,
    z: f32,
}

impl Material2d for DotMaterial {
    fn vertex_shader() -> ShaderRef {
        Self::fragment_shader()
    }

    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("ship_dots.wesl"))
                .with_source(AssetSourceId::from("embedded")),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// One square for each dot. They don't know where they belong, only what their index is.
fn create_mesh(capacity: usize) -> Mesh {
    const CORNERS: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let positions = (0..capacity).flat_map(|i| CORNERS.map(|[x, y]| [x, y, i as f32]));
    let indices = (0..capacity as u32).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|x| 4 * i + x));
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions.collect::<Vec<_>>())
    .with_inserted_indices(Indices::U32(indices.collect()))
}

fn spawn_dots(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<DotMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let dots = vec![Dot::default(); STEP_SIZE];
    let mesh = meshes.add(create_mesh(STEP_SIZE));
    let buffer = buffers.add(ShaderBuffer::new(
        dots.clone(),
        RenderAssetUsages::default(),
    ));
    let material = materials.add(DotMaterial {
        settings: DotUniform::default(),
        dots: buffer.clone(),
    });
    commands.spawn((
        Name::new("Ships in the overview"),
        DespawnOnExit(ApplicationState::InGame),
        Mesh2d(mesh.clone()),
        MeshMaterial2d(material.clone()),
        Transform::from_xyz(0.0, 0.0, z_layers::OVERVIEW_SHIPS),
        overview_layer(),
        // Bevy doesn't know where the shader is going to move them
        NoFrustumCulling,
    ));
    commands.insert_resource(ShipDots {
        mesh,
        material,
        buffer,
        capacity: STEP_SIZE,
        dots,
    });
}

/// Does nothing as long as nobody can see them, so it doesn't cost anything most of the time.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_dots(
    overview: Res<MapOverview>,
    simulation_time: Res<SimulationTime>,
    mut dots: ResMut<ShipDots>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    factions: Query<&Faction>,
    ships: Query<
        (
            &SimulationTransform,
            Option<&Owner>,
            Has<EntityIsSelected>,
            Has<InSelectedFleet>,
        ),
        (With<Ship>, Without<IsDocked>),
    >,
    new_selections: Query<
        (),
        (
            With<Ship>,
            Or<(Added<EntityIsSelected>, Added<InSelectedFleet>)>,
        ),
    >,
    mut deselected: RemovedComponents<EntityIsSelected>,
    mut left_fleet: RemovedComponents<InSelectedFleet>,
    mut was_visible: Local<bool>,
) {
    // The game might be paused while players select something
    let has_new_selection = deselected.read().count() + left_fleet.read().count() > 0;
    let has_appeared = !std::mem::replace(&mut *was_visible, overview.is_visible());
    if !overview.is_visible()
        || !(has_appeared
            || simulation_time.is_changed()
            || dots.is_added()
            || has_new_selection
            || !new_selections.is_empty())
    {
        return;
    }

    let colors: HashMap<_, _> = factions
        .iter()
        .map(|x| (x.faction_id, x.faction_color))
        .collect();
    let dots = &mut *dots;
    let mut selected = Vec::new();
    dots.dots.clear();
    for (transform, owner, is_selected, is_in_fleet) in &ships {
        let positions = transform.before_and_after();
        if is_selected || is_in_fleet {
            selected.push(create_dot(
                positions,
                SELECTED_COLOR,
                1.0,
                SELECTED_DIAMETER,
            ));
        } else {
            let color = owner.and_then(|x| colors.get(&x.faction_id));
            let color = *color.unwrap_or(&NEUTRAL_COLOR);
            (dots.dots).push(create_dot(positions, color, ALPHA, DIAMETER));
        }
    }
    dots.dots.append(&mut selected);

    if dots.dots.len() > dots.capacity {
        // Growing by a share of what's there makes sure that this happens less and less often
        let capacity = dots.dots.len() + dots.dots.len() / 4;
        dots.capacity = capacity.next_multiple_of(STEP_SIZE);
        // Fails if the mesh doesn't exist anymore, in which case there's nothing to draw either
        let _ = meshes.insert(&dots.mesh, create_mesh(dots.capacity));
    }
    // The shader doesn't draw anything that's zero
    dots.dots.resize(dots.capacity, Dot::default());
    if let Some(mut buffer) = buffers.get_mut(&dots.buffer) {
        buffer.clear();
        buffer.extend_from_slice(&dots.dots);
    }
}

fn move_dots(
    overview: Res<MapOverview>,
    time: Res<Time<Fixed>>,
    state: Res<State<SimulationState>>,
    dots: Res<ShipDots>,
    mut materials: ResMut<Assets<DotMaterial>>,
    mut progress: Local<f32>,
) {
    // Nothing moves while the game is paused. Players might do that before they zoom out, so this can't wait until then.
    if *state.get() == SimulationState::Running {
        *progress = time.overstep_fraction();
    }

    // That also tells Bevy to use the new buffer, in case it had to grow.
    if overview.is_visible()
        && let Some(mut material) = materials.get_mut(&dots.material)
    {
        material.settings = DotUniform {
            progress: *progress,
            pixel_size: overview.pixel_size(),
            alpha: overview.visibility(),
            z: z_layers::OVERVIEW_SHIPS,
        };
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use bevy::prelude::World;
    use std::time::Duration;

    /// All other sprites stop right where they are as well.
    #[test]
    fn dots_stay_where_they_are_if_the_game_gets_paused_before_zooming_out() {
        let mut world = World::new();
        let mut time = Time::<Fixed>::from_seconds(1.0);
        time.accumulate_overstep(Duration::from_millis(600));
        world.insert_resource(time);
        world.insert_resource(State::new(SimulationState::Running));
        world.insert_resource(MapOverview::new(1.0));
        let mut materials = Assets::<DotMaterial>::default();
        let material = materials.add(DotMaterial {
            settings: DotUniform::default(),
            dots: Handle::default(),
        });
        world.insert_resource(materials);
        world.insert_resource(ShipDots {
            mesh: Handle::default(),
            material: material.clone(),
            buffer: Handle::default(),
            capacity: 0,
            dots: Vec::new(),
        });
        let move_dots = world.register_system(move_dots);
        world.run_system(move_dots).unwrap();

        world.insert_resource(State::new(SimulationState::Paused));
        world
            .resource_mut::<Time<Fixed>>()
            .accumulate_overstep(Duration::from_millis(300));
        world.insert_resource(MapOverview::new(10.0));
        world.run_system(move_dots).unwrap();
        let materials = world.resource::<Assets<DotMaterial>>();
        let progress = materials.get(&material).unwrap().settings.progress;
        assert!((progress - 0.6).abs() < 0.001, "{progress}");
    }
}

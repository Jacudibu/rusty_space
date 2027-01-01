use bevy::app::App;
use bevy::asset::io::AssetSourceId;
use bevy::asset::{Asset, AssetPath, embedded_asset, embedded_path};
use bevy::math::{Vec2, Vec3, Vec4};
use bevy::prelude::TypePath;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{ShaderRef, load_shader_library};
use bevy::sprite_render::{AlphaMode2d, Material2d};

/// Makes the shaders a part of our executable.
pub fn add_shaders(app: &mut App) {
    load_shader_library!(app, "pixel_sphere.wesl");
    embedded_asset!(app, "planet.wesl");
    embedded_asset!(app, "star.wesl");
}

/// Draws a single planet.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct PlanetMaterial {
    #[uniform(0)]
    pub planet: PlanetUniform,
}

/// Everything the shader needs to know about a planet, `Planet` in planet.wesl has to look the same.
///
/// None of this ever changes. The shader knows where the planet and its star are, so there's no need to tell it about the light.
#[derive(ShaderType, Clone, Debug, Default, PartialEq)]
pub struct PlanetUniform {
    /// Solid planets: Deep and shallow liquid, followed by three colors for land, from the lowest to the highest one.
    /// Gas giants: All the colors of their bands.
    pub surface: [Vec4; 5],
    /// The ice on solid planets, or the storm on gas giants.
    pub detail: Vec4,
    pub clouds: Vec4,
    /// Alpha is how thick it is.
    pub atmosphere: Vec4,
    pub ring: Vec4,
    /// Every planet uses another part of the same endless noise.
    pub noise_offset: Vec3,
    pub is_gas_giant: u32,
    /// In global space.
    pub star_position: Vec2,
    pub has_star: u32,
    /// The distance from the center to the edges of the mesh, in planet radii.
    pub extent: f32,
    /// How large the pixels of our pixel art are, in planet radii.
    pub pixel_size: f32,
    /// In radians.
    pub tilt: f32,
    /// Always a whole number. Negative ones spin in the other direction.
    pub turns_per_hour: f32,
    /// Everything below this height is liquid. Most of the surface is somewhere between 0.3 and 0.7.
    pub sea_level: f32,
    /// Lava glows in the dark, and flows through cracks instead of forming oceans.
    pub has_lava: u32,
    /// Where the ice around the poles starts, 0.0 is the equator and 1.0 the pole.
    pub ice_latitude: f32,
    /// The amount of clouds, from 0.0 to 1.0.
    pub cloud_cover: f32,
    /// The amount of craters, from 0.0 to 1.0.
    pub craters: f32,
    /// Only for gas giants. How many bands there are, and how much they are mixed up.
    pub bands: f32,
    pub turbulence: f32,
    /// In planet radii. There aren't any rings if they are zero.
    pub ring_inner: f32,
    pub ring_outer: f32,
}

impl Material2d for PlanetMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("planet.wesl"))
                .with_source(AssetSourceId::from("embedded")),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// Draws a single star.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct StarMaterial {
    #[uniform(0)]
    pub star: StarUniform,
}

/// Everything the shader needs to know about a star, `Star` in star.wesl has to look the same. None of this ever changes.
#[derive(ShaderType, Clone, Debug, Default, PartialEq)]
pub struct StarUniform {
    /// From the coldest to the hottest parts of the surface.
    pub colors: [Vec4; 5],
    /// Every star uses another part of the same endless noise.
    pub noise_offset: Vec3,
    /// The distance from the center to the edges of the mesh, in star radii.
    pub extent: f32,
    /// How large the pixels of our pixel art are, in star radii.
    pub pixel_size: f32,
    /// In radians.
    pub tilt: f32,
    /// Always a whole number.
    pub turns_per_hour: f32,
    /// How many of those bubbles of boiling plasma fit into the radius.
    pub granules: f32,
    /// The amount of dark spots, from 0.0 to 1.0.
    pub spots: f32,
    /// How far they reach, in star radii.
    pub flames: f32,
}

impl Material2d for StarMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("star.wesl"))
                .with_source(AssetSourceId::from("embedded")),
        )
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::overview::{DotMaterial, DotUniform, add_dot_shader};
    use bevy::DefaultPlugins;
    use bevy::app::PluginGroup;
    use bevy::asset::{AssetServer, Assets, Handle};
    use bevy::log::LogPlugin;
    use bevy::render::RenderPlugin;
    use bevy::render::settings::{RenderCreation, WgpuSettings};
    use bevy::shader::{Shader, ShaderCache, ShaderCacheError, ShaderCacheSource, ShaderDefVal};
    use bevy::winit::WinitPlugin;
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    use rstest::rstest;
    use std::num::NonZeroU64;
    use std::time::Instant;

    /// Shaders are usually compiled by the graphics driver, once there's something on the screen that needs them.
    /// There is none during tests, so this does the same thing without one.
    fn compile_shader<M: Material2d>() -> naga::Module {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(RenderPlugin {
                    render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                        backends: None,
                        ..Default::default()
                    })),
                    ..Default::default()
                })
                .disable::<WinitPlugin>()
                .disable::<LogPlugin>(),
        );
        add_shaders(&mut app);
        add_dot_shader(&mut app);
        let ShaderRef::Path(path) = M::fragment_shader() else {
            panic!("It's a file");
        };
        let assets = app.world().resource::<AssetServer>().clone();
        let shader: Handle<Shader> = assets.load(path);
        // Bevy loads all the other ones on its own, but this depends on the graphics card.
        let bindings: Handle<Shader> =
            assets.load("embedded://bevy_sprite_render/mesh2d/bindings.wesl");

        let start = Instant::now();
        while !assets.is_loaded_with_dependencies(&shader) || !assets.is_loaded(&bindings) {
            assert!(start.elapsed().as_secs() < 60);
            app.update();
        }

        let mut cache = ShaderCache::new((), |_, source, _| {
            let ShaderCacheSource::Wgsl(source) = source else {
                panic!("Bevy turns everything else into WGSL");
            };
            naga::front::wgsl::parse_str(&source)
                .map_err(|x| ShaderCacheError::CreateShaderModule(x.emit_to_string(&source)))
        });
        for (id, shader) in app.world().resource::<Assets<Shader>>().iter() {
            cache.set_shader(id, shader.clone());
        }
        let defines = [
            ShaderDefVal::UInt("MATERIAL_BIND_GROUP".into(), 2),
            "VERTEX_POSITIONS".into(),
            "VERTEX_NORMALS".into(),
            "VERTEX_UVS".into(),
        ];
        let module = cache
            .get(0, shader.id(), &defines)
            .unwrap_or_else(|x| panic!("{x}"));
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap();
        (*module).clone()
    }

    #[rstest]
    #[case::planet(compile_shader::<PlanetMaterial>(), "Planet", PlanetUniform::min_size())]
    #[case::star(compile_shader::<StarMaterial>(), "Star", StarUniform::min_size())]
    #[case::ship_dots(compile_shader::<DotMaterial>(), "DotSettings", DotUniform::min_size())]
    fn shaders_are_valid_and_expect_the_same_data(
        #[case] module: naga::Module,
        #[case] name: &str,
        #[case] expected_size: NonZeroU64,
    ) {
        let (_, uniform) = module
            .types
            .iter()
            .find(|(_, x)| x.name.as_ref().is_some_and(|x| x.starts_with(name)))
            .unwrap();
        let naga::TypeInner::Struct { span, .. } = uniform.inner else {
            panic!("It's a struct");
        };
        assert_eq!(expected_size.get(), u64::from(span));
    }
}

//! Turns .svg files into ordinary [Image]s while loading them, so everything that expects a `Handle<Image>` can use them.

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, LoadContext, RenderAssetUsages};
use bevy::image::{Image, ImageSampler, ImageSamplerDescriptor};
use bevy::math::{IVec2, UVec2, Vec2};
use bevy::prelude::BevyError;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use resvg::tiny_skia::{Pixmap, PixmapPaint, Transform};
use resvg::usvg::{Options, Resolvers, Tree};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use std::path::Path;

/// One unit inside an SVG equals one unit inside a sector. This is the amount of pixels we are using for each of them.
///
/// The camera is able to zoom in by a factor of 4, and monitors might use a scale factor of up to 2.
/// Everything stays sharp until then, no matter how large the window is.
pub const PIXELS_PER_UNIT: f32 = 8.0;

/// Drawing programs like to start with an entire sheet of paper, which would use up hundreds of megabytes.
const MAX_SIZE: f32 = 256.0;

/// Allows the asset server to load .svg files.
#[derive(TypePath)]
pub struct SvgLoader {
    pub pixels_per_unit: f32,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct SvgSettings {
    /// Whether the colors of semi-transparent pixels are already multiplied by their alpha.
    /// That's what egui expects, whereas sprites need the original colors.
    pub is_premultiplied: bool,
}

impl AssetLoader for SvgLoader {
    type Asset = Image;
    type Settings = SvgSettings;
    type Error = BevyError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        settings: &SvgSettings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Image, BevyError> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data).await?;
        let mut image = Svg::parse(&data)?.rasterize(self.pixels_per_unit);
        if settings.is_premultiplied {
            premultiply(&mut image);
        }
        Ok(image)
    }

    fn extensions(&self) -> &[&str] {
        &["svg"]
    }
}

fn premultiply(image: &mut Image) {
    let Some(data) = &mut image.data else {
        return;
    };
    for [red, green, blue, alpha] in data.as_chunks_mut().0 {
        for color in [red, green, blue] {
            *color = (*color as u16 * *alpha as u16 / 255) as u8;
        }
    }
}

/// The color of an [outline](Svg::into_outline).
const OUTLINE_COLOR: [f32; 4] = [0.85, 0.85, 0.85, 0.6];

/// How thick an [outline](Svg::into_outline) is.
const OUTLINE_WIDTH: f32 = 1.0;

/// An .svg file which hasn't been turned into an image yet.
pub struct Svg {
    tree: Tree,
    style: Style,
}

#[derive(Copy, Clone, PartialEq)]
enum Style {
    Filled,
    /// See [Svg::into_outline].
    OnlyOutline,
    /// See [Svg::with_shadow].
    WithShadow,
}

/// How far the [shadow](Svg::with_shadow) reaches.
const SHADOW_WIDTH: f32 = 1.0;

impl Svg {
    pub fn read(path: &Path) -> Result<Self, BevyError> {
        Self::parse(&std::fs::read(path)?)
    }

    /// There's nothing to see inside of this one, but it's still possible to draw something around it.
    pub fn empty(size: Vec2) -> Self {
        let Vec2 { x, y } = size;
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{x}" height="{y}"/>"#);
        Self::parse(svg.as_bytes()).expect("It's valid, unless it's too large")
    }

    fn parse(data: &[u8]) -> Result<Self, BevyError> {
        let svg = Self {
            tree: Tree::from_data(data, &Options::default(), &Resolvers::default())?,
            style: Style::Filled,
        };
        let size = svg.size();
        if size.max_element() > MAX_SIZE {
            return Err(format!(
                "It has a size of {}x{} units, but only up to {MAX_SIZE} are supported. One unit equals one unit inside a sector.",
                size.x, size.y
            )
            .into());
        }
        Ok(svg)
    }

    /// Only leaves a gray, transparent line along the edge of whatever is inside this image.
    pub fn into_outline(mut self) -> Self {
        self.style = Style::OnlyOutline;
        self
    }

    /// Adds a black border around everything, so it's still visible in front of something that's just as bright.
    pub fn with_shadow(mut self) -> Self {
        self.style = Style::WithShadow;
        self
    }

    /// The size at which this should be displayed.
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.tree.size().width(), self.tree.size().height())
    }

    pub fn rasterize(&self, pixels_per_unit: f32) -> Image {
        self.rasterize_with_border(pixels_per_unit, 0.0, |_, _| {})
    }

    /// Adds an empty border around the SVG. `draw_border` is able to fill it, using the same units as the SVG itself.
    ///
    /// The smaller versions which are used when zooming out are all drawn from scratch as well.
    /// That way they are sharper than they'd be if we were shrinking the largest one.
    pub fn rasterize_with_border(
        &self,
        pixels_per_unit: f32,
        border: f32,
        draw_border: impl Fn(&mut Pixmap, Transform),
    ) -> Image {
        let size = self.size() + 2.0 * border;
        let pixels = (size * pixels_per_unit).round().as_uvec2().max(UVec2::ONE);
        let mip_level_count = pixels.max_element().ilog2() + 1;

        let mut data = Vec::new();
        for level in 0..mip_level_count {
            let pixels = (pixels >> level).max(UVec2::ONE);
            let mut pixmap = Pixmap::new(pixels.x, pixels.y).expect("The size is limited");
            let scale = pixels.as_vec2() / size;
            let transform = Transform::from_scale(scale.x, scale.y);

            draw_border(&mut pixmap, transform);
            let transform = transform.pre_translate(border, border);
            if self.style != Style::Filled {
                let mut shape = Pixmap::new(pixels.x, pixels.y).expect("The size is limited");
                resvg::render(&self.tree, transform, &mut shape.as_mut());
                let border = match self.style {
                    Style::WithShadow => shadow_of(&shape, SHADOW_WIDTH * scale.min_element()),
                    _ => outline_of(&shape, OUTLINE_WIDTH * scale.min_element()),
                };
                let paint = PixmapPaint::default();
                pixmap.draw_pixmap(0, 0, border.as_ref(), &paint, Transform::identity(), None);
            }
            if self.style != Style::OnlyOutline {
                resvg::render(&self.tree, transform, &mut pixmap.as_mut());
            }
            data.extend(pixmap.take_demultiplied());
        }

        let mut image = Image::new_uninit(
            Extent3d {
                width: pixels.x,
                height: pixels.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.data = Some(data);
        image.texture_descriptor.mip_level_count = mip_level_count;
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
        image
    }
}

/// Every pixel is part of the outline if there's something that isn't part of the shape within this distance.
fn outline_of(shape: &Pixmap, width: f32) -> Pixmap {
    let [red, green, blue, opacity] = OUTLINE_COLOR;
    // Colors inside a pixmap are premultiplied
    let color = [red, green, blue, 1.0].map(|x| x * opacity);
    compare_with_neighbors(shape, width, color, |alpha, neighbors| {
        alpha.saturating_sub(neighbors.min().unwrap_or(0))
    })
}

/// Every pixel is part of the shadow if there's something that's part of the shape within this distance.
fn shadow_of(shape: &Pixmap, width: f32) -> Pixmap {
    compare_with_neighbors(shape, width, [0.0, 0.0, 0.0, 1.0], |alpha, neighbors| {
        alpha.max(neighbors.max().unwrap_or(0))
    })
}

/// Creates an image of the same size in a single (premultiplied) color. `get_coverage` decides how much of it there is, based
/// on the alpha of a pixel and of those around it.
fn compare_with_neighbors(
    shape: &Pixmap,
    distance: f32,
    color: [f32; 4],
    get_coverage: impl Fn(u8, &mut dyn Iterator<Item = u8>) -> u8,
) -> Pixmap {
    /// How many neighbors are checked for each pixel. Shapes are usually a lot larger than the distance, so that's enough.
    const DIRECTIONS: usize = 16;
    let offsets: [IVec2; DIRECTIONS] = std::array::from_fn(|i| {
        let angle = i as f32 / DIRECTIONS as f32 * TAU;
        // Otherwise there wouldn't be anything left in the smallest versions
        (Vec2::from_angle(angle) * distance.max(1.0))
            .round()
            .as_ivec2()
    });
    let size = UVec2::new(shape.width(), shape.height()).as_ivec2();
    let alpha_at = |position: IVec2| {
        let is_inside = position.cmpge(IVec2::ZERO).all() && position.cmplt(size).all();
        let index = (position.y * size.x + position.x) as usize;
        if is_inside {
            shape.data()[index * 4 + 3]
        } else {
            0
        }
    };

    let mut result = Pixmap::new(shape.width(), shape.height()).expect("It's the same size");
    let pixels = result.data_mut().as_chunks_mut::<4>().0;
    for (index, pixel) in pixels.iter_mut().enumerate() {
        let position = IVec2::new(index as i32 % size.x, index as i32 / size.x);
        let mut neighbors = offsets.iter().map(|x| alpha_at(position + *x));
        let coverage = get_coverage(alpha_at(position), &mut neighbors);
        *pixel = color.map(|x| (x * coverage as f32) as u8);
    }
    result
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::highlighted_corners;
    use rstest::rstest;
    use std::path::PathBuf;

    const WHITE: [u8; 4] = [255, 255, 255, 255];
    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const RED: [u8; 4] = [255, 0, 0, 255];
    const TRANSPARENT: [u8; 4] = [0, 0, 0, 0];

    /// The left half is red, and the right half is empty.
    fn half_red(width: u32, height: u32) -> Svg {
        let half = width / 2;
        Svg::parse(
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">
                    <path d="M0 0H{half}V{height}H0Z" fill="#f00"/>
                </svg>"##
            )
            .as_bytes(),
        )
        .unwrap()
    }

    fn widths_and_heights(image: &Image) -> Vec<(usize, usize)> {
        let size = image.size().as_usizevec2();
        (0..image.texture_descriptor.mip_level_count)
            .map(|level| ((size.x >> level).max(1), (size.y >> level).max(1)))
            .collect()
    }

    /// The color at a position that's between 0 and 1, for every mip level that's at least 8 pixels large.
    fn colors_at(image: &Image, x: f32, y: f32) -> Vec<[u8; 4]> {
        let mut data = image.data.as_ref().unwrap().as_slice();
        let mut result = Vec::new();
        for (width, height) in widths_and_heights(image) {
            let (level, remaining) = data.split_at(width * height * 4);
            if width.min(height) >= 8 {
                let pixel = (y * height as f32) as usize * width + (x * width as f32) as usize;
                result.push(level[pixel * 4..][..4].try_into().unwrap());
            }
            data = remaining;
        }
        assert!(data.is_empty());
        result
    }

    #[test]
    fn every_mip_level_shows_the_entire_image() {
        let svg = half_red(16, 8);
        assert_eq!(Vec2::new(16.0, 8.0), svg.size());

        let image = svg.rasterize(PIXELS_PER_UNIT);
        assert_eq!(
            vec![
                (128, 64),
                (64, 32),
                (32, 16),
                (16, 8),
                (8, 4),
                (4, 2),
                (2, 1),
                (1, 1)
            ],
            widths_and_heights(&image)
        );
        for y in [0.0, 0.5, 0.99] {
            assert_eq!(vec![RED; 4], colors_at(&image, 0.0, y));
            assert_eq!(vec![RED; 4], colors_at(&image, 0.49, y));
            assert_eq!(vec![TRANSPARENT; 4], colors_at(&image, 0.5, y));
            assert_eq!(vec![TRANSPARENT; 4], colors_at(&image, 0.99, y));
        }
    }

    #[test]
    fn highlighted_images_have_corners_around_them() {
        // 32 units including the border on both sides, so everything matches the pixels of the first few mip levels.
        let image = highlighted_corners::generate(&half_red(26, 26), PIXELS_PER_UNIT);
        assert_eq!(256, image.width());
        let color_at = |x: f32, y: f32| {
            let colors = colors_at(&image, x / 32.0, y / 32.0);
            assert!(colors[..4].iter().all(|x| *x == colors[0]));
            colors[0]
        };

        let mirrored = |x: f32| [x, 32.0 - x];
        for (color, x, y) in [
            (WHITE, 0.5, 0.5),
            (WHITE, 5.5, 0.5),
            (TRANSPARENT, 6.5, 0.5),
            (BLACK, 1.5, 1.5),
            (BLACK, 4.5, 1.5),
            (TRANSPARENT, 5.5, 1.5),
            (TRANSPARENT, 2.5, 2.5),
        ] {
            for (x, y) in [(x, y), (y, x)] {
                for x in mirrored(x) {
                    for y in mirrored(y) {
                        assert_eq!(color, color_at(x, y), "{x}, {y}");
                    }
                }
            }
        }

        assert_eq!(RED, color_at(3.5, 3.5));
        assert_eq!(RED, color_at(15.5, 28.5));
        assert_eq!(TRANSPARENT, color_at(16.5, 28.5));
    }

    #[test]
    fn outlines_are_empty_inside() {
        let svg = half_red(32, 32).into_outline();
        let image = svg.rasterize(PIXELS_PER_UNIT);
        let largest = |x: f32, y: f32| colors_at(&image, x / 32.0, y / 32.0)[0];
        for (x, y) in [(0.5, 16.0), (15.5, 16.0), (8.0, 0.5), (8.0, 31.5)] {
            let [red, green, blue, alpha] = largest(x, y);
            assert!(red == green && green == blue, "{x}, {y}");
            assert!((100..200).contains(&alpha), "{x}, {y}");
        }
        for (x, y) in [(8.0, 16.0), (1.5, 16.0), (16.5, 16.0), (24.0, 0.5)] {
            assert_eq!(TRANSPARENT, largest(x, y), "{x}, {y}");
        }

        // It's still possible to select them
        let image = highlighted_corners::generate(&svg, PIXELS_PER_UNIT);
        assert_eq!(WHITE, colors_at(&image, 0.01, 0.01)[0]);
    }

    #[test]
    fn shadows_surround_everything() {
        let image = half_red(32, 32).with_shadow().rasterize(PIXELS_PER_UNIT);
        let largest = |x: f32, y: f32| colors_at(&image, x / 32.0, y / 32.0)[0];
        for (expected, x) in [(RED, 1.0), (RED, 15.5), (BLACK, 16.5), (TRANSPARENT, 17.5)] {
            assert_eq!(expected, largest(x, 16.0), "{x}");
        }
    }

    #[test]
    fn semi_transparent_colors_can_be_premultiplied() {
        let mut image = Svg::parse(
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1">
                <path d="M0 0H1V1H0Z" fill="#f00" opacity=".2"/>
            </svg>"##,
        )
        .unwrap()
        .rasterize(PIXELS_PER_UNIT);
        assert_eq!(vec![[255, 0, 0, 51]], colors_at(&image, 0.5, 0.5));

        premultiply(&mut image);
        assert_eq!(vec![[51, 0, 0, 51]], colors_at(&image, 0.5, 0.5));
    }

    #[rstest]
    #[case::not_an_svg("Hello!")]
    #[case::sheet_of_paper(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="210mm" height="297mm"/>"#
    )]
    fn unusable_files_are_rejected(#[case] data: &str) {
        assert!(Svg::parse(data.as_bytes()).is_err());
    }

    /// Not every image is used by something that's covered by other tests.
    #[test]
    fn all_images_can_be_drawn() {
        let mut folders =
            vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/sprites")];
        let mut images = 0;
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|x| x == "svg") {
                    let image = Svg::read(&path).unwrap().rasterize(PIXELS_PER_UNIT);
                    let is_visible = image.data.unwrap().iter().any(|x| *x > 0);
                    assert!(is_visible, "{path:?} is empty");
                    images += 1;
                }
            }
        }
        assert!(images > 0);
    }
}

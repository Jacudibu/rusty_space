use crate::camera::main_camera::MainCamera;
use bevy::math::FloatExt;
use bevy::prelude::{DetectChangesMut, Projection, ResMut, Resource, Single, With};

/// How large a pixel is in world space once the map starts to turn into an overview, and when it's finished.
/// Stations are about as large as a letter by then, and everything else is even smaller.
pub(super) const START: f32 = 4.0;
const END: f32 = 6.0;

/// The same thing for the step from sectors to clusters. There wouldn't be enough space for any text inside of a sector.
const CLUSTER_START: f32 = 10.0;
const CLUSTER_END: f32 = 13.0;

/// There's too much going on to recognize anything from far away. That's why a summary takes the place of all the details
/// once the camera has zoomed out. Both are visible while that happens, so this only depends on the camera and not on time.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MapOverview {
    pixel_size: f32,
    /// From 0.0 (only details) to 1.0 (only the overview).
    progress: f32,
    /// From 0.0 (every sector has a summary) to 1.0 (only entire clusters have one).
    clusters: f32,
}

impl Default for MapOverview {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl MapOverview {
    /// Needs to know how large a pixel is in world space.
    #[must_use]
    pub fn new(pixel_size: f32) -> Self {
        let progress =
            |start: f32, end: f32| f32::inverse_lerp(start, end, pixel_size).clamp(0.0, 1.0);
        Self {
            pixel_size,
            progress: progress(START, END),
            clusters: progress(CLUSTER_START, CLUSTER_END),
        }
    }

    /// How large a pixel is in world space.
    #[must_use]
    pub fn pixel_size(&self) -> f32 {
        self.pixel_size
    }

    /// How visible the overview is, from 0.0 to 1.0.
    #[must_use]
    pub fn visibility(&self) -> f32 {
        self.progress
    }

    /// How visible the summary of each sector is, from 0.0 to 1.0.
    #[must_use]
    pub fn visibility_of_sectors(&self) -> f32 {
        self.progress * (1.0 - self.clusters)
    }

    /// How visible the summary of each cluster is, from 0.0 to 1.0.
    #[must_use]
    pub fn visibility_of_clusters(&self) -> f32 {
        self.clusters
    }

    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.progress > 0.0
    }

    /// Whether everything else has disappeared, so there's no need to draw it.
    #[must_use]
    pub fn hides_details(&self) -> bool {
        self.progress >= 1.0
    }
}

pub fn update_overview(
    camera: Single<&Projection, With<MainCamera>>,
    mut overview: ResMut<MapOverview>,
) {
    if let Projection::Orthographic(projection) = *camera {
        overview.set_if_neq(MapOverview::new(projection.scale));
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::close(1.0, [0.0, 0.0, 0.0])]
    #[case::in_between(5.0, [0.5, 0.5, 0.0])]
    #[case::sectors(8.0, [1.0, 1.0, 0.0])]
    #[case::sectors_and_clusters(11.5, [1.0, 0.5, 0.5])]
    #[case::far_away(64.0, [1.0, 0.0, 1.0])]
    fn details_turn_into_sectors_and_then_into_clusters(
        #[case] pixel_size: f32,
        #[case] expected: [f32; 3],
    ) {
        let overview = MapOverview::new(pixel_size);
        let actual = [
            overview.visibility(),
            overview.visibility_of_sectors(),
            overview.visibility_of_clusters(),
        ];
        assert_eq!(expected, actual);
        assert_eq!(expected[0] > 0.0, overview.is_visible());
        assert_eq!(expected[0] == 1.0, overview.hides_details());
    }
}

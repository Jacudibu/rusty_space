//! Things with a higher value are displayed in front of everything else.

pub const ASTEROID: f32 = 0.0;
pub const STATION: f32 = 5.0;
pub const BUILD_SITE: f32 = STATION + 1.0;
pub const GATE: f32 = 5.0;
pub const GENERATOR: f32 = 5.0;
pub const PLANET_AND_STARS: f32 = 5.0;
/// Ships drop these right where they are, and nobody should have to look for them behind something else.
pub const CARGO_CRATE: f32 = 8.0;
/// Same here, but crates are smaller, so they'd be hidden behind a wreck.
pub const WRECK: f32 = 7.0;
pub const SHIP: f32 = 10.0;

/// Icons are children of the station they belong to, so this is relative to [STATION]. The ones of colonies are on top of
/// their planet.
pub const STATION_ICON: f32 = 0.1;
/// Same here, but relative to [SHIP].
pub const SHIP_ICON: f32 = 0.1;
/// Relative to [SHIP] as well, but in front of all other ships.
pub const TASK_ICON: f32 = 1.0;
/// Relative to [GENERATOR], just like all the others.
pub const UPGRADE_ICON: f32 = 0.1;
/// Every icon on top of the same station or ship has a layer of its own.
pub const DISTANCE_BETWEEN_ICONS: f32 = 0.01;

/// Relative to the planet they belong to.
pub const HIGHLIGHTED_CORNERS: f32 = 0.1;
/// Same here.
pub const PLANET_NAME: f32 = 0.1;

/// Covers everything above once the camera is far enough away.
pub const OVERVIEW_SECTOR: f32 = 50.0;
pub const OVERVIEW_SHIPS: f32 = 60.0;

pub const TRANSPARENT_PREVIEW_ITEM: f32 = 100.0;

/// Sadly linestrip depth seems to be ignored by 2D Cameras. Right now this constant purely exists to avoid magic numbers.
pub const GATE_CONNECTION: f32 = 0.0;

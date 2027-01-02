//! Things with a higher value are displayed in front of everything else.
//!
//! If two things have exactly the same value, Bevy may draw either of them first. That changes whenever some other sprite
//! disappears, so they'd flicker if they overlap. That's why every ship needs its own value.

use common::types::persistent_entity_id::PersistentShipId;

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
/// Every ship has [its own layer](of_ship) in between this one and the next whole number.
pub const SHIP: f32 = 10.0;

/// Icons are children of the station they belong to, so this is relative to [STATION]. The ones of colonies are on top of
/// their planet.
pub const STATION_ICON: f32 = 0.1;
/// Same here, but relative to [the layer of a ship](of_ship).
pub const SHIP_ICON: f32 = DISTANCE_BETWEEN_SHIP_ICONS;
/// Relative to the layer of a ship as well, but in front of all other ships.
pub const TASK_ICON: f32 = 1.0;
/// Relative to [GENERATOR], just like all the others.
pub const UPGRADE_ICON: f32 = 0.1;
/// Every icon on top of the same station has a layer of its own.
pub const DISTANCE_BETWEEN_ICONS: f32 = 0.01;
/// Same here, but all icons of a ship have to fit in between its hull and the next ship.
pub const DISTANCE_BETWEEN_SHIP_ICONS: f32 = DISTANCE_BETWEEN_SHIPS / 8.0;

/// There's only a problem if two ships overlap whose ids are exactly this far apart.
const SHIP_LAYERS: u32 = 1 << 16;
/// Powers of two, so none of these layers are ever rounded.
const DISTANCE_BETWEEN_SHIPS: f32 = 1.0 / SHIP_LAYERS as f32;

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

/// Newer ships are in front of older ones, together with everything on top of their hull.
pub fn of_ship(id: PersistentShipId) -> f32 {
    SHIP + (id.as_u32() % SHIP_LAYERS) as f32 * DISTANCE_BETWEEN_SHIPS
}

#[cfg(test)]
mod test {
    use super::*;
    use common::components::SubIcon;

    #[test]
    fn icons_stay_in_between_their_ship_and_the_next_one() {
        let mut previous = SHIP - DISTANCE_BETWEEN_SHIP_ICONS;
        for _ in 0..SHIP_LAYERS {
            let hull = of_ship(PersistentShipId::next());
            if hull == SHIP {
                // Starts from the beginning
                previous = SHIP - DISTANCE_BETWEEN_SHIP_ICONS;
            }
            assert!(previous < hull);
            previous = hull;
            for index in 0..SubIcon::MAX_AMOUNT {
                let icon = hull + SHIP_ICON + index as f32 * DISTANCE_BETWEEN_SHIP_ICONS;
                assert!(previous < icon);
                previous = icon;
            }
            assert!(previous < SHIP + TASK_ICON);
        }
    }
}

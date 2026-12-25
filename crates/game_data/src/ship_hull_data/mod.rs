mod raw_ship_hull;
mod ship_hull;

use crate::{Id, Manifest, create_id_constants};
pub use ship_hull::ShipHullData;

pub type ShipHullId = Id<ShipHullData>;

/// Contains all parsed Ship Hulls.
pub type ShipHullManifest = Manifest<ShipHullData>;

create_id_constants!(ShipHullId, SHIP_HULL_TRANSPORT);
create_id_constants!(ShipHullId, SHIP_HULL_MINER);

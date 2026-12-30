use crate::types::persistent_entity_id::PersistentStationId;
use hexx::Hex;
use serde::{Deserialize, Serialize};

/// Ships with one of these only trade for a single building.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum TradeAssignment {
    /// Buy whatever the building needs, and bring it there.
    Supplier {
        building: SuppliedBuilding,
        /// Whether that's also done if there's no profit to be made.
        at_any_price: bool,
    },
    /// Sell whatever the station has to offer.
    Seller { station: PersistentStationId },
    /// Do both of that.
    StationTrader {
        station: PersistentStationId,
        /// Same as above. Nothing is ever sold without a profit.
        at_any_price: bool,
    },
}

/// Something that needs goods all the time.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
pub enum SuppliedBuilding {
    /// Includes the materials for whatever is being built there. Colonies are stations as well.
    Station(PersistentStationId),
    /// Every sector has exactly one, so its coordinate is all we need.
    Generator(Hex),
}

impl TradeAssignment {
    /// The building everything is about.
    pub fn building(&self) -> SuppliedBuilding {
        match self {
            Self::Supplier { building, .. } => *building,
            Self::Seller { station } | Self::StationTrader { station, .. } => {
                SuppliedBuilding::Station(*station)
            }
        }
    }

    pub fn job(&self) -> TradeJob {
        match self {
            Self::Supplier { .. } => TradeJob::Supplier,
            Self::Seller { .. } => TradeJob::Seller,
            Self::StationTrader { .. } => TradeJob::StationTrader,
        }
    }

    /// Does something else, or the same thing somewhere else. Prices stay as important as before.
    /// Returns None if the building doesn't have any use for that, see [TradeJob::assign_to].
    pub fn change_to(mut self, job: TradeJob, building: SuppliedBuilding) -> Option<Self> {
        let mut result = job.assign_to(building)?;
        if let (Some(old), Some(new)) = (self.at_any_price(), result.at_any_price()) {
            *new = *old;
        }
        Some(result)
    }

    /// Whether goods are also delivered if there's no profit to be made. None if this isn't about delivering anything.
    pub fn at_any_price(&mut self) -> Option<&mut bool> {
        match self {
            Self::Supplier { at_any_price, .. } | Self::StationTrader { at_any_price, .. } => {
                Some(at_any_price)
            }
            Self::Seller { .. } => None,
        }
    }
}

/// What a ship does for its building. Part of a [TradeAssignment].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TradeJob {
    Supplier,
    Seller,
    StationTrader,
}

impl TradeJob {
    pub const ALL: [Self; 3] = [Self::Supplier, Self::Seller, Self::StationTrader];

    /// The building is supplied at any price until its owner changes that. Whoever assigns a ship wants to keep it running.
    ///
    /// # Returns
    /// None if this building doesn't have any use for that, because generators never sell anything.
    pub fn assign_to(self, building: SuppliedBuilding) -> Option<TradeAssignment> {
        let at_any_price = true;
        match (self, building) {
            (Self::Supplier, building) => Some(TradeAssignment::Supplier {
                building,
                at_any_price,
            }),
            (Self::Seller, SuppliedBuilding::Station(station)) => {
                Some(TradeAssignment::Seller { station })
            }
            (Self::StationTrader, SuppliedBuilding::Station(station)) => {
                Some(TradeAssignment::StationTrader {
                    station,
                    at_any_price,
                })
            }
            (Self::Seller | Self::StationTrader, SuppliedBuilding::Generator(_)) => None,
        }
    }
}

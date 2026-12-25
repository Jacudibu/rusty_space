use game_data::{ProductionModuleId, ShipyardModuleId};

#[derive(Eq, PartialEq, Ord, PartialOrd, Copy, Clone)]
pub enum ProductionKind {
    Item(ProductionModuleId),
    Shipyard(ShipyardModuleId),
}

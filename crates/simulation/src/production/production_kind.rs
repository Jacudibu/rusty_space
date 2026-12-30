use game_data::{ProducerId, ShipyardModuleId};

#[derive(Eq, PartialEq, Ord, PartialOrd, Copy, Clone)]
pub enum ProductionKind {
    Item(ProducerId),
    Shipyard(ShipyardModuleId),
}

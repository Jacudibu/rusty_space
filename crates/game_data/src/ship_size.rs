use serde::Deserialize;

/// Ships are roughly classified by the size of their chassis.
/// This primarily limits docking capabilities: An XL-Class Ship won't be able to dock at an M-Class ship.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShipSize {
    S,
    M,
    L,
    XL,
}

impl ShipSize {
    /// Roughly how far the hull reaches, that's half of the size of its sprite.
    #[must_use]
    pub fn radius(self) -> f32 {
        match self {
            ShipSize::S => 8.0,
            ShipSize::M => 12.0,
            ShipSize::L => 20.0,
            ShipSize::XL => 32.0,
        }
    }
}

use crate::session_data::ShipConfigId;
use bevy::prelude::Component;
use game_data::AsteroidDataId;

/// Marker component for anything interactable.
/// The individual enum values might further specify the selection.
#[derive(Component, Eq, PartialEq)]
#[component(immutable)]
pub enum SelectableEntity {
    Asteroid(AsteroidDataId),
    CargoCrate,
    EvilGate,
    Gate,
    Generator,
    Celestial,
    Ship(ShipConfigId),
    Star,
    Station,
    Wreck(ShipConfigId),
}

pub const RADIUS_CURSOR: f32 = 4.0;
const RADIUS_CARGO_CRATE: f32 = 6.0;
const RADIUS_STATION: f32 = 16.0;
const RADIUS_GATE: f32 = 16.0;
const RADIUS_GENERATOR: f32 = 16.0;
const RADIUS_PLANET: f32 = 16.0;
const RADIUS_SHIP: f32 = 8.0;
const RADIUS_STAR: f32 = 24.0;

impl SelectableEntity {
    pub const ASTEROID_RADIUS: f32 = 8.0;

    /// How large this is, no matter whether somebody wants to look at it, click on it or build something next to it.
    pub const fn radius(&self) -> f32 {
        match self {
            SelectableEntity::Asteroid(_) => Self::ASTEROID_RADIUS,
            SelectableEntity::CargoCrate => RADIUS_CARGO_CRATE,
            SelectableEntity::Gate | SelectableEntity::EvilGate => RADIUS_GATE,
            SelectableEntity::Generator => RADIUS_GENERATOR,
            SelectableEntity::Celestial => RADIUS_PLANET,
            SelectableEntity::Ship(_) | SelectableEntity::Wreck(_) => RADIUS_SHIP,
            SelectableEntity::Star => RADIUS_STAR,
            SelectableEntity::Station => RADIUS_STATION,
        }
    }
}

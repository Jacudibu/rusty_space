use hexx::Hex;

pub const CENTER: Hex = Hex::ZERO;
pub const RIGHT: Hex = Hex::new(1, 0);
pub const TOP_RIGHT: Hex = Hex::new(0, 1);
pub const BOTTOM_LEFT: Hex = Hex::new(0, -1);

pub const TOP_RIGHT_TOP_RIGHT: Hex = Hex::new(0, 2);

/// The only way to get there is still closed.
pub const LEFT: Hex = Hex::new(-1, 0);

/// Everything in [RIGHT] and [LEFT] is moving along one of these, starting with the one that's closest to the star.
///
/// There's enough space in between for stations on all of them, no matter where everything else is right now.
pub const ORBITS: [f32; 3] = [130.0, 260.0, 390.0];

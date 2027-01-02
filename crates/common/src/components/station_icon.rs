use bevy::math::Vec2;
use bevy::prelude::Component;
use game_data::{ItemId, ItemManifest, ShipModuleId, ShipModuleManifest};
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

/// What a station looks like on the map, on top of its hexagon.
///
/// All positions are relative to the center of the station, and use the same units as everything else inside a sector.
#[derive(Component, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct StationIcon {
    /// None if it should always be whatever the station sells.
    pub main_image: Option<IconImage>,
    pub main_position: Vec2,
    /// These are drawn on top of the main one. The last one is above all the others.
    pub sub_icons: Vec<SubIcon>,
}

/// What the ships of a template look like on the map, on top of their hull.
///
/// All positions are relative to the center of the ship. All hulls have the same size in here, no matter how large they
/// are in reality, so the icon still fits after switching to another one.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ShipIcon {
    /// The last one is above all the others.
    pub sub_icons: Vec<SubIcon>,
}

/// Something small that's placed on top of a [StationIcon] or [ShipIcon].
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq)]
pub struct SubIcon {
    pub image: IconImage,
    pub position: Vec2,
    pub size: f32,
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IconImage {
    Item(ItemId),
    Picture(IconPicture),
    Sign(IconSign),
    ShipModule(ShipModuleId),
}

/// Something that already has an icon elsewhere, but isn't an item.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IconPicture {
    Fighter,
    Freighter,
    Miner,
    Frigate,
    Destroyer,
    LargeTransporter,
    Shipyard,
    Recycling,
    Storage,
    DockingBay,
    CargoCrate,
    Attack,
    Repair,
    Assign,
    Speed,
    Gate,
    Generator,
    Planet,
    Star,
    Unhappy,
    Content,
    Happy,
    Unknown,
    Miserable,
}

/// Simple shapes that are still recognizable if they are tiny.
#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IconSign {
    One,
    Two,
    Three,
    Star,
    Plus,
    ExclamationMark,
    ArrowDown,
    ArrowUp,
    ArrowLeft,
    ArrowRight,
    Lightning,
    Shield,
    Ship,
    Flag,
    Heart,
    Diamond,
    Dot,
    Nut,
}

impl IconPicture {
    pub const ALL: [Self; 24] = [
        Self::Fighter,
        Self::Freighter,
        Self::Miner,
        Self::Frigate,
        Self::Destroyer,
        Self::LargeTransporter,
        Self::Shipyard,
        Self::Recycling,
        Self::Storage,
        Self::DockingBay,
        Self::CargoCrate,
        Self::Attack,
        Self::Repair,
        Self::Assign,
        Self::Speed,
        Self::Gate,
        Self::Generator,
        Self::Planet,
        Self::Star,
        Self::Miserable,
        Self::Unhappy,
        Self::Content,
        Self::Happy,
        Self::Unknown,
    ];

    pub const fn name(&self) -> &'static str {
        match self {
            Self::Fighter => "Fighter",
            Self::Freighter => "Freighter",
            Self::Miner => "Miner",
            Self::Frigate => "Frigate",
            Self::Destroyer => "Destroyer",
            Self::LargeTransporter => "Large Transporter",
            Self::Shipyard => "Shipyard",
            Self::Recycling => "Recycling",
            Self::Storage => "Storage",
            Self::DockingBay => "Docking Bay",
            Self::CargoCrate => "Cargo Crate",
            Self::Attack => "Attack",
            Self::Repair => "Repair",
            Self::Assign => "Assign",
            Self::Speed => "Speed",
            Self::Gate => "Gate",
            Self::Generator => "Generator",
            Self::Planet => "Planet",
            Self::Star => "Star",
            Self::Miserable => "Miserable",
            Self::Unhappy => "Unhappy",
            Self::Content => "Content",
            Self::Happy => "Happy",
            Self::Unknown => "Unknown",
        }
    }
}

impl IconSign {
    pub const ALL: [Self; 18] = [
        Self::One,
        Self::Two,
        Self::Three,
        Self::Star,
        Self::Plus,
        Self::ExclamationMark,
        Self::ArrowDown,
        Self::ArrowUp,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::Lightning,
        Self::Shield,
        Self::Ship,
        Self::Flag,
        Self::Heart,
        Self::Diamond,
        Self::Dot,
        Self::Nut,
    ];

    pub const fn name(&self) -> &'static str {
        match self {
            Self::One => "One",
            Self::Two => "Two",
            Self::Three => "Three",
            Self::Star => "Star",
            Self::Plus => "Plus",
            Self::ExclamationMark => "Exclamation Mark",
            Self::ArrowDown => "Arrow Down",
            Self::ArrowUp => "Arrow Up",
            Self::ArrowLeft => "Arrow Left",
            Self::ArrowRight => "Arrow Right",
            Self::Lightning => "Lightning",
            Self::Shield => "Shield",
            Self::Ship => "Ship",
            Self::Flag => "Flag",
            Self::Heart => "Heart",
            Self::Diamond => "Diamond",
            Self::Dot => "Dot",
            Self::Nut => "Nut",
        }
    }
}

/// The reason why nothing can look like that.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum IconError {
    TooManySubIcons,
    InvalidSize(f32),
    Outside(Vec2),
    UnknownItem(ItemId),
    UnknownShipModule(ShipModuleId),
}

impl Display for IconError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooManySubIcons => write!(
                f,
                "There can't be more than {} sub-icons",
                SubIcon::MAX_AMOUNT
            ),
            Self::InvalidSize(size) => write!(f, "Sub-icons can't have a size of {size}"),
            Self::Outside(position) => {
                write!(f, "The icon at {position} is too far outside")
            }
            Self::UnknownItem(id) => write!(f, "There's no item like {id:?}"),
            Self::UnknownShipModule(id) => write!(f, "There's no ship module like {id:?}"),
        }
    }
}

const ROOT_OF_3: f32 = 1.732_050_8;

impl StationIcon {
    /// The size of the main icon, which is always the same.
    pub const MAIN_SIZE: f32 = 14.0;

    pub fn check(
        &self,
        items: &ItemManifest,
        ship_modules: &ShipModuleManifest,
    ) -> Result<(), IconError> {
        check_sub_icons(&self.sub_icons, IconOutline::Station, items, ship_modules)?;
        if !IconOutline::Station.contains(self.main_position, Self::MAIN_SIZE) {
            return Err(IconError::Outside(self.main_position));
        }
        self.main_image
            .map_or(Ok(()), |x| x.check(items, ship_modules))
    }
}

impl ShipIcon {
    /// The width and height of every hull.
    pub const HULL_SIZE: f32 = 32.0;

    pub fn check(
        &self,
        items: &ItemManifest,
        ship_modules: &ShipModuleManifest,
    ) -> Result<(), IconError> {
        check_sub_icons(&self.sub_icons, IconOutline::Ship, items, ship_modules)
    }
}

fn check_sub_icons(
    sub_icons: &[SubIcon],
    outline: IconOutline,
    items: &ItemManifest,
    ship_modules: &ShipModuleManifest,
) -> Result<(), IconError> {
    if sub_icons.len() > SubIcon::MAX_AMOUNT {
        return Err(IconError::TooManySubIcons);
    }
    for sub_icon in sub_icons {
        // This also refuses everything that isn't a number
        if !(SubIcon::MIN_SIZE..=SubIcon::MAX_SIZE).contains(&sub_icon.size) {
            return Err(IconError::InvalidSize(sub_icon.size));
        }
        if !outline.contains(sub_icon.position, sub_icon.size) {
            return Err(IconError::Outside(sub_icon.position));
        }
        sub_icon.image.check(items, ship_modules)?;
    }
    Ok(())
}

impl IconImage {
    fn check(
        &self,
        items: &ItemManifest,
        ship_modules: &ShipModuleManifest,
    ) -> Result<(), IconError> {
        match self {
            Self::Item(id) if items.get(id).is_none() => Err(IconError::UnknownItem(*id)),
            Self::ShipModule(id) if ship_modules.get(id).is_none() => {
                Err(IconError::UnknownShipModule(*id))
            }
            _ => Ok(()),
        }
    }
}

impl SubIcon {
    pub const MAX_AMOUNT: usize = 6;
    pub const DEFAULT_SIZE: f32 = 6.4;
    pub const MIN_SIZE: f32 = 4.0;
    pub const MAX_SIZE: f32 = 16.0;
}

/// The area in which icons can be placed. Every icon is a square, and the position of a square is its center.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum IconOutline {
    /// The hexagon all stations have in common. Has to match `assets/sprites/station.svg`.
    Station,
    /// The entire image of the hull. They have all kinds of shapes, so icons may also be next to the actual ship.
    Ship,
}

impl IconOutline {
    /// How far away the corners of a station on the left and right are from the center.
    const RADIUS: f32 = 15.5;
    /// The distance between the center and the middle of each side.
    const INNER_RADIUS: f32 = Self::RADIUS * ROOT_OF_3 / 2.0;
    /// Icons aren't allowed to touch the line around the station, which has a width of one.
    const SPACE: f32 = Self::INNER_RADIUS - 0.5;
    /// Nobody would ever see that. Everything that's exactly at the border should still be valid.
    const TOLERANCE: f32 = 0.01;

    const SPACE_ON_SHIP: f32 = ShipIcon::HULL_SIZE / 2.0;

    pub fn contains(self, position: Vec2, size: f32) -> bool {
        // Only the corner that's furthest away from the center matters
        let corner = position.abs() + size / 2.0;
        // This way, everything that isn't a number is outside
        match self {
            Self::Station => {
                corner.y <= Self::SPACE + Self::TOLERANCE
                    && ROOT_OF_3 * corner.x + corner.y <= 2.0 * (Self::SPACE + Self::TOLERANCE)
            }
            Self::Ship => {
                let space = Self::SPACE_ON_SHIP + Self::TOLERANCE;
                corner.x <= space && corner.y <= space
            }
        }
    }

    /// Moves a square back until all of it is inside.
    pub fn move_inside(self, position: Vec2, size: f32) -> Vec2 {
        match self {
            Self::Station => Self::move_inside_station(position, size),
            Self::Ship => {
                let furthest = Vec2::splat(Self::SPACE_ON_SHIP - size / 2.0);
                position.clamp(-furthest, furthest)
            }
        }
    }

    fn move_inside_station(position: Vec2, size: f32) -> Vec2 {
        let half = size / 2.0;
        let highest = Self::SPACE - half;
        // Everything with less than that for √3 * x + y is inside
        let border = 2.0 * Self::SPACE - half * (ROOT_OF_3 + 1.0);

        let Vec2 { mut x, mut y } = position.abs();
        y = y.min(highest);
        let distance = (ROOT_OF_3 * x + y - border) / 2.0;
        if distance > 0.0 {
            x -= distance * ROOT_OF_3 / 2.0;
            y -= distance / 2.0;
        }
        // It would end up on the other side otherwise
        if y < 0.0 {
            y = 0.0;
            x = x.min(border / ROOT_OF_3);
        }
        if x < 0.0 {
            x = 0.0;
            y = highest.min(border);
        }
        Vec2::new(x, y) * position.signum()
    }

    /// How far a point is away from it. Negative if it's inside.
    pub fn distance_to(self, point: Vec2) -> f32 {
        let point = point.abs();
        match self {
            Self::Station => {
                let side = (ROOT_OF_3 * point.x + point.y) / 2.0;
                point.y.max(side) - Self::INNER_RADIUS
            }
            Self::Ship => point.max_element() - Self::SPACE_ON_SHIP,
        }
    }

    /// How large a [SubIcon] is able to get if one of its corners stays where it is.
    /// The direction is where it grows, so both parts of it have to be either 1 or -1.
    pub fn largest_size(self, corner: Vec2, direction: Vec2) -> f32 {
        let fits = |size: f32| self.contains(corner + direction * size / 2.0, size);
        let (mut low, mut high) = (0.0, SubIcon::MAX_SIZE);
        if fits(high) {
            return high;
        }
        for _ in 0..20 {
            let middle = (low + high) / 2.0;
            if fits(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case(Vec2::ZERO, StationIcon::MAIN_SIZE, true)]
    #[case(Vec2::new(4.8, 8.5), SubIcon::DEFAULT_SIZE, true)]
    #[case(Vec2::new(-9.8, 0.0), SubIcon::DEFAULT_SIZE, true)]
    #[case::next_to_a_corner(Vec2::new(11.0, 0.0), SubIcon::DEFAULT_SIZE, false)]
    #[case::above(Vec2::new(0.0, 10.0), SubIcon::DEFAULT_SIZE, false)]
    #[case::next_to_a_side(Vec2::new(-8.0, -8.0), SubIcon::DEFAULT_SIZE, false)]
    #[case::not_a_number(Vec2::new(f32::NAN, 0.0), SubIcon::DEFAULT_SIZE, false)]
    #[case::not_a_number_either(Vec2::new(0.0, f32::NAN), SubIcon::DEFAULT_SIZE, false)]
    #[case::infinite(Vec2::new(0.0, f32::NEG_INFINITY), SubIcon::DEFAULT_SIZE, false)]
    fn icons_have_to_be_inside(#[case] position: Vec2, #[case] size: f32, #[case] expected: bool) {
        assert_eq!(expected, IconOutline::Station.contains(position, size));
    }

    #[rstest]
    #[case(Vec2::ZERO, true)]
    #[case::corner(Vec2::new(12.8, -12.8), true)]
    #[case::outside(Vec2::new(0.0, 13.0), false)]
    #[case::not_a_number(Vec2::new(0.0, f32::NAN), false)]
    fn icons_have_to_be_on_the_ship(#[case] position: Vec2, #[case] expected: bool) {
        let contains = IconOutline::Ship.contains(position, SubIcon::DEFAULT_SIZE);
        assert_eq!(expected, contains);
    }

    #[rstest]
    fn icons_are_moved_inside_from_everywhere(
        #[values(IconOutline::Station, IconOutline::Ship)] outline: IconOutline,
    ) {
        let sizes = [
            SubIcon::MIN_SIZE,
            SubIcon::DEFAULT_SIZE,
            14.0,
            SubIcon::MAX_SIZE,
        ];
        for size in sizes {
            for x in -40..=40 {
                for y in -40..=40 {
                    let position = Vec2::new(x as f32, y as f32);
                    let result = outline.move_inside(position, size);
                    let text = format!("{position} with a size of {size} was moved to {result}");
                    assert!(outline.contains(result, size), "{text}");
                    assert!(result.x * position.x >= 0.0, "{text}");
                    assert!(result.y * position.y >= 0.0, "{text}");
                    if outline.contains(position, size) {
                        assert!(result.distance(position) < 0.02, "{text}");
                    }
                }
            }
        }
    }

    #[test]
    fn icons_grow_until_they_reach_the_border() {
        let corner = Vec2::new(-3.0, -3.0);
        for direction in [Vec2::ONE, Vec2::NEG_ONE, Vec2::new(1.0, -1.0)] {
            let size = IconOutline::Station.largest_size(corner, direction);
            let contains =
                |size| IconOutline::Station.contains(corner + direction * size / 2.0, size);
            assert!(contains(size), "{size}");
            assert!(size == SubIcon::MAX_SIZE || !contains(size + 0.1), "{size}");
        }
    }

    #[test]
    fn distances_start_at_the_outline() {
        assert!(IconOutline::Station.distance_to(Vec2::ZERO) < -13.0);
        let corner = Vec2::new(IconOutline::RADIUS, 0.0);
        assert!(IconOutline::Station.distance_to(corner).abs() < 0.001);
        assert!((IconOutline::Station.distance_to(Vec2::new(0.0, -23.42)) - 10.0).abs() < 0.01);
    }
}

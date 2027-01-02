use bevy::ecs::system::SystemParam;
use bevy::prelude::{Or, Query, Res, Vec2, With};
use common::components::celestials::Celestial;
use common::components::{
    AsteroidBelt, EvilGate, Gate, Generator, Sector, SectorWithAsteroids, SectorWithCelestials,
    SelectableEntity, Station,
};
use common::sector_ownership::SectorOwnership;
use common::sector_upgrades::SectorUpgrades;
use common::types::belt_area::BeltArea;
use common::types::entity_id_map::SectorIdMap;
use common::types::entity_wrappers::SectorEntity;
use common::types::local_hex_position::LocalHexPosition;
use common::types::map_layout::MapLayout;
use common::types::persistent_entity_id::PersistentFactionId;
use common::types::sector_position::SectorPosition;
use common::types::sector_size::SectorSize;
use common::{constants, geometry};
use game_data::UpgradeEffect;
use std::fmt::{Display, Formatter};

/// Everything that's big enough to block a construction site.
type IsBlockingConstruction = Or<(
    With<Station>,
    With<Celestial>,
    With<EvilGate>,
    With<Gate>,
    With<Generator>,
)>;

/// Knows where construction sites can be placed.
#[derive(SystemParam)]
pub struct ConstructionSitePositions<'w, 's> {
    map_layout: Res<'w, MapLayout>,
    sector_ids: Res<'w, SectorIdMap>,
    sectors: Query<'w, 's, &'static Sector>,
    ownership: SectorOwnership<'w, 's>,
    upgrades: SectorUpgrades<'w, 's>,
    sectors_with_asteroids: Query<'w, 's, (), With<SectorWithAsteroids>>,
    sectors_with_celestials: Query<'w, 's, (), With<SectorWithCelestials>>,
    asteroid_belts: Query<'w, 's, &'static AsteroidBelt>,
    obstacles:
        Query<'w, 's, (&'static SectorPosition, &'static SelectableEntity), IsBlockingConstruction>,
}

/// Something that needs enough space around it.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Obstacle {
    pub local_position: Vec2,
    pub radius: f32,
}

impl Obstacle {
    pub(crate) fn new(local_position: Vec2, kind: &SelectableEntity) -> Self {
        Self {
            local_position,
            radius: kind.radius(),
        }
    }

    #[must_use]
    pub(crate) fn is_too_close_to(&self, construction_site: Vec2) -> bool {
        self.local_position.distance(construction_site)
            < constants::MINIMUM_DISTANCE_BETWEEN_STATIONS + self.radius
    }
}

#[derive(Debug, PartialEq)]
pub enum ConstructionSitePositionError {
    /// The position isn't within any sector.
    NotWithinSector,

    /// There are asteroids in this sector, and nothing we build would survive that.
    Asteroids,

    /// Someone else owns the sector, or its generator is dormant.
    SectorIsNotOurs,

    /// Evil gates only exist in sectors that don't belong to anybody.
    SectorIsNotNeutral,

    /// The position is too close to one of the sector edges.
    TooCloseToSectorEdge,

    /// There's still something left of the belt on this orbit, or on one that's too close to it.
    AsteroidBelt(BeltArea),

    /// The position is too close to one or more existing objects within the same sector.
    TooCloseTo(Vec<Obstacle>),
}

impl Display for ConstructionSitePositionError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotWithinSector => write!(f, "The position isn't within any sector"),
            Self::Asteroids => write!(f, "The asteroids in this sector would destroy it"),
            Self::SectorIsNotOurs => write!(
                f,
                "You need to own the sector, so its generator has to be powered first"
            ),
            Self::SectorIsNotNeutral => write!(f, "The sector already belongs to somebody"),
            Self::TooCloseToSectorEdge => write!(f, "Too close to the edge of the sector"),
            Self::AsteroidBelt(_) => write!(
                f,
                "Too close to the asteroid belt, mine all of its asteroids first"
            ),
            Self::TooCloseTo(_) => write!(f, "Too close to something else"),
        }
    }
}

impl ConstructionSitePositions<'_, '_> {
    /// Whether this faction may build a station here.
    pub fn validate(
        &self,
        faction: PersistentFactionId,
        position: &LocalHexPosition,
    ) -> Result<(), ConstructionSitePositionError> {
        let (sector, size) = self.find_sector(position)?;

        // That comes first because nobody should claim the sector just to find out about this
        if self.sectors_with_asteroids.contains(sector.into())
            && !(self.upgrades).is_active(sector, UpgradeEffect::RemoveAsteroids)
        {
            return Err(ConstructionSitePositionError::Asteroids);
        }
        if self.ownership.owner_of(sector) != Some(faction) {
            return Err(ConstructionSitePositionError::SectorIsNotOurs);
        }
        self.check_space(sector, size, position)
    }

    /// Whether there could be an [EvilGate] here. Just like all other gates, asteroids don't bother it.
    pub fn validate_evil_gate(
        &self,
        position: &LocalHexPosition,
    ) -> Result<(), ConstructionSitePositionError> {
        let (sector, size) = self.find_sector(position)?;
        if self.ownership.owner_of(sector).is_some() {
            return Err(ConstructionSitePositionError::SectorIsNotNeutral);
        }
        self.check_space(sector, size, position)
    }

    fn find_sector(
        &self,
        position: &LocalHexPosition,
    ) -> Result<(SectorEntity, SectorSize), ConstructionSitePositionError> {
        self.sector_ids
            .get_entity(&position.sector)
            .and_then(|x| Some((*x, self.sectors.get((*x).into()).ok()?.size)))
            .filter(|(_, size)| {
                self.map_layout
                    .is_within_sector(*size, position.local_position)
            })
            .ok_or(ConstructionSitePositionError::NotWithinSector)
    }

    /// Whether there's enough space around this position.
    fn check_space(
        &self,
        sector: SectorEntity,
        size: SectorSize,
        position: &LocalHexPosition,
    ) -> Result<(), ConstructionSitePositionError> {
        // TODO: Add a definitive marker component for orbit mechanics rather than just checking the star. That way we could easily orbit other things in the future!
        let has_orbit_mechanics = self.sectors_with_celestials.contains(sector.into());
        if self.is_too_close_to_edge(size, position, has_orbit_mechanics) {
            return Err(ConstructionSitePositionError::TooCloseToSectorEdge);
        }

        if let Ok(belt) = self.asteroid_belts.get(sector.into())
            && belt.area().is_too_close_to(position.local_position)
        {
            return Err(ConstructionSitePositionError::AsteroidBelt(belt.area()));
        }

        let conflicts: Vec<_> = self
            .obstacles
            .iter()
            .filter(|(x, _)| x.sector == sector)
            .map(|(x, kind)| Obstacle::new(x.local_position, kind))
            .filter(|x| x.is_too_close_to(position.local_position))
            .collect();
        if conflicts.is_empty() {
            Ok(())
        } else {
            Err(ConstructionSitePositionError::TooCloseTo(conflicts))
        }
    }

    fn is_too_close_to_edge(
        &self,
        size: SectorSize,
        position: &LocalHexPosition,
        has_orbit_mechanics: bool,
    ) -> bool {
        if has_orbit_mechanics {
            // It's going to move along with everything else, so there needs to be enough space all around the center
            return position.local_position.length() > size.max_orbit_radius();
        }

        self.map_layout.edges_of(size).iter().any(|edge| {
            geometry::intersect_line_with_circle(
                edge[0],
                edge[1],
                position.local_position,
                constants::MINIMUM_DISTANCE_BETWEEN_STATIONS,
            )
        })
    }
}

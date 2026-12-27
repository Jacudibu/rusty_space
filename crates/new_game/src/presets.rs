use common::types::map_settings::{
    ClusterSettings, MapSettings, OreSettings, Percentage, SectorShares,
};
use game_data::AsteroidManifest;

/// A good start for everyone who doesn't want to think about every single setting.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MapPreset {
    Standard,
    /// There's a lot of everything, and it's close by.
    Rich,
    /// Whatever players need is further away, and there's less of it.
    Sparse,
}

impl MapPreset {
    pub const ALL: [Self; 3] = [Self::Standard, Self::Rich, Self::Sparse];

    pub fn name(&self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Rich => "Rich",
            Self::Sparse => "Sparse",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::Standard => "A bit of everything",
            Self::Rich => "Fields are bigger and full of ore, and it's cheaper to open a gate",
            Self::Sparse => "Lots of empty space, and there isn't much ore in between",
        }
    }

    /// The same settings for every single ore.
    pub fn settings(&self, asteroids: &AsteroidManifest) -> MapSettings {
        let for_all_ores = |density, richness| {
            let settings = OreSettings {
                density: Percentage(density),
                richness: Percentage(richness),
                ..Default::default()
            };
            let ores = asteroids.iter().map(|(_, x)| x.material);
            ores.map(|ore| (ore, settings)).collect()
        };
        match self {
            Self::Standard => MapSettings {
                ores: for_all_ores(100, 100),
                ..Default::default()
            },
            Self::Rich => MapSettings {
                sectors: SectorShares {
                    asteroid_fields: 50,
                    star_systems: 45,
                    empty: 5,
                },
                gate_cost: Percentage(50),
                ores: for_all_ores(150, 200),
                ..Default::default()
            },
            Self::Sparse => MapSettings {
                sectors: SectorShares {
                    asteroid_fields: 30,
                    star_systems: 25,
                    empty: 45,
                },
                clusters: ClusterSettings {
                    size: 3,
                    min_size: 1,
                    distance: 2,
                },
                ores: for_all_ores(50, 50),
                ..Default::default()
            },
        }
    }
}

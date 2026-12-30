//! Turns everything players decide before a game starts into a short text, so that they are able to share it with each other.

use crate::settings::{MAX_SHIPS_PER_KIND, MAX_STATIONS_PER_KIND, NewGameSettings, StartingBase};
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use common::types::map_settings::{
    BeltFrequency, ClusterSettings, GateFrequency, MapSettings, OreSettings, Percentage,
    SectorShares,
};
use game_data::{AsteroidManifest, ItemId};
use std::fmt::{Display, Formatter};
use std::ops::RangeInclusive;

/// Makes it easy to recognize them, and to notice if a part of it is missing.
const START: &str = ">>>";
const END: &str = "<<<";
/// Has to change whenever [NewGameSettings] or anything inside of it does, including the order of its fields. Everything that comes after it might look different.
const VERSION: u8 = 1;
const CHECKSUM_LENGTH: usize = 2;

/// All percentages of a map have to be in one of these ranges.
const CHANCE: RangeInclusive<u32> = 0..=100;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum InvalidExchangeString {
    /// It's something else, or a part of it is missing.
    Incomplete,
    /// Somebody has changed it, or something went wrong while it was copied.
    Damaged,
    OtherVersion,
}

impl Display for InvalidExchangeString {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Incomplete => write!(f, "It has to start with {START} and end with {END}"),
            Self::Damaged => write!(f, "There's a mistake somewhere in there"),
            Self::OtherVersion => write!(f, "It's from another version of the game"),
        }
    }
}

impl std::error::Error for InvalidExchangeString {}

/// The same settings always lead to the same text.
pub fn export_settings(settings: &NewGameSettings) -> String {
    let mut bytes = vec![VERSION];
    let content = postcard::to_stdvec(settings);
    bytes.extend(content.expect("These are only numbers, so there's nothing that could fail"));
    bytes.extend(checksum(&bytes));
    format!("{START}{}{END}", STANDARD_NO_PAD.encode(bytes))
}

/// Whitespace doesn't matter, because some chats add line breaks to long words.
///
/// It might come from somebody else, so everything is limited to what players are able to choose on their own. The result
/// contains exactly the ores, ships and stations we know, even if the other one has different data files.
pub fn import_settings(
    text: &str,
    asteroids: &AsteroidManifest,
) -> Result<NewGameSettings, InvalidExchangeString> {
    let text: String = text.split_whitespace().collect();
    let text = text.strip_prefix(START).and_then(|x| x.strip_suffix(END));
    let text = text.ok_or(InvalidExchangeString::Incomplete)?;
    let bytes = STANDARD_NO_PAD.decode(text);
    let bytes = bytes.map_err(|_| InvalidExchangeString::Damaged)?;
    let (bytes, expected_checksum) = bytes
        .split_last_chunk::<CHECKSUM_LENGTH>()
        .ok_or(InvalidExchangeString::Damaged)?;
    if checksum(bytes) != *expected_checksum {
        return Err(InvalidExchangeString::Damaged);
    }
    let Some((&VERSION, content)) = bytes.split_first() else {
        return Err(InvalidExchangeString::OtherVersion);
    };
    let Ok((NewGameSettings { seed, map, base }, [])) = postcard::take_from_bytes(content) else {
        return Err(InvalidExchangeString::Damaged);
    };
    let ores = asteroids.iter().map(|(_, x)| x.material);
    Ok(NewGameSettings {
        seed,
        map: limit_map(map, ores),
        base: limit_base(base),
    })
}

/// Without any `..`, so nobody forgets about new settings.
fn limit_map(map: MapSettings, known_ores: impl Iterator<Item = ItemId>) -> MapSettings {
    let clamp = |x: Percentage, range: RangeInclusive<u32>| {
        Percentage(x.0.clamp(*range.start(), *range.end()))
    };
    let clamp_ore = |x: OreSettings| {
        let OreSettings {
            frequency,
            density,
            richness,
        } = x;
        OreSettings {
            frequency: clamp(frequency, OreSettings::RANGE),
            density: clamp(density, OreSettings::RANGE),
            richness: clamp(richness, OreSettings::RANGE),
        }
    };
    let ores = known_ores.map(|x| (x, clamp_ore(map.ore(x)))).collect();
    let MapSettings {
        sectors,
        belt_frequency: BeltFrequency(belt_frequency),
        clusters,
        gate_frequency: GateFrequency(gate_frequency),
        gate_cost,
        ores: _,
    } = map;
    MapSettings {
        sectors: limit_shares(sectors),
        belt_frequency: BeltFrequency(clamp(belt_frequency, CHANCE)),
        clusters: ClusterSettings::clamped(clusters),
        gate_frequency: GateFrequency(clamp(gate_frequency, CHANCE)),
        gate_cost: clamp(gate_cost, MapSettings::GATE_COSTS),
        ores,
    }
}

/// There's one slider for each kind, always in the same order.
fn limit_base(base: StartingBase) -> StartingBase {
    let StartingBase { ships, stations } = StartingBase::default();
    StartingBase {
        ships: limit_amounts(ships, &base.ships, MAX_SHIPS_PER_KIND),
        stations: limit_amounts(stations, &base.stations, MAX_STATIONS_PER_KIND),
    }
}

/// Whatever is missing stays missing, so there are zero of it.
fn limit_amounts<T: Copy + PartialEq>(
    known: Vec<(T, u32)>,
    amounts: &[(T, u32)],
    max: u32,
) -> Vec<(T, u32)> {
    let amount_of = |kind| {
        let amount = amounts.iter().find(|x| x.0 == kind);
        amount.map_or(0, |x| x.1.min(max))
    };
    let known = known.into_iter();
    known.map(|(kind, _)| (kind, amount_of(kind))).collect()
}

/// The sliders only work if they add up.
fn limit_shares(shares: SectorShares) -> SectorShares {
    let total = [shares.asteroid_fields, shares.star_systems, shares.empty]
        .into_iter()
        .try_fold(0_u32, u32::checked_add);
    if total == Some(100) {
        shares
    } else {
        SectorShares::default()
    }
}

/// Finds typos, but doesn't keep anyone from changing something on purpose. That'd be fine as well.
fn checksum(bytes: &[u8]) -> [u8; CHECKSUM_LENGTH] {
    // FNV-1a, the same one that's used for our ids
    let hash = bytes.iter().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    });
    ((hash >> 16) as u16 ^ hash as u16).to_le_bytes()
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{StartingShip, StartingStation};
    use game_data::{
        AsteroidData, COPPER_ASTEROID_ID, COPPER_ORE_ITEM_ID, IRON_ASTEROID_ID, IRON_ORE_ITEM_ID,
    };
    use rstest::rstest;
    use std::path::PathBuf;

    const EXAMPLE: &str = ">>>ASoUHjIMBQcitwQC97bChdTayvk8tAG1AbYB8pv/nc3qzqyTASgpKgUAZAFlAmYDZwRoBQAAAQECAgMABAFaIw<<<";

    fn asteroids() -> AsteroidManifest {
        let asteroid = |material| AsteroidData {
            name: String::new(),
            material,
            amount: 0..1,
            frequency: 100,
            sprite: PathBuf::new(),
        };
        AsteroidManifest::from_iter([
            (IRON_ASTEROID_ID, asteroid(IRON_ORE_ITEM_ID)),
            (COPPER_ASTEROID_ID, asteroid(COPPER_ORE_ITEM_ID)),
        ])
    }

    /// Every single value is different from the default, and from all the others next to it.
    fn unusual_map() -> MapSettings {
        let ore = |x| OreSettings {
            frequency: Percentage(x),
            density: Percentage(x + 1),
            richness: Percentage(x + 2),
        };
        MapSettings {
            sectors: SectorShares {
                asteroid_fields: 20,
                star_systems: 30,
                empty: 50,
            },
            belt_frequency: BeltFrequency(Percentage(12)),
            clusters: ClusterSettings {
                min_size: 5,
                max_size: 7,
            },
            gate_frequency: GateFrequency(Percentage(34)),
            gate_cost: Percentage(567),
            ores: [(IRON_ORE_ITEM_ID, ore(40)), (COPPER_ORE_ITEM_ID, ore(180))].into(),
        }
    }

    fn unusual_settings(seed: u64) -> NewGameSettings {
        let mut base = StartingBase::default();
        for (i, (_, amount)) in base.ships.iter_mut().enumerate() {
            *amount = 100 + i as u32;
        }
        for (i, (_, amount)) in base.stations.iter_mut().enumerate() {
            *amount = i as u32 % 3;
        }
        NewGameSettings {
            seed,
            map: unusual_map(),
            base,
        }
    }

    #[rstest]
    #[case::small(0)]
    #[case::large(u64::MAX)]
    fn nothing_gets_lost(#[case] seed: u64) {
        let settings = unusual_settings(seed);
        let text = export_settings(&settings);
        assert_eq!(Ok(settings), import_settings(&text, &asteroids()));
    }

    /// Players keep these, so they have to work for as long as the version stays the same. If this fails, increase
    /// [VERSION] and replace the example.
    #[test]
    fn the_format_never_changes_without_a_new_version() {
        assert_eq!(EXAMPLE, export_settings(&unusual_settings(42)));
        assert_eq!(1, VERSION);
    }

    #[test]
    fn whitespace_does_not_matter() {
        let text = export_settings(&unusual_settings(42));
        let (start, end) = text.split_at(20);
        let text = format!(" {start}\r\n{end}\n");
        assert_eq!(
            Ok(unusual_settings(42)),
            import_settings(&text, &asteroids())
        );
    }

    #[test]
    fn mistakes_are_noticed() {
        let text = export_settings(&unusual_settings(42));
        let import = |text: &str| import_settings(text, &asteroids());
        for text in [
            "",
            "42",
            ">>>",
            ">>><<",
            &text[1..],
            &text[..text.len() - 1],
        ] {
            assert_eq!(Err(InvalidExchangeString::Incomplete), import(text));
        }
        for text in [">>><<<", ">>>AAAA<<<", ">>>äöü<<<"] {
            assert_eq!(Err(InvalidExchangeString::Damaged), import(text));
        }
        for i in START.len()..text.len() - END.len() {
            let mut missing = text.clone();
            missing.remove(i);
            assert_eq!(Err(InvalidExchangeString::Damaged), import(&missing));

            let mut changed = text.clone();
            let other = if &text[i..=i] == "A" { "B" } else { "A" };
            changed.replace_range(i..=i, other);
            assert_eq!(Err(InvalidExchangeString::Damaged), import(&changed));
        }
    }

    #[test]
    fn other_versions_are_recognized() {
        let mut bytes = vec![VERSION + 1, 1, 2, 3];
        bytes.extend(checksum(&bytes));
        let text = format!("{START}{}{END}", STANDARD_NO_PAD.encode(bytes));
        let result = import_settings(&text, &asteroids());
        assert_eq!(Err(InvalidExchangeString::OtherVersion), result);
    }

    /// Nobody is able to choose any of this in the menu.
    #[test]
    fn everything_is_limited() {
        let too_much = Percentage(u32::MAX);
        let unknown_ore = ItemId::from_name("unknown_ore_item");
        let ore = OreSettings {
            frequency: too_much,
            density: Percentage(0),
            richness: Percentage(300),
        };
        let map = MapSettings {
            sectors: SectorShares {
                asteroid_fields: u32::MAX,
                star_systems: 1,
                empty: 100,
            },
            belt_frequency: BeltFrequency(too_much),
            clusters: ClusterSettings {
                min_size: 1,
                max_size: 1000,
            },
            gate_frequency: GateFrequency(too_much),
            gate_cost: Percentage(0),
            ores: [(unknown_ore, ore), (IRON_ORE_ITEM_ID, ore)].into(),
        };
        let iron = OreSettings {
            frequency: Percentage(200),
            density: Percentage(25),
            richness: Percentage(200),
        };
        let base = StartingBase {
            ships: vec![(StartingShip::Trader, u32::MAX)],
            stations: vec![
                (StartingStation::Shipyard, 1),
                (StartingStation::Forge, u32::MAX),
            ],
        };
        let expected = MapSettings {
            sectors: SectorShares::default(),
            belt_frequency: BeltFrequency(Percentage(100)),
            clusters: ClusterSettings {
                min_size: 2,
                max_size: 8,
            },
            gate_frequency: GateFrequency(Percentage(100)),
            gate_cost: Percentage(10),
            ores: [
                (IRON_ORE_ITEM_ID, iron),
                (COPPER_ORE_ITEM_ID, OreSettings::default()),
            ]
            .into(),
        };
        let settings = NewGameSettings {
            seed: 42,
            map,
            base,
        };
        let imported = import_settings(&export_settings(&settings), &asteroids()).unwrap();
        assert_eq!((42, expected), (imported.seed, imported.map));

        let StartingBase { ships, stations } = imported.base;
        let kinds = StartingBase::default();
        assert_eq!(kinds.ships.len(), ships.len());
        assert_eq!(kinds.stations.len(), stations.len());
        let amounts = |x: &[u32]| x.iter().copied().filter(|x| *x > 0).collect::<Vec<_>>();
        let ships: Vec<_> = ships.iter().map(|x| x.1).collect();
        let stations: Vec<_> = stations.iter().map(|x| x.1).collect();
        assert_eq!(vec![MAX_SHIPS_PER_KIND], amounts(&ships));
        assert_eq!(vec![MAX_STATIONS_PER_KIND, 1], amounts(&stations));
    }
}

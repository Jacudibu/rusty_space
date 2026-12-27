use serde::Deserialize;
use std::fmt::{Display, Formatter};

/// How advanced a station module is. Modules of one tier are able to make everything it takes to build the next one.
///
/// See `docs/design/items_and_progression.md`.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    T0,
    T1,
    T2,
}

impl Tier {
    pub const ALL: [Self; 3] = [Self::T0, Self::T1, Self::T2];

    pub fn name(&self) -> &'static str {
        match self {
            Self::T0 => "Makeshift",
            Self::T1 => "Standard",
            Self::T2 => "Advanced",
        }
    }
}

/// The short version of it, which fits behind the name of a module.
impl Display for Tier {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::T0 => write!(f, "T0"),
            Self::T1 => write!(f, "T1"),
            Self::T2 => write!(f, "T2"),
        }
    }
}

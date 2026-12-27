use serde::Deserialize;
use std::fmt::{Display, Formatter};

/// How advanced a station module is. Modules of one tier are able to make everything it takes to build the next one.
///
/// See `docs/design/items_and_progression.md`.
#[derive(Deserialize, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    T0,
    T1,
}

impl Tier {
    pub const ALL: [Self; 2] = [Self::T0, Self::T1];

    pub fn name(&self) -> &'static str {
        match self {
            Self::T0 => "Makeshift",
            Self::T1 => "Standard",
        }
    }
}

/// The short version of it, which fits behind the name of a module.
impl Display for Tier {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::T0 => write!(f, "T0"),
            Self::T1 => write!(f, "T1"),
        }
    }
}

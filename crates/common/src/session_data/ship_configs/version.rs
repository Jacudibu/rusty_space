use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

pub const INITIAL_VERSION: Version = Version { version: 1 };

/// Later ones are always greater than earlier ones.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash, Serialize, Deserialize)]
pub struct Version {
    version: u32,
}

impl Version {
    #[must_use]
    pub fn next(&self) -> Self {
        Self {
            version: self.version + 1,
        }
    }
}

impl Default for Version {
    fn default() -> Self {
        INITIAL_VERSION
    }
}

impl Display for Version {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.version.fmt(f)
    }
}

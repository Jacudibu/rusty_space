use game_data::{BayKind, ItemData};

/// Splits up space between the different kinds of cargo bays.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct CargoSpace {
    /// Takes everything, including whatever doesn't fit into the others anymore.
    pub everything: u32,
    /// Only takes ore.
    pub ore: u32,
    /// Only takes gas.
    pub gas: u32,
}

impl CargoSpace {
    /// The bay that's going to be filled first.
    pub fn preferred_bay_of(item: &ItemData) -> BayKind {
        match (item.is_ore, item.is_gas) {
            (true, _) => BayKind::Ore,
            (_, true) => BayKind::Gas,
            _ => BayKind::Everything,
        }
    }

    pub fn of(&self, kind: BayKind) -> u32 {
        match kind {
            BayKind::Everything => self.everything,
            BayKind::Ore => self.ore,
            BayKind::Gas => self.gas,
        }
    }

    pub fn of_mut(&mut self, kind: BayKind) -> &mut u32 {
        match kind {
            BayKind::Everything => &mut self.everything,
            BayKind::Ore => &mut self.ore,
            BayKind::Gas => &mut self.gas,
        }
    }

    /// All kinds of bays taken together.
    pub fn total(&self) -> u32 {
        self.everything
            .saturating_add(self.ore)
            .saturating_add(self.gas)
    }
}

/// Without any special bays.
impl From<u32> for CargoSpace {
    fn from(everything: u32) -> Self {
        Self {
            everything,
            ..Self::default()
        }
    }
}

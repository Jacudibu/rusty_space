use bevy::prelude::Resource;
use serde::Deserialize;
use std::collections::HashSet;

/// What clusters of sectors might be called. Everything inside of them is named after that.
///
/// There's a single file with all of them, and their order doesn't matter to players.
#[derive(Resource, Deserialize, Clone, Debug, PartialEq)]
#[serde(transparent)]
pub struct ClusterNames(Vec<String>);

impl ClusterNames {
    pub(crate) const FILE: &'static str = "cluster_names.ron";

    /// There's always at least one, and all of them are different.
    pub fn as_slice(&self) -> &[String] {
        &self.0
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.0.is_empty() {
            return Err("There has to be at least one name");
        }
        if self.0.iter().any(|x| x.is_empty() || x.trim() != x) {
            return Err("There's a name which is empty, or has a space at its start or end");
        }
        let names: HashSet<_> = self.0.iter().map(|x| x.to_lowercase()).collect();
        if names.len() != self.0.len() {
            return Err("There's a name that's in there more than once");
        }
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::fine(&["Rigel", "Vega"], true)]
    #[case::nothing(&[], false)]
    #[case::empty(&["Rigel", ""], false)]
    #[case::space(&["Rigel "], false)]
    #[case::twice(&["Rigel", "Vega", "rigel"], false)]
    fn names_have_to_be_unique(#[case] names: &[&str], #[case] is_valid: bool) {
        let names = ClusterNames(names.iter().map(|x| x.to_string()).collect());
        assert_eq!(is_valid, names.validate().is_ok());
    }
}

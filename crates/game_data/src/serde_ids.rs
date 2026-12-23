//! Data files reference other entries by their name rather than their hashed [Id], as nobody wants to write (or read) those.

use leafwing_manifest::identifier::Id;
use serde::{Deserialize, Deserializer};

pub fn id_from_name<'de, D: Deserializer<'de>, T>(deserializer: D) -> Result<Id<T>, D::Error> {
    let name = String::deserialize(deserializer)?;
    Ok(Id::from_name(&name))
}

pub fn ids_from_names<'de, D: Deserializer<'de>, T>(
    deserializer: D,
) -> Result<Vec<Id<T>>, D::Error> {
    let names = Vec::<String>::deserialize(deserializer)?;
    Ok(names.iter().map(|x| Id::from_name(x)).collect())
}

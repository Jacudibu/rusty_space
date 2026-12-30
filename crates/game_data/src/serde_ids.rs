//! Data files reference other entries by their file name rather than their hashed [Id], as nobody wants to write (or read) those.

use crate::Id;
use serde::{Deserialize, Deserializer};

pub fn id_from_name<'de, D: Deserializer<'de>, T>(deserializer: D) -> Result<Id<T>, D::Error> {
    let name = String::deserialize(deserializer)?;
    Ok(Id::from_name(&name))
}

pub fn optional_id_from_name<'de, D: Deserializer<'de>, T>(
    deserializer: D,
) -> Result<Option<Id<T>>, D::Error> {
    id_from_name(deserializer).map(Some)
}

pub fn ids_from_names<'de, D: Deserializer<'de>, T>(
    deserializer: D,
) -> Result<Vec<Id<T>>, D::Error> {
    let names = Vec::<String>::deserialize(deserializer)?;
    Ok(names.iter().map(|x| Id::from_name(x)).collect())
}

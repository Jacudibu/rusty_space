//! Colors look the same in data files as they do in any graphics program, for example "#ff8800".

use bevy::color::{Color, Srgba};
use serde::de::Error;
use serde::{Deserialize, Deserializer};

pub fn color_from_hex<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Color, D::Error> {
    let hex = String::deserialize(deserializer)?;
    let color = Srgba::hex(&hex).map_err(|error| {
        Error::custom(format!(
            r##""{hex}" isn't a color like "#ff8800": {error}"##
        ))
    })?;
    Ok(color.into())
}

/// Images are drawn in white, so that's what they look like without any color.
pub fn white() -> Color {
    Color::WHITE
}

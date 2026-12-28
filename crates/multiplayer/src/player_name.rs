use bevy::prelude::Resource;

/// Everybody has to fit into the list of players.
pub const MAX_NAME_LENGTH: usize = 20;

/// For everyone who doesn't have a name.
const DEFAULT_NAME: &str = "Player";

/// What we'd like to be called by everyone else. Empty until the player has chosen something.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct PlayerName(pub String);

/// Others may send us anything, but it's going to be a part of our UI.
pub(crate) fn clean_name(name: &str) -> String {
    let name = name.replace(char::is_control, " ");
    let name: String = name.trim().chars().take(MAX_NAME_LENGTH).collect();
    if name.is_empty() {
        DEFAULT_NAME.into()
    } else {
        name
    }
}

/// Adds a number if somebody else already has that name.
pub(crate) fn make_unique(name: String, is_taken: impl Fn(&str) -> bool) -> String {
    let mut result = name.clone();
    let mut number = 1;
    while is_taken(&result) {
        number += 1;
        result = format!("{name} ({number})");
    }
    result
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::regular("Anna", "Anna")]
    #[case::spaces("  Anna B ", "Anna B")]
    #[case::multiple_lines("Anna\nB", "Anna B")]
    #[case::too_long("ÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄ", "ÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄÄ")]
    #[case::nothing("", DEFAULT_NAME)]
    #[case::nothing_visible(" \n ", DEFAULT_NAME)]
    fn names_fit_into_the_ui(#[case] name: &str, #[case] expected: &str) {
        assert_eq!(expected, clean_name(name));
    }

    #[test]
    fn nobody_has_the_same_name() {
        let taken = ["Anna", "Anna (2)", "Ben"];
        for (name, expected) in [("Anna", "Anna (3)"), ("Ben", "Ben (2)"), ("Cleo", "Cleo")] {
            let actual = make_unique(name.into(), |x| taken.contains(&x));
            assert_eq!(expected, actual);
        }
    }
}

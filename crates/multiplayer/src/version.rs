use crate::checksum::Fnv1a;
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::fs::read_dir;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::Path;

/// Everyone calculates the universe on their own, so all of them need to use the same rules.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct GameVersion {
    /// Should be a different one whenever somebody has changed the code.
    pub name: String,
    /// The checksum of all data files.
    pub game_data: u64,
}

impl GameVersion {
    pub fn new(name: impl Into<String>, data_directory: &Path) -> io::Result<Self> {
        let mut hasher = Fnv1a::default();
        hash_data_files(data_directory, "", &mut hasher)?;
        Ok(Self {
            name: name.into(),
            game_data: hasher.finish(),
        })
    }

    /// We are the host, and somebody with that version would like to join.
    ///
    /// # Returns
    /// What they have to do in order to play with us, or nothing if everything is fine.
    pub(crate) fn find_problem(&self, theirs: &Self) -> Option<String> {
        if self.name != theirs.name {
            Some(format!(
                "The host uses version {} of the game, and you have {}.",
                self.name, theirs.name
            ))
        } else if self.game_data != theirs.game_data {
            Some("Your files in assets/data are different from those of the host.".into())
        } else {
            None
        }
    }
}

/// The names in the checksum are relative to the data directory, as everyone has a different one.
fn hash_data_files(directory: &Path, parent: &str, hasher: &mut Fnv1a) -> io::Result<()> {
    let mut entries = read_dir(directory)?.collect::<io::Result<Vec<_>>>()?;
    // Every file system has its own opinion about the order
    entries.sort_by_key(|x| x.file_name());

    for entry in entries {
        let path = entry.path();
        let name = format!("{parent}/{}", entry.file_name().to_string_lossy());
        if path.is_dir() {
            hash_data_files(&path, &name, hasher)?;
        } else if path.extension() == Some(OsStr::new("ron")) {
            // On Windows, Git might use other line endings than everywhere else
            let content = std::fs::read_to_string(&path)?.replace("\r\n", "\n");
            (name, content).hash(hasher);
        }
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use std::fs::{create_dir_all, remove_dir_all, write};

    fn checksum(name: &str, files: &[(&str, &str)]) -> u64 {
        let name = format!("rusty_space_version_{name}_{}", std::process::id());
        let directory = std::env::temp_dir().join(name);
        for (file, content) in files {
            let file = directory.join(file);
            create_dir_all(file.parent().unwrap()).unwrap();
            write(file, content).unwrap();
        }
        let result = GameVersion::new("", &directory).unwrap().game_data;
        remove_dir_all(directory).unwrap();
        result
    }

    #[test]
    fn checksums_only_depend_on_what_is_inside_the_data_files() {
        let files = [("items/ore.ron", "(\n)"), ("ships/miner.ron", "(size: 1)")];
        let expected = checksum("original", &files);

        let same = [
            ("ships/miner.ron", "(size: 1)"),
            ("items/ore.ron", "(\r\n)"),
            ("items/ore.ron.bak", "Created by an editor"),
        ];
        assert_eq!(expected, checksum("same", &same));

        for (name, different) in [
            ("content", ("ships/miner.ron", "(size: 2)")),
            ("name", ("ships/digger.ron", "(size: 1)")),
            ("folder", ("items/miner.ron", "(size: 1)")),
        ] {
            assert_ne!(expected, checksum(name, &[files[0], different]), "{name}");
        }
    }
}

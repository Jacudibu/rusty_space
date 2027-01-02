//! Reads and writes save files: A header containing the version, followed by the [UniverseSaveData] in RON.

use crate::data::UniverseSaveData;
use ron::ser::PrettyConfig;
use std::fmt::{Display, Formatter};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::{fs, io};

/// Needs to be increased whenever something within [crate::data] changes.
/// There are no migrations yet, so files with any other version are rejected.
pub const SAVE_FILE_VERSION: u32 = 56;

const HEADER: &str = "rusty_space save file, version ";

#[derive(Debug)]
pub enum SaveFileError {
    Io(io::Error),
    NotASaveFile,
    UnsupportedVersion(u32),
    /// The version is fine, but the content isn't.
    InvalidContent(String),
}

impl Display for SaveFileError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) if error.kind() == io::ErrorKind::NotFound => {
                f.write_str("There is no save file")
            }
            Self::Io(error) => write!(f, "{error}"),
            Self::NotASaveFile => f.write_str("This is not a save file"),
            Self::UnsupportedVersion(version) => write!(
                f,
                "This file was created by a different version of the game (its save version is {version}, but only {SAVE_FILE_VERSION} is supported)"
            ),
            Self::InvalidContent(error) => write!(f, "The save file is damaged: {error}"),
        }
    }
}

impl std::error::Error for SaveFileError {}

impl From<io::Error> for SaveFileError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Creates or replaces the file at the given path. Whatever has been there before remains untouched if anything goes wrong.
pub fn write(path: &Path, data: &UniverseSaveData) -> Result<(), SaveFileError> {
    write_content(path, |writer| {
        ron::Options::default().to_io_writer(writer, data)
    })
}

/// Same as [write], but every value gets its own line. That's larger, but makes it possible to compare two files.
pub fn write_readable(path: &Path, data: &UniverseSaveData) -> Result<(), SaveFileError> {
    write_content(path, |writer| {
        let config = PrettyConfig::default().struct_names(true);
        ron::Options::default().to_io_writer_pretty(writer, data, config)
    })
}

fn write_content(
    path: &Path,
    write_data: impl FnOnce(&mut BufWriter<File>) -> ron::Result<()>,
) -> Result<(), SaveFileError> {
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)?;
    }

    let temporary_path = path.with_extension("tmp");
    let mut writer = BufWriter::new(File::create(&temporary_path)?);
    writeln!(writer, "{HEADER}{SAVE_FILE_VERSION}")?;
    write_data(&mut writer).map_err(|x| SaveFileError::InvalidContent(x.to_string()))?;
    writer
        .into_inner()
        .map_err(|x| x.into_error())?
        .sync_all()?;

    fs::rename(&temporary_path, path)?;
    Ok(())
}

pub fn read(path: &Path) -> Result<UniverseSaveData, SaveFileError> {
    let content = match fs::read_to_string(path) {
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            return Err(SaveFileError::NotASaveFile);
        }
        content => content?,
    };

    // The version has to be verified first, as there's no way to tell how other versions look like.
    let (header, content) = content
        .split_once('\n')
        .ok_or(SaveFileError::NotASaveFile)?;
    let version = header
        .strip_prefix(HEADER)
        .and_then(|x| x.trim_end().parse().ok())
        .ok_or(SaveFileError::NotASaveFile)?;
    if version != SAVE_FILE_VERSION {
        return Err(SaveFileError::UnsupportedVersion(version));
    }

    ron::from_str(content).map_err(|x| SaveFileError::InvalidContent(x.to_string()))
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::data::SessionSaveData;
    use common::types::universe_seed::UniverseSeed;
    use std::path::PathBuf;
    use std::time::Duration;

    /// Every test uses its own file, as they are executed at the same time.
    struct TestFile(PathBuf);

    impl TestFile {
        fn new(name: &str) -> Self {
            let directory = format!("rusty_space_{name}_{}", std::process::id());
            Self(std::env::temp_dir().join(directory).join("save.ron"))
        }

        fn with_content(name: &str, content: &[u8]) -> Self {
            let result = Self::new(name);
            fs::create_dir_all(result.0.parent().unwrap()).unwrap();
            fs::write(&result.0, content).unwrap();
            result
        }
    }

    impl Drop for TestFile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    fn create_data(tick: u32) -> UniverseSaveData {
        UniverseSaveData {
            session: SessionSaveData {
                simulation_time: Duration::from_millis(tick as u64 * 100),
                tick,
                seed: UniverseSeed::from_seed(42),
                map_settings: Default::default(),
                next_ids: Default::default(),
                factions: Vec::new(),
                players: Vec::new(),
                local_player_faction: None,
                fleets: Default::default(),
                wars: Default::default(),
                ship_templates: Vec::new(),
            },
            sectors: Vec::new(),
            gate_pairs: Vec::new(),
            unexplored_gates: Vec::new(),
            evil_gates: Vec::new(),
            stations: Vec::new(),
            ships: Vec::new(),
            cargo_crates: Vec::new(),
            wrecks: Vec::new(),
        }
    }

    #[test]
    fn existing_files_are_replaced() {
        let file = TestFile::new("replace");

        for (tick, write) in [(5, write as fn(&_, &_) -> _), (10, write_readable)] {
            write(&file.0, &create_data(tick)).unwrap();
            assert_eq!(create_data(tick), read(&file.0).unwrap());
        }

        let files = fs::read_dir(file.0.parent().unwrap()).unwrap().count();
        assert_eq!(1, files, "There shouldn't be any temporary files left");
    }

    #[test]
    fn other_versions_are_rejected() {
        let file = TestFile::with_content("version", format!("{HEADER}0\n(what: ever)").as_bytes());
        assert!(matches!(
            read(&file.0),
            Err(SaveFileError::UnsupportedVersion(0))
        ));
    }

    #[test]
    fn invalid_files_are_rejected() {
        let missing = TestFile::new("missing");
        assert!(matches!(read(&missing.0), Err(SaveFileError::Io(_))));

        for (name, content) in [
            ("empty", &b""[..]),
            ("text", b"Hello there!\nThis is a text."),
            ("binary", &[0xFF, 0xD8, 0xFF, 0x00]),
        ] {
            let file = TestFile::with_content(name, content);
            assert!(
                matches!(read(&file.0), Err(SaveFileError::NotASaveFile)),
                "{name}"
            );
        }

        let file = TestFile::new("damaged");
        write(&file.0, &create_data(5)).unwrap();
        let content = fs::read(&file.0).unwrap();
        fs::write(&file.0, &content[..content.len() / 2]).unwrap();
        assert!(matches!(
            read(&file.0),
            Err(SaveFileError::InvalidContent(_))
        ));
    }
}

use bevy::prelude::BevyError;
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};
use std::path::{Path, PathBuf};

/// Images which are missing or can't be displayed, in alphabetical order.
/// All paths are relative to the asset directory, unless the image is used by our code.
#[derive(Debug)]
pub struct BrokenImages {
    asset_directory: PathBuf,
    images: BTreeMap<PathBuf, BrokenImage>,
}

#[derive(Debug)]
struct BrokenImage {
    reason: String,
    used_by: Vec<PathBuf>,
}

impl BrokenImages {
    pub(crate) fn new(asset_directory: &Path) -> Self {
        Self {
            asset_directory: asset_directory.into(),
            images: BTreeMap::new(),
        }
    }

    pub(crate) fn add(&mut self, image: &Path, used_by: &Path, error: BevyError) {
        let used_by = used_by
            .strip_prefix(&self.asset_directory)
            .unwrap_or(used_by);

        let image = self
            .images
            .entry(image.into())
            .or_insert_with(|| BrokenImage {
                reason: first_line(&error),
                used_by: Vec::new(),
            });
        // The same file might use it more than once
        if !image.used_by.iter().any(|x| x == used_by) {
            image.used_by.push(used_by.into());
            image.used_by.sort();
        }
    }

    pub(crate) fn into_result(self) -> Result<(), Self> {
        if self.images.is_empty() {
            Ok(())
        } else {
            Err(self)
        }
    }
}

/// Bevy adds a backtrace to its errors, which only leads to our own code and never to the actual problem.
fn first_line(error: &BevyError) -> String {
    let error = error.to_string();
    error.lines().next().unwrap_or_default().to_string()
}

impl Display for BrokenImages {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Some images in {} are missing or broken:",
            self.asset_directory.display()
        )?;
        for (path, image) in &self.images {
            write!(f, "\n- {}: {}", path.display(), image.reason)?;
            for used_by in &image.used_by {
                write!(f, "\n    used by {}", used_by.display())?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for BrokenImages {}

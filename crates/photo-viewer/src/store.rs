//! What the viewer remembers: how the user likes a slideshow. Nothing of any photo.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::ProjectDirs;

use crate::slides::Choices;

pub struct Store {
    file: PathBuf,
}

impl Store {
    /// The one of this user.
    pub fn of_user() -> Result<Self> {
        let project = ProjectDirs::from("", "", "photo-viewer");
        let project = project.context("this user has no home directory")?;
        Ok(Self::at(project.data_dir()))
    }

    fn at(dir: &Path) -> Self {
        Self {
            file: dir.join("settings.json"),
        }
    }

    pub fn choices(&self) -> Choices {
        let read = || -> Result<Choices> {
            match std::fs::read(&self.file) {
                Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(Choices::default()),
                Err(error) => Err(error.into()),
            }
        };
        read().unwrap_or_else(|error| {
            tracing::warn!(file = %self.file.display(), "cannot read settings: {error:#}");
            Choices::default()
        })
    }

    pub fn save(&self, choices: Choices) -> Result<()> {
        let write = || -> Result<()> {
            if let Some(dir) = self.file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            // To a file beside it first, so there is always a whole one.
            let new = self.file.with_extension("new");
            std::fs::write(&new, serde_json::to_vec_pretty(&choices)?)?;
            Ok(std::fs::rename(&new, &self.file)?)
        };
        write().with_context(|| format!("writing {}", self.file.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_stay() {
        let dir = std::env::temp_dir().join(format!("photo-viewer-store-{}", std::process::id()));
        let store = Store::at(&dir);
        assert_eq!(store.choices(), Choices::default());
        let choices = Choices {
            seconds: 15,
            shuffle: true,
            repeat: false,
        };
        store.save(choices).unwrap();
        assert_eq!(store.choices(), choices);
        std::fs::write(dir.join("settings.json"), "nonsense").unwrap();
        assert_eq!(store.choices(), Choices::default());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

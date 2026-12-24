//! Where the maps of a preview come from.

use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;
use std::io;
use std::path::PathBuf;

use directories::ProjectDirs;
use ql_zmq::servers;

use super::maps::{Place, Places, ServerMaps};
use crate::connections::SshTarget;
use crate::map::GameFolder;
use crate::ssh;

const FOLDER: &str = "maps";

/// Where the preview of a recording finds maps.
#[derive(Debug, Clone, Default)]
pub struct MapPlaces {
    /// The settings file of QL Deck, which remembers the chosen folder.
    pub settings: Option<PathBuf>,
    /// The directory for copies of the maps of servers.
    pub cache: Option<PathBuf>,
}

impl MapPlaces {
    /// The places of the current user.
    pub fn of_user() -> Self {
        let directories = ProjectDirs::from("", "", "ql_deck");
        Self {
            settings: directories
                .as_ref()
                .map(|directories| directories.config_dir().join("settings.toml")),
            cache: directories.map(|directories| directories.cache_dir().join("maps")),
        }
    }

    /// The folder of this machine that was chosen for maps.
    pub fn folder(&self) -> Option<PathBuf> {
        let document = servers::read_document(self.settings.as_deref()?).ok()?;
        document.get(FOLDER)?.as_str().map(PathBuf::from)
    }

    /// Remembers the folder of this machine with maps.
    pub fn set_folder(&self, folder: &std::path::Path) -> io::Result<()> {
        let settings = self.settings.as_deref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "there is no configuration directory",
            )
        })?;
        let mut document = servers::read_document(settings)?;
        document[FOLDER] = toml_edit::value(folder.to_string_lossy().as_ref());
        servers::write_private(settings, &document.to_string())
    }

    /// The chosen folder, then the server of the recording.
    pub(super) fn source(&self, server: Option<&SshTarget>) -> Places {
        let mut places: Vec<Box<dyn Place>> = Vec::new();
        if let Some(folder) = self.folder() {
            places.push(Box::new(GameFolder::new(folder)));
        }
        if let Some(server) = server {
            places.push(Box::new(ServerMaps::new(
                ssh::remote(server.clone()),
                &server.game,
                self.copies_of(server),
            )));
        }
        Places(places)
    }

    /// The directory for the copies of the maps of one game directory of a server.
    fn copies_of(&self, server: &SshTarget) -> Option<PathBuf> {
        let identity = format!(
            "{}_{}_{}",
            server.host,
            server.port.unwrap_or_default(),
            server.game
        );
        Some(
            self.cache
                .as_ref()?
                .join(ql_sqx::file_name_part(identity.chars())),
        )
    }
}

#[cfg(test)]
mod places_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn the_chosen_folder_is_remembered_and_searched_first() {
        let config = tempfile::tempdir().expect("a directory");
        let places = MapPlaces {
            settings: Some(config.path().join("ql_deck/settings.toml")),
            cache: None,
        };
        let server = SshTarget {
            host: "arena.invalid".into(),
            ..SshTarget::default()
        };
        assert_eq!(places.folder(), None);
        assert_eq!(places.source(Some(&server)).0.len(), 1);

        places
            .set_folder(std::path::Path::new("/games/quake"))
            .expect("saved");

        assert_eq!(places.folder(), Some("/games/quake".into()));
        assert_eq!(places.source(Some(&server)).0.len(), 2);
        assert_eq!(places.source(None).0.len(), 1);
    }

    #[test]
    fn every_game_directory_of_a_server_has_its_own_copies() {
        let places = MapPlaces {
            settings: None,
            cache: Some("cache".into()),
        };
        let server = |game: &str| SshTarget {
            host: "arena.invalid".into(),
            game: game.into(),
            ..SshTarget::default()
        };

        let copies = places.copies_of(&server("../qlds"));

        assert_eq!(
            copies,
            Some(PathBuf::from("cache").join("arena_invalid_0____qlds"))
        );
        assert_ne!(copies, places.copies_of(&server("other")));
        assert_eq!(MapPlaces::default().copies_of(&server("qlds")), None);
    }

    #[test]
    fn without_a_configuration_directory_nothing_is_saved() {
        let places = MapPlaces::default();

        assert!(places.set_folder(std::path::Path::new("maps")).is_err());
        assert!(places.source(None).0.is_empty());
    }
}

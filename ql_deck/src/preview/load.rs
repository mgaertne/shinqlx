//! Reads what a preview shows.

use alloc::{format, string::String, sync::Arc, vec::Vec};
use core::time::Duration;
use std::{fs::File, io, io::BufReader, path::PathBuf};

use derive_more::Display;
use ql_sqx::{
    ArchiveError, ArchiveReader, Team,
    scene::{Occurrence, Replay},
};

use super::{
    audio::{self, Announcer, Bank, Score},
    figures::appearance,
    icons::Icons,
    maps::Place,
};
use crate::{
    connections::SshTarget,
    demos::{Recording, RecordingSource, SourceError},
    map::{BspError, Geometry, MapError, MapName, Texture, Walls, textures},
    model::Library,
};

/// The recording a preview is asked for.
#[derive(Clone)]
pub(crate) struct PreviewRequest {
    pub(crate) source: Arc<dyn RecordingSource>,
    pub(crate) recording: Recording,
    /// The server the source reaches, which can also give maps.
    pub(crate) server: Option<SshTarget>,
}

/// When someone asked to keep the recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Asked {
    pub(super) at: Duration,
    pub(super) reason: String,
}

/// A recording with its map.
pub(super) struct Loaded {
    pub(super) replay: Replay,
    pub(super) geometry: Geometry,
    pub(super) walls: Walls,
    /// The pictures of the materials of the geometry.
    pub(super) textures: Vec<Option<Texture>>,
    /// Why the map is shown without some or all textures.
    pub(super) texture_problem: Option<String>,
    /// The models of players, weapons and projectiles, if any were found.
    pub(super) models: Option<Library>,
    /// Why there are no models.
    pub(super) model_problem: Option<String>,
    pub(super) sounds: Bank,
    /// The little pictures of the head-up display.
    pub(super) icons: Icons,
    /// What the announcer says before the rounds.
    pub(super) announced: Vec<Occurrence>,
    /// Why there is nothing to hear.
    pub(super) sound_problem: Option<String>,
    pub(super) requests: Vec<Asked>,
}

impl Loaded {
    /// What there is to hear, with the announcer of this voice.
    pub(super) fn score(&self, announcer: Announcer) -> Score<'_> {
        Score {
            replay: &self.replay,
            bank: &self.sounds,
            announced: &self.announced,
            announcer,
        }
    }

    /// Whether the recording is of a game of two teams.
    pub(super) fn has_teams(&self) -> bool {
        self.replay
            .models()
            .any(|(_, team)| matches!(team, Team::Red | Team::Blue))
    }
}

#[derive(Debug, Display)]
pub(super) enum LoadError {
    #[display("{_0}")]
    Source(SourceError),
    #[display("cannot read {}: {_1}", _0.display())]
    Read(PathBuf, io::Error),
    #[display("{_0}")]
    Recording(ArchiveError),
    #[display("the recording holds nothing to show")]
    Empty,
    #[display("the recording does not name its map")]
    NoMap,
    #[display("{_0}")]
    Map(MapError),
    #[display("the map cannot be shown: {_0}")]
    Geometry(BspError),
}

impl core::error::Error for LoadError {}

/// The requests of a recording, counted from its begin.
fn requests(recording: &Recording) -> Vec<Asked> {
    recording.sidecar().map_or_else(Vec::new, |sidecar| {
        sidecar
            .requests
            .iter()
            .map(|request| Asked {
                at: Duration::from_secs(request.time.saturating_sub(sidecar.started)),
                reason: request.reason.clone(),
            })
            .collect()
    })
}

pub(super) fn load(request: &PreviewRequest, maps: &dyn Place) -> Result<Loaded, LoadError> {
    let path = request
        .source
        .fetch(&request.recording.name)
        .map_err(LoadError::Source)?;
    let file = File::open(&path).map_err(|error| LoadError::Read(path.clone(), error))?;
    let reader = ArchiveReader::new(BufReader::new(file)).map_err(LoadError::Recording)?;
    let replay = Replay::read(reader).map_err(LoadError::Recording)?;
    if replay.is_empty() {
        return Err(LoadError::Empty);
    }
    let map = replay.meta("map").ok_or(LoadError::NoMap)?;
    let map = MapName::new(map).map_err(LoadError::Map)?;
    let bsp = maps.bsp(&map).map_err(LoadError::Map)?;
    let geometry = Geometry::parse(&bsp).map_err(LoadError::Geometry)?;
    let walls = geometry
        .models
        .first()
        .map(|world| Walls::new(&geometry, world))
        .unwrap_or_default();
    // The map can be shown without its pictures.
    let (textures, texture_problem) = match textures(&geometry.materials, maps) {
        Ok(textures) if textures.iter().all(Option::is_none) => {
            (textures, Some("No textures were found.".into()))
        }
        Ok(textures) => (textures, None),
        Err(error) => (Vec::new(), Some(format!("No textures: {error}"))),
    };
    // Without models the players are shown as boxes.
    let appearances = replay
        .models()
        .map(|(model, team)| appearance(model, team))
        .collect();
    let (models, model_problem) = match Library::load(&appearances, maps) {
        Ok(library) if library.is_empty() => (None, Some("No models were found.".into())),
        Ok(library) => (Some(library), None),
        Err(error) => (None, Some(format!("No models: {error}"))),
    };
    let announced = audio::announcements(replay.markers());
    let (sounds, sound_problem) = match Bank::load(audio::wanted(&replay, &announced), maps) {
        Ok(bank) if bank.is_empty() => (bank, Some("No sounds were found.".into())),
        Ok(bank) => (bank, None),
        Err(error) => (Bank::default(), Some(format!("No sounds: {error}"))),
    };
    Ok(Loaded {
        icons: Icons::load(maps),
        sounds,
        announced,
        sound_problem,
        models,
        model_problem,
        replay,
        geometry,
        walls,
        textures,
        texture_problem,
        requests: requests(&request.recording),
    })
}

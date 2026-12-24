//! What the plugin API accepts where it asks for a player or for a list of players.

use alloc::borrow::Cow;
use core::hint::cold_path;

use pyo3::exceptions::PyValueError;
use pyo3::types::PyString;

use super::clean_text;
use super::prelude::*;

/// A player as the plugin API of minqlx names one: as `Player`, client ID, Steam ID or name.
///
/// Numbers in `[0, 64)` are client IDs, larger ones Steam IDs.
pub(crate) enum PlayerRef<'py> {
    Player(Bound<'py, Player>),
    Number(i64),
    Name(String),
    /// Anything else, by its `str()`, which is read like a name that is no colored name.
    Other(String),
}

impl<'a, 'py> FromPyObject<'a, 'py> for PlayerRef<'py> {
    type Error = PyErr;

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(player) = obj.cast::<Player>() {
            return Ok(Self::Player(player.to_owned()));
        }
        if let Ok(text) = obj.cast::<PyString>() {
            return Ok(Self::Name(text.to_string_lossy().into_owned()));
        }
        if let Ok(number) = obj.extract::<i64>() {
            return Ok(Self::Number(number));
        }
        Ok(Self::Other(
            obj.str()
                .map(|text| text.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ))
    }
}

impl<'py> PlayerRef<'py> {
    /// The client ID, with Steam IDs and names looked up among `players`, which are only asked
    /// for when needed.
    pub(crate) fn client_id<'a>(
        &self,
        players: impl FnOnce() -> Cow<'a, [Bound<'py, Player>]>,
    ) -> Option<i32>
    where
        'py: 'a,
    {
        match self {
            Self::Player(player) => Some(player.get().id),
            Self::Number(number) => client_or_steam_id(*number, players),
            Self::Name(text) => match text.parse::<i64>() {
                Ok(number) => client_or_steam_id(number, players),
                Err(_) => find_by_clean_name(&players(), text).map(|player| player.get().id),
            },
            Self::Other(text) => text
                .parse::<i64>()
                .ok()
                .and_then(|number| client_or_steam_id(number, players)),
        }
    }

    /// The text that is compared with the names of the players.
    pub(crate) fn searched_name(&self) -> String {
        match self {
            Self::Player(player) => player.get().name.read().to_owned(),
            Self::Number(number) => number.to_string(),
            Self::Name(text) | Self::Other(text) => text.to_owned(),
        }
    }

    /// The client ID, with Steam IDs and names looked up among the connected players.
    pub(crate) fn connected_client_id(&self, py: Python<'py>) -> Option<i32> {
        self.client_id(|| Cow::Owned(connected_players(py)))
    }

    /// Like [`Self::connected_client_id`], but a `ValueError` if nobody connected is meant.
    pub(crate) fn valid_client_id(&self, py: Python<'py>) -> PyResult<i32> {
        self.connected_client_id(py).ok_or_else(|| {
            cold_path();
            PyValueError::new_err("Invalid player.")
        })
    }
}

fn client_or_steam_id<'a, 'py: 'a>(
    number: i64,
    players: impl FnOnce() -> Cow<'a, [Bound<'py, Player>]>,
) -> Option<i32> {
    if (0..64).contains(&number) {
        return i32::try_from(number).ok();
    }
    players()
        .iter()
        .find(|player| player.get().steam_id == number)
        .map(|player| player.get().id)
}

/// The first of the players whose name without colors is `name` without colors, ignoring case.
pub(crate) fn find_by_clean_name<'a, 'py>(
    players: &'a [Bound<'py, Player>],
    name: &str,
) -> Option<&'a Bound<'py, Player>> {
    let clean_name = clean_text(&name).to_lowercase();
    players
        .iter()
        .find(|player| clean_text(&*player.get().name.read()).to_lowercase() == clean_name)
}

/// The players the plugin API is asked to search, in their order: any iterable of `Player`s.
pub(crate) struct PlayerList<'py>(Vec<Bound<'py, Player>>);

impl<'a, 'py> FromPyObject<'a, 'py> for PlayerList<'py> {
    type Error = PyErr;

    fn extract(obj: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        obj.try_iter()?
            .map(|item| Ok(item?.cast_into::<Player>()?))
            .collect::<PyResult<_>>()
            .map(Self)
    }
}

impl<'py> From<Vec<Bound<'py, Player>>> for PlayerList<'py> {
    fn from(players: Vec<Bound<'py, Player>>) -> Self {
        Self(players)
    }
}

impl<'py> PlayerList<'py> {
    /// The given players, or else the players connected to the server.
    pub(crate) fn or_connected(list: Option<Self>, py: Python<'py>) -> Vec<Bound<'py, Player>> {
        list.map_or_else(|| connected_players(py), |Self(players)| players)
    }
}

/// The players connected to the server; none if the engine cannot be asked.
pub(crate) fn connected_players(py: Python<'_>) -> Vec<Bound<'_, Player>> {
    Player::all_players(&py.get_type::<Player>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|player| Bound::new(py, player).ok())
        .collect()
}

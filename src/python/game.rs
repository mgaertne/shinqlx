use core::{
    hint::cold_path,
    sync::atomic::{AtomicBool, Ordering},
};

use log::warn;
use pyo3::{
    create_exception,
    exceptions::{PyEnvironmentError, PyException, PyKeyError, PyValueError},
    types::{IntoPyDict, PyDict, PySequence, PyString, PyType},
};

use super::{
    GameTypes, addadmin, addmod, addscore, addteamscore, ban, demote, engine_api, lock, mute,
    opsay, put, set_teamsize, tempban, unban, unlock, unmute,
};
use crate::{
    engine::{
        GetConfigstring, SetConfigstring,
        types::{CS_SCORES1, CS_SCORES2, CS_SERVERINFO, CS_STEAM_WORKSHOP_IDS},
    },
    prelude::CurrentLevel,
    python,
    python::{MapInfo, MemberName, PlayerRef, embed, game_enums::RoundState, prelude::*},
};

create_exception!(
    pyshinqlx_module,
    NonexistentGameError,
    PyException,
    "An exception raised when accessing properties on an invalid game."
);

/// The items of a sequence as text, joined with the separator. A string is not a sequence of items.
fn joined_items(value: &Bound<'_, PyAny>, separator: &str) -> Option<String> {
    if value.is_instance_of::<PyString>() {
        return None;
    }
    value
        .cast::<PySequence>()
        .ok()?
        .try_iter()
        .ok()?
        .map(|item| item.map(|item| item.to_string()))
        .collect::<PyResult<Vec<_>>>()
        .ok()
        .map(|items| items.join(separator))
}

/// The cvar value `"1"` or `"0"` for a `bool`, `1` or `0`; `name` is the attribute in the error message.
fn flag_cvar_value(value: &Bound<'_, PyAny>, name: &str) -> PyResult<&'static str> {
    match value
        .extract::<bool>()
        .map(i32::from)
        .or_else(|_| value.extract::<i32>())
    {
        Ok(1) => Ok("1"),
        Ok(0) => Ok("0"),
        _ => {
            cold_path();
            Err(PyValueError::new_err(format!(
                "{name} needs to be 0, 1, or a bool."
            )))
        }
    }
}

/// A class representing the game.
#[pyclass(module = "_game", name = "Game", frozen)]
#[derive(Debug)]
pub(crate) struct Game {
    cached: AtomicBool,
    valid: AtomicBool,
}

impl PartialEq for Game {
    fn eq(&self, other: &Self) -> bool {
        self.cached.load(Ordering::Acquire) == other.cached.load(Ordering::Acquire)
            && self.valid.load(Ordering::Acquire) == other.valid.load(Ordering::Acquire)
    }
}

#[pymethods]
impl Game {
    #[new]
    #[pyo3(signature = (cached = true), text_signature = "(cached = True)")]
    pub(crate) fn py_new(py: Python<'_>, cached: bool) -> PyResult<Self> {
        py.detach(|| {
            python::with_main_engine(|main_engine| {
                let configstring = main_engine.get_configstring(CS_SERVERINFO as u16);

                if configstring.is_empty() {
                    cold_path();
                    return Err(NonexistentGameError::new_err(
                        "Tried to instantiate a game while no game is active.",
                    ));
                }

                Ok(Game {
                    cached: cached.into(),
                    valid: true.into(),
                })
            })
        })
    }

    fn __repr__(slf: &Bound<'_, Self>) -> String {
        let (Ok(classname), Ok(factory_type), Ok(mapname)) =
            (slf.get_type().qualname(), slf.get_gametype(), slf.get_map())
        else {
            return "Game(N/A@N/A)".to_string();
        };
        format!("{classname}({factory_type}@{mapname})")
    }

    fn __str__(slf: &Bound<'_, Self>) -> String {
        let Ok(factory_type) = slf.get_gametype() else {
            cold_path();
            return "Invalid game".to_string();
        };
        let Ok(mapname) = slf.get_map() else {
            cold_path();
            return "Invalid game".to_string();
        };
        format!("{factory_type} on {mapname}")
    }

    fn __contains__(slf: &Bound<'_, Self>, item: &str) -> PyResult<bool> {
        python::with_main_engine(|main_engine| {
            let configstring = main_engine.get_configstring(CS_SERVERINFO as u16);

            if configstring.is_empty() {
                cold_path();
                slf.get().valid.store(false, Ordering::Release);
                return Err(NonexistentGameError::new_err(
                    "Invalid game. Is the server loading a new map?",
                ));
            }

            Ok(python::parse_variables(&configstring).get(item).is_some())
        })
    }

    fn __getitem__(slf: &Bound<'_, Self>, item: &str) -> PyResult<String> {
        slf.cvar(item)
    }

    /// Whether this instance was created with `cached = True`.
    #[getter(cached)]
    fn get_cached(slf: &Bound<'_, Self>) -> bool {
        slf.get_cached()
    }

    #[getter(_valid)]
    fn get_valid(slf: &Bound<'_, Self>) -> bool {
        slf.get_valid()
    }

    /// A dictionary of unprocessed cvars.
    #[getter(cvars)]
    fn get_cvars<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyDict>> {
        slf.get_cvars()
    }

    #[getter]
    /// The same as type, the (long) gametype of this game.
    fn get_gametype(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_gametype()
    }

    #[getter]
    #[pyo3(name = "type")]
    /// The (long) gametype of this game.
    fn get_type(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_gametype()
    }

    /// The (short) gametype of this game.
    #[getter(type_short)]
    fn get_gametype_short(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_gametype_short()
    }

    /// The (short) map name of the game.
    #[getter(map)]
    fn get_map(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_map()
    }

    #[setter(map)]
    fn set_map(slf: &Bound<'_, Self>, value: &str) -> PyResult<()> {
        slf.set_map(value)
    }

    /// What the installed files say about the running map.
    #[getter(map_info)]
    fn get_map_info(slf: &Bound<'_, Self>) -> PyResult<Option<MapInfo>> {
        slf.get_map_info()
    }

    /// The full name of the map.
    #[getter(map_title)]
    fn get_map_title(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_map_title()
    }

    /// The map's subtitle.
    #[getter(map_subtitle1)]
    fn get_map_subtitle1(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_map_subtitle1()
    }

    /// The map's second subtitle.
    #[getter(map_subtitle2)]
    fn get_map_subtitle2(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_map_subtitle2()
    }

    /// The current score for the red team.
    #[getter(red_score)]
    fn get_red_score(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_red_score()
    }

    /// The current score for the blue team.
    #[getter(blue_score)]
    fn get_blue_score(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_blue_score()
    }

    /// A string describing the state of the game, equal to the member of `GameStates`.
    #[getter(state)]
    fn get_state(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_state()
    }

    /// A string with the round state of the engine, equal to the member of `RoundStates`.
    #[getter(round_state)]
    fn get_round_state(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_round_state()
    }

    /// The (short) factory the current game runs on.
    #[getter(factory)]
    fn get_factory(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_factory()
    }

    #[setter(factory)]
    fn set_factory(slf: &Bound<'_, Self>, value: &str) -> PyResult<()> {
        slf.set_factory(value)
    }

    /// The (long) factory title the current game runs on.
    #[getter(factory_title)]
    fn get_factory_title(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_factory_title()
    }

    /// The hostname as set in `sv_hostname`.
    #[getter(hostname)]
    fn get_hostname(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_hostname()
    }

    #[setter(hostname)]
    fn set_hostname(slf: &Bound<'_, Self>, value: &str) -> PyResult<()> {
        slf.set_hostname(value)
    }

    /// The instagib setting in the current game.
    #[getter(instagib)]
    fn get_instagib(slf: &Bound<'_, Self>) -> PyResult<bool> {
        slf.get_instagib()
    }

    #[setter(instagib)]
    fn set_instagib(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_instagib(value)
    }

    /// The loadout setting in the current game.
    #[getter(loadout)]
    fn get_loadout(slf: &Bound<'_, Self>) -> PyResult<bool> {
        slf.get_loadout()
    }

    #[setter(loadout)]
    fn set_loadout(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_loadout(value)
    }

    /// The maximum amount of players allowed on the server.
    #[getter(maxclients)]
    fn get_maxclients(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_maxclients()
    }

    #[setter(maxclients)]
    fn set_maxclients(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_maxclients(value)
    }

    /// The time limit for the current game.
    #[getter(timelimit)]
    fn get_timelimit(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_timelimit()
    }

    #[setter(timelimit)]
    fn set_timelimit(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_timelimit(value)
    }

    /// The frag limit for the current game.
    #[getter(fraglimit)]
    fn get_fraglimit(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_fraglimit()
    }

    #[setter(fraglimit)]
    fn set_fraglimit(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_fraglimit(value)
    }

    /// The round limit for the current game.
    #[getter(roundlimit)]
    fn get_roundlimit(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_roundlimit()
    }

    #[setter(roundlimit)]
    fn set_roundlimit(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_roundlimit(value)
    }

    /// The round time limit for the current game.
    #[getter(roundtimelimit)]
    fn get_roundtimelimit(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_roundtimelimit()
    }

    #[setter(roundtimelimit)]
    fn set_roundtimelimit(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_roundtimelimit(value)
    }

    /// The score limit for the current game.
    #[getter(scorelimit)]
    fn get_scorelimit(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_scorelimit()
    }

    #[setter(scorelimit)]
    fn set_scorelimit(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_scorelimit(value)
    }

    /// The capture limit for the current game.
    #[getter(capturelimit)]
    fn get_capturelimit(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_capturelimit()
    }

    #[setter(capturelimit)]
    fn set_capturelimit(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_capturelimit(value)
    }

    /// The team size for the current game.
    #[getter(teamsize)]
    fn get_teamsize(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_teamsize()
    }

    #[setter(teamsize)]
    fn set_teamsize(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_teamsize(value)
    }

    /// The tags for the current game.
    #[getter(tags)]
    fn get_tags(slf: &Bound<'_, Self>) -> PyResult<Vec<String>> {
        slf.get_tags()
    }

    #[setter(tags)]
    fn set_tags(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_tags(value)
    }

    /// The workshop items currently in use.
    #[getter(workshop_items)]
    fn get_workshop_items(slf: &Bound<'_, Self>) -> PyResult<Vec<u64>> {
        slf.get_workshop_items()
    }

    #[setter(workshop_items)]
    fn set_workshop_items(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_workshop_items(value)
    }

    #[classmethod]
    /// Shuffle the players.
    pub(crate) fn shuffle(cls: &Bound<'_, PyType>) -> PyResult<()> {
        cls.py().detach(|| python::console_command("forceshuffle"))
    }

    #[classmethod]
    /// Time-out the game.
    fn timeout(cls: &Bound<'_, PyType>) -> PyResult<()> {
        cls.py().detach(|| python::console_command("timeout"))
    }

    #[classmethod]
    /// Time-in a game that was timeout ed.
    fn timein(cls: &Bound<'_, PyType>) -> PyResult<()> {
        cls.py().detach(|| python::console_command("timein"))
    }

    #[classmethod]
    /// Set all players to ready-up.
    fn allready(cls: &Bound<'_, PyType>) -> PyResult<()> {
        cls.py().detach(|| python::console_command("allready"))
    }

    #[classmethod]
    /// Pause the current game.
    fn pause(cls: &Bound<'_, PyType>) -> PyResult<()> {
        cls.py().detach(|| python::console_command("pause"))
    }

    #[classmethod]
    /// Unpause a pause ed game.
    fn unpause(cls: &Bound<'_, PyType>) -> PyResult<()> {
        cls.py().detach(|| python::console_command("unpause"))
    }

    #[classmethod]
    #[pyo3(signature = (team = None), text_signature = "(team = None)")]
    /// Lock all teams or just the given team.
    fn lock(cls: &Bound<'_, PyType>, team: Option<MemberName>) -> PyResult<()> {
        let team = team.as_ref().map(MemberName::as_str);
        cls.py().detach(|| lock(team))
    }

    #[classmethod]
    #[pyo3(signature = (team = None), text_signature = "(team = None)")]
    /// Unlock all teams or just the given team.
    fn unlock(cls: &Bound<'_, PyType>, team: Option<MemberName>) -> PyResult<()> {
        let team = team.as_ref().map(MemberName::as_str);
        cls.py().detach(|| unlock(team))
    }

    #[classmethod]
    /// Put a player on a specific team.
    fn put(cls: &Bound<'_, PyType>, player: PlayerRef<'_>, team: MemberName) -> PyResult<()> {
        put(cls.py(), &player, team.as_str())
    }

    #[classmethod]
    /// Mute the given player.
    fn mute(cls: &Bound<'_, PyType>, player: PlayerRef<'_>) -> PyResult<()> {
        mute(cls.py(), &player)
    }

    #[classmethod]
    /// Unmute a mute ed player.
    fn unmute(cls: &Bound<'_, PyType>, player: PlayerRef<'_>) -> PyResult<()> {
        unmute(cls.py(), &player)
    }

    #[classmethod]
    /// Temporarily ban a player from the server.
    fn tempban(cls: &Bound<'_, PyType>, player: PlayerRef<'_>) -> PyResult<()> {
        tempban(cls.py(), &player)
    }

    #[classmethod]
    /// Ban a player (permanently) from the server.
    fn ban(cls: &Bound<'_, PyType>, player: PlayerRef<'_>) -> PyResult<()> {
        ban(cls.py(), &player)
    }

    #[classmethod]
    /// Unban a player from the server that was ban ed before.
    fn unban(cls: &Bound<'_, PyType>, player: PlayerRef<'_>) -> PyResult<()> {
        unban(cls.py(), &player)
    }

    #[classmethod]
    /// Send a message as an operator of the server.
    fn opsay(cls: &Bound<'_, PyType>, msg: &str) -> PyResult<()> {
        cls.py().detach(|| opsay(msg))
    }

    #[classmethod]
    /// Grant the given player admin permissions.
    fn addadmin(cls: &Bound<'_, PyType>, player: PlayerRef<'_>) -> PyResult<()> {
        addadmin(cls.py(), &player)
    }

    #[classmethod]
    /// Grant the given player moderation permissions.
    fn addmod(cls: &Bound<'_, PyType>, player: PlayerRef<'_>) -> PyResult<()> {
        addmod(cls.py(), &player)
    }

    #[classmethod]
    /// Demote a player, i.e. stripping away all their permissions.
    fn demote(cls: &Bound<'_, PyType>, player: PlayerRef<'_>) -> PyResult<()> {
        demote(cls.py(), &player)
    }

    #[classmethod]
    /// Abort the current game, setting it back to warm-up.
    fn abort(cls: &Bound<'_, PyType>) -> PyResult<()> {
        cls.py().detach(|| python::console_command("map_restart"))
    }

    #[classmethod]
    /// Add the given score to the given player.
    fn addscore(cls: &Bound<'_, PyType>, player: PlayerRef<'_>, score: i32) -> PyResult<()> {
        addscore(cls.py(), &player, score)
    }

    #[classmethod]
    /// Add the given score to the given team.
    fn addteamscore(cls: &Bound<'_, PyType>, team: MemberName, score: i32) -> PyResult<()> {
        cls.py().detach(|| addteamscore(team.as_str(), score))
    }

    #[classmethod]
    /// Set the match time to the one provided.
    fn setmatchtime(cls: &Bound<'_, PyType>, time: i32) -> PyResult<()> {
        cls.py().detach(|| {
            let setmatchtime_cmd = format!("setmatchtime {time}");
            python::console_command(&setmatchtime_cmd)
        })
    }
}

pub(crate) trait GameMethods<'py> {
    fn get_cached(&self) -> bool;
    fn get_valid(&self) -> bool;
    fn get_cvars(&self) -> PyResult<Bound<'py, PyDict>>;
    /// The value that the server info of the running game holds for the cvar.
    fn cvar(&self, name: &str) -> PyResult<String>;
    fn get_gametype(&self) -> PyResult<String>;
    fn get_gametype_short(&self) -> PyResult<String>;
    fn get_map(&self) -> PyResult<String>;
    fn set_map(&self, value: &str) -> PyResult<()>;
    fn get_map_info(&self) -> PyResult<Option<MapInfo>>;
    fn get_map_title(&self) -> PyResult<String>;
    fn get_map_subtitle1(&self) -> PyResult<String>;
    fn get_map_subtitle2(&self) -> PyResult<String>;
    fn get_red_score(&self) -> PyResult<i32>;
    fn get_blue_score(&self) -> PyResult<i32>;
    fn get_state(&self) -> PyResult<String>;
    fn get_round_state(&self) -> PyResult<String>;
    fn get_factory(&self) -> PyResult<String>;
    fn set_factory(&self, value: &str) -> PyResult<()>;
    fn get_factory_title(&self) -> PyResult<String>;
    fn get_hostname(&self) -> PyResult<String>;
    fn set_hostname(&self, value: &str) -> PyResult<()>;
    fn get_instagib(&self) -> PyResult<bool>;
    fn set_instagib(&self, value: &Bound<'_, PyAny>) -> PyResult<()>;
    fn get_loadout(&self) -> PyResult<bool>;
    fn set_loadout(&self, value: &Bound<'_, PyAny>) -> PyResult<()>;
    fn get_maxclients(&self) -> PyResult<i32>;
    fn set_maxclients(&self, value: i32) -> PyResult<()>;
    fn get_timelimit(&self) -> PyResult<i32>;
    fn set_timelimit(&self, value: i32) -> PyResult<()>;
    fn get_fraglimit(&self) -> PyResult<i32>;
    fn set_fraglimit(&self, value: i32) -> PyResult<()>;
    fn get_roundlimit(&self) -> PyResult<i32>;
    fn set_roundlimit(&self, value: i32) -> PyResult<()>;
    fn get_roundtimelimit(&self) -> PyResult<i32>;
    fn set_roundtimelimit(&self, value: i32) -> PyResult<()>;
    fn get_scorelimit(&self) -> PyResult<i32>;
    fn set_scorelimit(&self, value: i32) -> PyResult<()>;
    fn get_capturelimit(&self) -> PyResult<i32>;
    fn set_capturelimit(&self, value: i32) -> PyResult<()>;
    fn get_teamsize(&self) -> PyResult<i32>;
    fn set_teamsize(&self, value: i32) -> PyResult<()>;
    fn get_tags(&self) -> PyResult<Vec<String>>;
    fn set_tags(&self, value: &Bound<'_, PyAny>) -> PyResult<()>;
    fn get_workshop_items(&self) -> PyResult<Vec<u64>>;
    fn set_workshop_items(&self, value: &Bound<'_, PyAny>) -> PyResult<()>;
}

impl<'py> GameMethods<'py> for Bound<'py, Game> {
    fn get_cached(&self) -> bool {
        self.get().cached.load(Ordering::Acquire)
    }

    fn get_valid(&self) -> bool {
        self.get().valid.load(Ordering::Acquire)
    }

    fn get_cvars(&self) -> PyResult<Bound<'py, PyDict>> {
        python::with_main_engine(|main_engine| {
            let configstring = main_engine.get_configstring(CS_SERVERINFO as u16);
            if configstring.is_empty() {
                cold_path();
                self.get().valid.store(false, Ordering::Release);
                return Err(NonexistentGameError::new_err(
                    "Invalid game. Is the server loading a new map?",
                ));
            }
            Ok(python::parse_variables(&configstring))
        })
        .and_then(|parsed_variables| parsed_variables.into_py_dict(self.py()))
    }

    fn cvar(&self, name: &str) -> PyResult<String> {
        python::with_main_engine(|main_engine| {
            let configstring = main_engine.get_configstring(CS_SERVERINFO as u16);

            if configstring.is_empty() {
                cold_path();
                self.get().valid.store(false, Ordering::Release);
                return Err(NonexistentGameError::new_err(
                    "Invalid game. Is the server loading a new map?",
                ));
            }

            python::parse_variables(&configstring)
                .get(name)
                .ok_or_else(|| PyKeyError::new_err(format!("'{name}'")))
        })
    }

    fn get_gametype(&self) -> PyResult<String> {
        self.cvar("g_gametype")?.parse::<i32>().map_or(
            Ok(GameTypes::Unknown(-1).type_long().to_string()),
            |value| Ok(GameTypes::from(value).type_long().to_string()),
        )
    }

    fn get_gametype_short(&self) -> PyResult<String> {
        self.cvar("g_gametype")?.parse::<i32>().map_or(
            Ok(GameTypes::Unknown(-1).type_short().to_string()),
            |value| Ok(GameTypes::from(value).type_short().to_string()),
        )
    }

    fn get_map(&self) -> PyResult<String> {
        self.cvar("mapname")
    }

    fn get_map_info(&self) -> PyResult<Option<MapInfo>> {
        let map = self.get_map()?;
        Ok(embed::pyshinqlx_map_info(&map))
    }

    fn set_map(&self, value: &str) -> PyResult<()> {
        self.py().detach(|| {
            let mapchange_command = format!("map {value}");
            python::console_command(&mapchange_command)
        })
    }

    fn get_map_title(&self) -> PyResult<String> {
        Ok(engine_api::map_titles().title)
    }

    fn get_map_subtitle1(&self) -> PyResult<String> {
        Ok(engine_api::map_titles().subtitle1)
    }

    fn get_map_subtitle2(&self) -> PyResult<String> {
        Ok(engine_api::map_titles().subtitle2)
    }

    fn get_red_score(&self) -> PyResult<i32> {
        {
            python::with_main_engine(|main_engine| {
                let configstring = main_engine.get_configstring(CS_SCORES1 as u16);
                Ok(configstring.parse::<i32>().unwrap_or_default())
            })
        }
    }

    fn get_blue_score(&self) -> PyResult<i32> {
        {
            python::with_main_engine(|main_engine| {
                let configstring = main_engine.get_configstring(CS_SCORES2 as u16);
                Ok(configstring.parse::<i32>().unwrap_or_default())
            })
        }
    }

    fn get_state(&self) -> PyResult<String> {
        match self.cvar("g_gameState")?.as_str() {
            "PRE_GAME" => Ok("warmup".to_string()),
            "COUNT_DOWN" => Ok("countdown".to_string()),
            "IN_PROGRESS" => Ok("in_progress".to_string()),
            game_state => {
                warn!(target: "shinqlx", func = "state"; "Got unknown game state: {game_state}");
                Ok(game_state.to_string())
            }
        }
    }

    fn get_round_state(&self) -> PyResult<String> {
        let current_level = CurrentLevel::try_get()
            .map_err(|_| PyEnvironmentError::new_err("could not access the current level"))?;
        RoundState::try_from(current_level.get_round_state())
            .map(|round_state| round_state.to_string())
            .map_err(PyValueError::new_err)
    }

    fn get_factory(&self) -> PyResult<String> {
        self.cvar("g_factory")
    }

    fn set_factory(&self, value: &str) -> PyResult<()> {
        let mapname = self.get_map()?;
        self.py().detach(|| {
            let mapchange_command = format!("map {mapname} {value}");
            python::console_command(&mapchange_command)
        })
    }

    fn get_factory_title(&self) -> PyResult<String> {
        self.cvar("g_factoryTitle")
    }

    fn get_hostname(&self) -> PyResult<String> {
        self.cvar("sv_hostname")
    }

    fn set_hostname(&self, value: &str) -> PyResult<()> {
        embed::pyshinqlx_set_cvar(self.py(), "sv_hostname", value, None).map(|_| ())
    }

    fn get_instagib(&self) -> PyResult<bool> {
        self.cvar("g_instagib")
            .map(|value| value.parse::<i32>().is_ok_and(|value| value != 0))
    }

    fn set_instagib(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let string_cvar_value = flag_cvar_value(value, "instagib")?;
        embed::pyshinqlx_set_cvar(self.py(), "g_instagib", string_cvar_value, None).map(|_| ())
    }

    fn get_loadout(&self) -> PyResult<bool> {
        self.cvar("g_loadout")
            .map(|value| value.parse::<i32>().is_ok_and(|value| value != 0))
    }

    fn set_loadout(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let string_cvar_value = flag_cvar_value(value, "loadout")?;
        embed::pyshinqlx_set_cvar(self.py(), "g_loadout", string_cvar_value, None).map(|_| ())
    }

    fn get_maxclients(&self) -> PyResult<i32> {
        self.cvar("sv_maxclients")
            .map(|value| value.parse::<i32>().unwrap_or_default())
    }

    fn set_maxclients(&self, value: i32) -> PyResult<()> {
        let value_str = format!("{value}");
        embed::pyshinqlx_set_cvar(self.py(), "sv_maxclients", &value_str, None).map(|_| ())
    }

    fn get_timelimit(&self) -> PyResult<i32> {
        self.cvar("timelimit")
            .map(|value| value.parse::<i32>().unwrap_or_default())
    }

    fn set_timelimit(&self, value: i32) -> PyResult<()> {
        let value_str = format!("{value}");
        embed::pyshinqlx_set_cvar(self.py(), "timelimit", &value_str, None).map(|_| ())
    }

    fn get_fraglimit(&self) -> PyResult<i32> {
        self.cvar("fraglimit")
            .map(|value| value.parse::<i32>().unwrap_or_default())
    }

    fn set_fraglimit(&self, value: i32) -> PyResult<()> {
        let value_str = format!("{value}");
        embed::pyshinqlx_set_cvar(self.py(), "fraglimit", &value_str, None).map(|_| ())
    }

    fn get_roundlimit(&self) -> PyResult<i32> {
        self.cvar("roundlimit")
            .map(|value| value.parse::<i32>().unwrap_or_default())
    }

    fn set_roundlimit(&self, value: i32) -> PyResult<()> {
        let value_str = format!("{value}");
        embed::pyshinqlx_set_cvar(self.py(), "roundlimit", &value_str, None).map(|_| ())
    }

    fn get_roundtimelimit(&self) -> PyResult<i32> {
        self.cvar("roundtimelimit")
            .map(|value| value.parse::<i32>().unwrap_or_default())
    }

    fn set_roundtimelimit(&self, value: i32) -> PyResult<()> {
        let value_str = format!("{value}");
        embed::pyshinqlx_set_cvar(self.py(), "roundtimelimit", &value_str, None).map(|_| ())
    }

    fn get_scorelimit(&self) -> PyResult<i32> {
        self.cvar("scorelimit")
            .map(|value| value.parse::<i32>().unwrap_or_default())
    }

    fn set_scorelimit(&self, value: i32) -> PyResult<()> {
        let value_str = format!("{value}");
        embed::pyshinqlx_set_cvar(self.py(), "scorelimit", &value_str, None).map(|_| ())
    }

    fn get_capturelimit(&self) -> PyResult<i32> {
        self.cvar("capturelimit")
            .map(|value| value.parse::<i32>().unwrap_or_default())
    }

    fn set_capturelimit(&self, value: i32) -> PyResult<()> {
        let value_str = format!("{value}");
        embed::pyshinqlx_set_cvar(self.py(), "capturelimit", &value_str, None).map(|_| ())
    }

    fn get_teamsize(&self) -> PyResult<i32> {
        self.cvar("teamsize")
            .map(|value| value.parse::<i32>().unwrap_or_default())
    }

    fn set_teamsize(&self, value: i32) -> PyResult<()> {
        self.py().detach(|| set_teamsize(value))
    }

    fn get_tags(&self) -> PyResult<Vec<String>> {
        self.cvar("sv_tags")
            .map(|value| value.split(',').map(|value| value.into()).collect())
    }

    fn set_tags(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let Some(string_cvar_value) = value
            .extract::<String>()
            .ok()
            .or_else(|| joined_items(value, ","))
        else {
            cold_path();
            return Err(PyValueError::new_err(
                "tags need to be a string or an iterable returning strings.",
            ));
        };
        embed::pyshinqlx_set_cvar(self.py(), "sv_tags", &string_cvar_value, None).map(|_| ())
    }

    fn get_workshop_items(&self) -> PyResult<Vec<u64>> {
        self.py().detach(|| {
            python::with_main_engine(|main_engine| {
                let configstring = main_engine.get_configstring(CS_STEAM_WORKSHOP_IDS as u16);
                Ok(configstring
                    .split(' ')
                    .filter_map(|value| value.parse::<u64>().ok())
                    .collect())
            })
        })
    }

    fn set_workshop_items(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let Some(workshop_items_str) = joined_items(value, " ") else {
            cold_path();
            return Err(PyValueError::new_err("The value needs to be an iterable."));
        };

        self.py().detach(|| {
            python::with_main_engine(|main_engine| {
                main_engine.set_configstring(CS_STEAM_WORKSHOP_IDS as i32, &workshop_items_str);
                Ok(())
            })
        })
    }
}

#[cfg(test)]
mod pyshinqlx_game_tests {
    use core::ffi::CStr;

    use mockall::predicate;
    use pretty_assertions::assert_eq;
    use pyo3::{
        exceptions::{PyEnvironmentError, PyKeyError, PyValueError},
        intern,
        types::{PyBool, PyFloat, PyInt, PyList, PyString},
    };
    use rstest::rstest;

    use super::{Game, GameMethods, NonexistentGameError, flag_cvar_value};
    use crate::{
        engine::types::{
            CS_SCORES1, CS_SCORES2, CS_SERVERINFO, CS_STEAM_WORKSHOP_IDS, roundStateState_t,
        },
        prelude::*,
        python::{engine_api, engine_api::MapTitles, prelude::*, pyshinqlx_test_support},
        test_prelude::{MockCurrentLevel, *},
    };

    #[rstest]
    #[case(true, Ok("1"))]
    #[case(false, Ok("0"))]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn flag_cvar_value_accepts_bools(
        _pyshinqlx_setup: (),
        #[case] value: bool,
        #[case] expected: Result<&'static str, ()>,
    ) {
        Python::attach(|py| {
            let result = flag_cvar_value(PyBool::new(py, value).as_any(), "flag");

            assert_eq!(result.map_err(|_| ()), expected);
        });
    }

    #[rstest]
    #[case(1, Ok("1"))]
    #[case(0, Ok("0"))]
    #[case(2, Err(()))]
    #[case(32, Err(()))]
    #[case(-1, Err(()))]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn flag_cvar_value_accepts_only_zero_and_one_as_integers(
        _pyshinqlx_setup: (),
        #[case] value: i32,
        #[case] expected: Result<&'static str, ()>,
    ) {
        Python::attach(|py| {
            let result = flag_cvar_value(PyInt::new(py, value).as_any(), "flag");

            assert_eq!(result.map_err(|_| ()), expected);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn flag_cvar_value_rejects_strings_and_floats(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            assert!(flag_cvar_value(PyString::intern(py, "1").as_any(), "flag").is_err());
            assert!(flag_cvar_value(PyFloat::new(py, 1.0).as_any(), "flag").is_err());
            assert!(flag_cvar_value(py.None().bind(py), "flag").is_err());
        });
    }

    fn default_game() -> Game {
        Game {
            valid: true.into(),
            cached: true.into(),
        }
    }

    #[rstest]
    #[case(true, true, true)]
    #[case(false, true, false)]
    #[case(true, false, false)]
    fn games_are_equal_when_cached_and_valid_agree(
        #[case] cached: bool,
        #[case] valid: bool,
        #[case] equal: bool,
    ) {
        let other = Game {
            cached: cached.into(),
            valid: valid.into(),
        };

        assert_eq!(default_game() == other, equal);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn pyconstructor_when_no_main_engine_loaded(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::py_new(py, true);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn pyconstructor_with_empty_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "", 1)
            .run(|| {
                Python::attach(|py| {
                    let result = Game::py_new(py, true);
                    assert!(
                        result.is_err_and(|err| err.is_instance_of::<NonexistentGameError>(py))
                    );
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn pyconstructor_with_nonempty_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "asdf", 1)
            .run(|| {
                let result = Python::attach(|py| Game::py_new(py, true));
                assert_eq!(result.expect("result was not OK"), default_game());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn repr_when_no_main_engine_loaded(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.repr();

            assert!(result.is_ok_and(|repr| repr == "Game(N/A@N/A)"));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn repr_with_empty_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "", 1..)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.repr();

                    assert!(result.is_ok_and(|repr| repr == "Game(N/A@N/A)"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn repr_with_empty_map_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\g_gametype\4", 1..)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.repr();

                    assert!(result.is_ok_and(|repr| repr == "Game(N/A@N/A)"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn repr_with_empty_gametype_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\mapname\thunderstruck", 1..)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.repr();

                    assert!(result.is_ok_and(|repr| repr == "Game(N/A@N/A)"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn repr_with_nonempty_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(
                CS_SERVERINFO as u16,
                r"\mapname\thunderstruck\g_gametype\4",
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.repr();

                    assert!(result.is_ok_and(|repr| repr == "Game(Clan Arena@thunderstruck)"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn str_when_no_main_engine_loaded(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.str();

            assert!(result.is_ok_and(|game_str| game_str == "Invalid game"));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn str_with_empty_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.str();

                    assert!(result.is_ok_and(|game_str| game_str == "Invalid game"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn str_with_empty_map_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\g_gametype\4", 1..)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.str();

                    assert!(result.is_ok_and(|game_str| game_str == "Invalid game"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn str_with_empty_gametype_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\mapname\thunderstruck", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.str();

                    assert!(result.is_ok_and(|game_str| game_str == "Invalid game"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn str_with_nonempty_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(
                CS_SERVERINFO as u16,
                r"\mapname\thunderstruck\g_gametype\4",
                1..,
            )
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.str();

                    assert!(result.is_ok_and(|game_str| game_str == "Clan Arena on thunderstruck"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn contains_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.contains("asdf");

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)),);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn contains_when_configstring_variables_are_unparseable(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.contains("asdf");

                    assert!(
                        result.is_err_and(|err| err.is_instance_of::<NonexistentGameError>(py))
                    );
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn contains_when_value_is_in_configstring_variables(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\asdf\12", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.contains("asdf");

                    assert_eq!(result.expect("result was not OK"), true);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn contains_when_value_is_not_in_configstring_variables(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\asdf\12", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.contains("qwertz");

                    assert_eq!(result.expect("result was not OK"), false);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn contains_when_configstring_parses_empty(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.contains("asdf");

                    assert_eq!(result.expect("result was not OK"), false);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn contains_when_configstring_parses_to_none(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "qwertz", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.contains("asdf");

                    assert_eq!(result.expect("result was not OK"), false);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getitem_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_item(intern!(py, "asdf"));

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)),);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getitem_when_configstring_variables_are_unparseable(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_item(intern!(py, "asdf"));

                    assert!(
                        result.is_err_and(|err| err.is_instance_of::<NonexistentGameError>(py))
                    );
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getitem_when_value_is_in_configstring_variables(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\asdf\12", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_item(intern!(py, "asdf"));

                    assert!(result.is_ok_and(|py_result| py_result.to_string() == "12"));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getitem_when_value_is_not_in_configstring_variables(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\asdf\12", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_item(intern!(py, "qwertz"));

                    assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getitem_when_configstring_parses_empty(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_item(intern!(py, "asdf"));

                    assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn getitems_when_configstring_parses_to_none(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "qwertz", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_item(intern!(py, "asdf"));

                    assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cvars_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let cvars_result = game.get_cvars();
            assert!(cvars_result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cvars_with_empty_configstring(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, "", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let cvars_result = game.get_cvars();
                    assert!(
                        cvars_result
                            .is_err_and(|err| err.is_instance_of::<NonexistentGameError>(py))
                    );
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cvars_contains_parsed_configstring_zero(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\asdf\42", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let cvars_result = game.get_cvars();
                    assert!(cvars_result.is_ok_and(|cvars| {
                        cvars.get_item(intern!(py, "asdf")).is_ok_and(|opt_value| {
                            opt_value.is_some_and(|value| {
                                value.extract::<String>().expect("this should not happen") == "42"
                            })
                        })
                    }));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_type_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_gametype();
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_type_for_unparseable_gametype(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\g_gametype\asdf", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_gametype();
                    assert_eq!(result.expect("result was not OK"), "unknown");
                });
            });
    }

    #[rstest]
    #[case(0, "Free for All")]
    #[case(1, "Duel")]
    #[case(2, "Race")]
    #[case(3, "Team Deathmatch")]
    #[case(4, "Clan Arena")]
    #[case(5, "Capture the Flag")]
    #[case(6, "One Flag")]
    #[case(8, "Harvester")]
    #[case(9, "Freeze Tag")]
    #[case(10, "Domination")]
    #[case(11, "Attack and Defend")]
    #[case(12, "Red Rover")]
    #[case(- 1, "unknown")]
    #[case(13, "unknown")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_type_returns_parsed_long_factory_name(
        _pyshinqlx_setup: (),
        #[case] g_gametype: i32,
        #[case] expected_string: &str,
    ) {
        MockEngineBuilder::default()
            .with_get_configstring(
                CS_SERVERINFO as u16,
                format!(r"\g_gametype\{g_gametype}"),
                1,
            )
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_gametype();
                    assert_eq!(result.expect("result was not OK"), expected_string);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_type_short_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_gametype_short();
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_type_short_for_unparseable_gametype(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\g_gametype\asdf", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_gametype_short();
                    assert_eq!(result.expect("result was not OK"), "N/A");
                });
            });
    }

    #[rstest]
    #[case(0, "ffa")]
    #[case(1, "duel")]
    #[case(2, "race")]
    #[case(3, "tdm")]
    #[case(4, "ca")]
    #[case(5, "ctf")]
    #[case(6, "1f")]
    #[case(8, "har")]
    #[case(9, "ft")]
    #[case(10, "dom")]
    #[case(11, "ad")]
    #[case(12, "rr")]
    #[case(- 1, "N/A")]
    #[case(13, "N/A")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_type_short_returns_parsed_long_factory_name(
        _pyshinqlx_setup: (),
        #[case] g_gametype: i32,
        #[case] expected_string: &str,
    ) {
        MockEngineBuilder::default()
            .with_get_configstring(
                CS_SERVERINFO as u16,
                format!(r"\g_gametype\{g_gametype}"),
                1,
            )
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_gametype_short();
                    assert_eq!(result.expect("result was not OK"), expected_string);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_map_returns_current_map(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\mapname\thunderstruck", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_map();
                    assert_eq!(result.expect("result was not OK"), "thunderstruck");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_map_info_finds_the_running_map_ignoring_case(_pyshinqlx_setup: ()) {
        let mut snapshot = crate::maps::scan::Snapshot::default();
        let info =
            crate::maps::model::MapInfo::assemble("Thunderstruck", None, Vec::new(), Vec::new());
        snapshot.maps.insert(info.key(), info);
        crate::maps::store::publish(snapshot);

        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\mapname\THUNDERSTRUCK", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let found = game.get_map_info().expect("result was not OK");
                    assert_eq!(
                        found.map(|info| info.0.name),
                        Some("Thunderstruck".to_owned())
                    );
                });
            });

        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\mapname\elsewhere", 2)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    assert!(game.get_map_info().expect("result was not OK").is_none());
                    assert!(
                        game.getattr("map_info")
                            .expect("result was not OK")
                            .is_none()
                    );
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_map_changes_current_map(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("map campgrounds", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_map("campgrounds").expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_map_title_gets_current_map(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            engine_api::store_map_titles(MapTitles {
                title: "eyetoeye".to_string(),
                ..MapTitles::default()
            });

            let game = Bound::new(py, default_game()).expect("this should not happen");

            assert_eq!(game.get_map_title().expect("result was not OK"), "eyetoeye");
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_map_subtitle1_gets_current_subtitle1(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            engine_api::store_map_titles(MapTitles {
                subtitle1: "Clan Arena".to_string(),
                ..MapTitles::default()
            });

            let game = Bound::new(py, default_game()).expect("this should not happen");

            assert_eq!(
                game.get_map_subtitle1().expect("result was not OK"),
                "Clan Arena"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_map_subtitle2_gets_current_subtitle2(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            engine_api::store_map_titles(MapTitles {
                subtitle2: "Awesome map!".to_string(),
                ..MapTitles::default()
            });

            let game = Bound::new(py, default_game()).expect("this should not happen");

            assert_eq!(
                game.get_map_subtitle2().expect("result was not OK"),
                "Awesome map!"
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_red_score_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_red_score();
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_red_score_returns_red_score(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SCORES1 as u16, "7", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_red_score();
                    assert_eq!(result.expect("result was not OK"), 7);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_red_score_defaults_when_unpareable(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SCORES1 as u16, "asdf", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_red_score();
                    assert_eq!(result.expect("result was not OK"), 0);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_blue_score_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_blue_score();
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_blue_score_returns_blue_score(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SCORES2 as u16, "5", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_blue_score();
                    assert_eq!(result.expect("result was not OK"), 5);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_blue_score_defaults_when_unparsable(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SCORES2 as u16, "asdf", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_blue_score();
                    assert_eq!(result.expect("result was not OK"), 0);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_state_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_state();
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[case("PRE_GAME", "warmup")]
    #[case("COUNT_DOWN", "countdown")]
    #[case("IN_PROGRESS", "in_progress")]
    #[case("ASDF", "ASDF")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_state_converts_gamestate_cvar(
        _pyshinqlx_setup: (),
        #[case] cvar_value: String,
        #[case] expected_return: &str,
    ) {
        MockEngineBuilder::default()
            .with_get_configstring(
                CS_SERVERINFO as u16,
                format!(r"\g_gameState\{cvar_value}"),
                1,
            )
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_state();

                    assert_eq!(result.expect("result was not OK"), expected_return);
                });
            });
    }

    #[rstest]
    #[case(roundStateState_t::PREGAME, "pregame")]
    #[case(roundStateState_t::ROUND_WARMUP, "round_warmup")]
    #[case(roundStateState_t::ROUND_SHUFFLE, "round_shuffle")]
    #[case(roundStateState_t::ROUND_BEGUN, "round_begun")]
    #[case(roundStateState_t::ROUND_OVER, "round_over")]
    #[case(roundStateState_t::POSTGAME, "postgame")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_round_state_names_the_state_of_the_level(
        _pyshinqlx_setup: (),
        #[case] state: roundStateState_t,
        #[case] expected_return: &str,
    ) {
        let current_level_try_get_ctx = MockCurrentLevel::try_get_context();
        current_level_try_get_ctx.expect().returning(move || {
            let mut mock_level = MockCurrentLevel::new();
            mock_level.expect_get_round_state().return_const(state);
            Ok(mock_level)
        });

        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            assert_eq!(
                game.get_round_state().expect("result was not OK"),
                expected_return
            );
            assert_eq!(
                game.getattr("round_state")
                    .and_then(|state| state.extract::<String>())
                    .expect("result was not OK"),
                expected_return
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_round_state_for_a_value_unknown_to_shinqlx(_pyshinqlx_setup: ()) {
        let current_level_try_get_ctx = MockCurrentLevel::try_get_context();
        current_level_try_get_ctx.expect().returning(|| {
            let mut mock_level = MockCurrentLevel::new();
            mock_level
                .expect_get_round_state()
                .return_const(roundStateState_t(42));
            Ok(mock_level)
        });

        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_round_state();
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_round_state_without_a_level(_pyshinqlx_setup: ()) {
        let current_level_try_get_ctx = MockCurrentLevel::try_get_context();
        current_level_try_get_ctx
            .expect()
            .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));

        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_round_state();
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn round_state_is_a_property_that_cannot_be_set(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            assert!(game.setattr("round_state", "postgame").is_err());
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_factory_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_factory();

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_factory_returns_factory(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\g_factory\ca", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_factory();

                    assert_eq!(result.expect("result was not OK"), "ca");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_factory_sets_factory_and_reloads(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("map theatreofpain ffa", 1)
            .with_get_configstring(CS_SERVERINFO as u16, r"\mapname\theatreofpain", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_factory("ffa").expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_factory_title_with_no_main_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = Bound::new(py, default_game()).expect("this should not happen");

            let result = game.get_factory_title();
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_factory_title_returns_factory_title(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\g_factoryTitle\Clan Arena", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_factory_title();

                    assert_eq!(result.expect("result was not OK"), "Clan Arena");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_hostname_returns_hostname(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\sv_hostname\Awesome server!", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_hostname();

                    assert_eq!(result.expect("result was not OK"), "Awesome server!");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_hostname_sets_new_hostname(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "sv_hostname", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "sv_hostname" && value == "More awesome server!" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_hostname("More awesome server!")
                        .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[case(0, false)]
    #[case(1, true)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_instagib_returns_instagib_setting(
        _pyshinqlx_setup: (),
        #[case] mode: i32,
        #[case] expected: bool,
    ) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, format!(r"\g_instagib\{mode}"), 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_instagib();

                    assert_eq!(result.expect("result was not OK"), expected);
                });
            });
    }

    #[rstest]
    #[case("0", false)]
    #[case("1", true)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_instagib_with_bool_value(
        _pyshinqlx_setup: (),
        #[case] instagib: &'static str,
        #[case] value_set: bool,
    ) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "g_instagib", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(move |cvar, value, flags| {
                        cvar == "g_instagib" && value == instagib && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_instagib(PyBool::new(py, value_set).as_any())
                        .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[case("0", 0)]
    #[case("1", 1)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_instagib_with_integer_value(
        _pyshinqlx_setup: (),
        #[case] instagib: &'static str,
        #[case] value_set: i32,
    ) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "g_instagib", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(move |cvar, value, flags| {
                        cvar == "g_instagib" && value == instagib && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_instagib(PyInt::new(py, value_set).as_any())
                        .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_instagib_with_invalid_value(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "g_instagib", |_| None, 0)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, _value, _flags| cvar == "g_instagib")
                    .times(0);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.set_instagib(PyString::intern(py, "asdf").as_any());

                    assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
                });
            });
    }

    #[rstest]
    #[case(0, false)]
    #[case(1, true)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_loadout_returns_instagib_setting(
        _pyshinqlx_setup: (),
        #[case] mode: i32,
        #[case] expected: bool,
    ) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, format!(r"\g_loadout\{mode}"), 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_loadout();

                    assert_eq!(result.expect("result was not OK"), expected);
                });
            });
    }

    #[rstest]
    #[case("0", false)]
    #[case("1", true)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_loadout_with_bool_value(
        _pyshinqlx_setup: (),
        #[case] loadout: &'static str,
        #[case] value_set: bool,
    ) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "g_loadout", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(move |cvar, value, flags| {
                        cvar == "g_loadout" && value == loadout && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_loadout(PyBool::new(py, value_set).as_any())
                        .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[case("0", 0)]
    #[case("1", 1)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_loadout_with_integer_value(
        _pyshinqlx_setup: (),
        #[case] loadout: &'static str,
        #[case] value_set: i32,
    ) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "g_loadout", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(move |cvar, value, flags| {
                        cvar == "g_loadout" && value == loadout && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_loadout(PyInt::new(py, value_set).as_any())
                        .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_loadout_with_invalid_value(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "g_loadout", |_| None, 0)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, _value, _flags| cvar == "g_loadout")
                    .times(0);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.set_loadout(PyString::intern(py, "asdf").as_any());

                    assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_maxclients_returns_maxclients(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\sv_maxclients\8", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_maxclients();

                    assert_eq!(result.expect("result was not OK"), 8);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_maxclients_sets_new_maxclients_value(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "sv_maxclients", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "sv_maxclients" && value == "32" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_maxclients(32).expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_timelimit_returns_timelimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\timelimit\20", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_timelimit();

                    assert_eq!(result.expect("result was not OK"), 20);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_timelimit_sets_new_timelimit_value(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "timelimit", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "timelimit" && value == "30" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_timelimit(30).expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_fraglimit_returns_fraglimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\fraglimit\10", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_fraglimit();

                    assert_eq!(result.expect("result was not OK"), 10);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_fraglimit_sets_new_fraglimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "fraglimit", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "fraglimit" && value == "20" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_fraglimit(20).expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_roundlimit_returns_roundlimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\roundlimit\11", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_roundlimit();

                    assert_eq!(result.expect("result was not OK"), 11);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_roundlimit_sets_new_roundlimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "roundlimit", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "roundlimit" && value == "13" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_roundlimit(13).expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_roundtimelimit_returns_roundtimelimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\roundtimelimit\240", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_roundtimelimit();

                    assert_eq!(result.expect("result was not OK"), 240);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_roundtimelimit_sets_new_roundtimelimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "roundtimelimit", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "roundtimelimit" && value == "150" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_roundtimelimit(150)
                        .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_scorelimit_returns_scorelimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\scorelimit\10", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_scorelimit();

                    assert_eq!(result.expect("result was not OK"), 10);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_scorelimit_sets_new_scorelimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "scorelimit", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "scorelimit" && value == "8" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_scorelimit(8).expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_capturelimit_returns_capturelimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\capturelimit\10", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_capturelimit();

                    assert_eq!(result.expect("result was not OK"), 10);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_capturelimit_sets_new_capturelimit(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "capturelimit", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "capturelimit" && value == "20" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.set_capturelimit(20);

                    assert!(result.is_ok());
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_teamsize_returns_teamsize(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\teamsize\4", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_teamsize();

                    assert_eq!(result.expect("result was not OK"), 4);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_teamsize_sets_new_teamsize(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "teamsize", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "teamsize" && value == "8" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_teamsize(8).expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_tags_returns_tags(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_SERVERINFO as u16, r"\sv_tags\tag1,tag2,tag3", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_tags();

                    assert_eq!(
                        result.expect("result was not OK"),
                        vec!["tag1", "tag2", "tag3"]
                    );
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_tags_with_string_tags(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "sv_tags", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "sv_tags" && value == "tag1,tag2,tag3" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_tags(PyString::intern(py, "tag1,tag2,tag3").as_any())
                        .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_tags_with_iterable_tags(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "sv_tags", |_| None, 1)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, value, flags| {
                        cvar == "sv_tags" && value == "tag1,tag2,tag3" && flags.is_none()
                    })
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_tags(
                        PyList::new(py, ["tag1", "tag2", "tag3"])
                            .expect("this should not happen")
                            .as_any(),
                    )
                    .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_tags_with_invalid_value(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_find_cvar(|cmd| cmd == "sv_tags", |_| None, 0)
            .configure(|mock_engine| {
                mock_engine
                    .expect_get_cvar()
                    .withf(|cvar, _value, _flags| cvar == "sv_tags")
                    .times(0);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.set_tags(PyInt::new(py, 42i32).as_any());
                    assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_workshop_items_returns_workshop_items(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_get_configstring(CS_STEAM_WORKSHOP_IDS as u16, "1234 5678 9101", 1)
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let result = game.get_workshop_items();

                    assert_eq!(result.expect("result was not OK"), vec![1234, 5678, 9101]);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_workshop_items_with_iterable_items(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_set_configstring()
                    .with(
                        predicate::eq(CS_STEAM_WORKSHOP_IDS as i32),
                        predicate::eq("1234 5678 9101"),
                    )
                    .times(1);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    game.set_workshop_items(
                        PyList::new(py, [1234, 5678, 9101])
                            .expect("this should not happen")
                            .as_any(),
                    )
                    .expect("this should not happen");
                });
            });
    }

    #[rstest]
    #[case::number(c"42")]
    #[case::text(c"'1234 5678'")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_workshop_items_with_invalid_value(_pyshinqlx_setup: (), #[case] value: &CStr) {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_set_configstring()
                    .with(
                        predicate::eq(CS_STEAM_WORKSHOP_IDS as i32),
                        predicate::always(),
                    )
                    .times(0);
            })
            .run(|| {
                Python::attach(|py| {
                    let game = Bound::new(py, default_game()).expect("this should not happen");

                    let value = py.eval(value, None, None).expect("a Python expression");
                    let result = game.set_workshop_items(&value);
                    assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn shuffle_forces_shuffle(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("forceshuffle", 1)
            .run(|| {
                let result = Python::attach(|py| Game::shuffle(&py.get_type::<Game>()));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn timeout_pauses_game(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("timeout", 1)
            .run(|| {
                let result = Python::attach(|py| Game::timeout(&py.get_type::<Game>()));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn timein_unpauses_game(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("timein", 1)
            .run(|| {
                let result = Python::attach(|py| Game::timein(&py.get_type::<Game>()));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn allready_readies_all_players(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("allready", 1)
            .run(|| {
                let result = Python::attach(|py| Game::allready(&py.get_type::<Game>()));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn pause_pauses_game(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("pause", 1)
            .run(|| {
                let result = Python::attach(|py| Game::pause(&py.get_type::<Game>()));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unpause_unpauses_game(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("unpause", 1)
            .run(|| {
                let result = Python::attach(|py| Game::unpause(&py.get_type::<Game>()));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn lock_with_invalid_team(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .configure(|_mock_engine| {})
            .run(|| {
                Python::attach(|py| {
                    let result = Game::lock(
                        &py.get_type::<Game>(),
                        Some(pyshinqlx_test_support::member_name(
                            PyString::new(py, "invalid_team").as_any(),
                        )),
                    );
                    assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn lock_with_no_team(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("lock", 1)
            .run(|| {
                let result = Python::attach(|py| Game::lock(&py.get_type::<Game>(), None));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[case("red")]
    #[case("RED")]
    #[case("free")]
    #[case("blue")]
    #[case("spectator")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn lock_a_specific_team(_pyshinqlx_setup: (), #[case] locked_team: &str) {
        MockEngineBuilder::default()
            .with_execute_console_command(format!("lock {}", locked_team.to_lowercase()), 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::lock(
                        &py.get_type::<Game>(),
                        Some(pyshinqlx_test_support::member_name(
                            PyString::new(py, locked_team).as_any(),
                        )),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unlock_with_invalid_team(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().run(|| {
            Python::attach(|py| {
                let result = Game::unlock(
                    &py.get_type::<Game>(),
                    Some(pyshinqlx_test_support::member_name(
                        PyString::new(py, "invalid_team").as_any(),
                    )),
                );
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unlock_with_no_team(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("unlock", 1)
            .run(|| {
                let result = Python::attach(|py| Game::unlock(&py.get_type::<Game>(), None));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[case("red")]
    #[case("RED")]
    #[case("free")]
    #[case("blue")]
    #[case("spectator")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unlock_a_specific_team(_pyshinqlx_setup: (), #[case] locked_team: &str) {
        MockEngineBuilder::default()
            .with_execute_console_command(format!("unlock {}", locked_team.to_lowercase()), 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::unlock(
                        &py.get_type::<Game>(),
                        Some(pyshinqlx_test_support::member_name(
                            PyString::new(py, locked_team).as_any(),
                        )),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn put_with_invalid_team(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::put(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                pyshinqlx_test_support::member_name(PyString::new(py, "invalid team").as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn put_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::put(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
                pyshinqlx_test_support::member_name(PyString::new(py, "red").as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[case("red")]
    #[case("RED")]
    #[case("free")]
    #[case("blue")]
    #[case("spectator")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn put_put_player_on_a_specific_team(_pyshinqlx_setup: (), #[case] new_team: &str) {
        MockEngineBuilder::default()
            .with_execute_console_command(format!("put 2 {}", new_team.to_lowercase()), 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::put(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                        pyshinqlx_test_support::member_name(PyString::new(py, new_team).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mute_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::mute(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn mute_mutes_player(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("mute 2", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::mute(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unmute_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::unmute(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unmute_unmutes_player(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("unmute 2", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::unmute(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn tempban_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::tempban(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn tempban_tempbans_player(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("tempban 2", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::tempban(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn ban_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::ban(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn ban_bans_player(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("ban 2", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::ban(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unban_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::unban(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn unban_unbans_player(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("unban 2", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::unban(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn opsay_sends_op_message(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("opsay asdf", 1)
            .run(|| {
                let result = Python::attach(|py| Game::opsay(&py.get_type::<Game>(), "asdf"));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn addadmin_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::addadmin(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn addadmin_adds_player_to_admins(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("addadmin 2", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::addadmin(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn addmod_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::addmod(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn addmod_adds_player_to_moderators(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("addmod 2", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::addmod(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn demote_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::demote(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn demote_demotes_player(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("demote 2", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::demote(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn abort_aborts_game(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("map_restart", 1)
            .run(|| {
                let result = Python::attach(|py| Game::abort(&py.get_type::<Game>()));
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn addscore_with_invalid_player(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::addscore(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::player_ref(PyInt::new(py, 2048i32).as_any()),
                42,
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn addscore_adds_score_to_player(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("addscore 2 42", 1)
            .run(|| {
                let result = Python::attach(|py| {
                    Game::addscore(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::player_ref(PyInt::new(py, 2i32).as_any()),
                        42,
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn addteamscore_with_invalid_team(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = Game::addteamscore(
                &py.get_type::<Game>(),
                pyshinqlx_test_support::member_name(PyString::new(py, "invalid_team").as_any()),
                42,
            );
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[case("red")]
    #[case("RED")]
    #[case("free")]
    #[case("blue")]
    #[case("spectator")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn addteamscore_adds_score_to_team(_pyshinqlx_setup: (), #[case] locked_team: &str) {
        MockEngineBuilder::default()
            .with_execute_console_command(
                format!("addteamscore {} 42", locked_team.to_lowercase()),
                1,
            )
            .run(|| {
                let result = Python::attach(|py| {
                    Game::addteamscore(
                        &py.get_type::<Game>(),
                        pyshinqlx_test_support::member_name(
                            PyString::new(py, locked_team).as_any(),
                        ),
                        42,
                    )
                });
                assert!(result.is_ok());
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn setmatchtime_sets_match_time(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .with_execute_console_command("setmatchtime 42", 1)
            .run(|| {
                let result = Python::attach(|py| Game::setmatchtime(&py.get_type::<Game>(), 42));
                assert!(result.is_ok());
            });
    }
}

#[cfg(test)]
mod game_property_tests {
    use pyo3::{
        exceptions::PyEnvironmentError,
        types::{PyBool, PyInt, PyList, PyString},
    };
    use rstest::rstest;

    use super::Game;
    use crate::{
        python::prelude::*,
        test_prelude::{pyshinqlx_setup, *},
    };

    fn game(py: Python<'_>) -> Bound<'_, Game> {
        Bound::new(
            py,
            Game {
                valid: true.into(),
                cached: false.into(),
            },
        )
        .expect("this should not happen")
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn cached_and_valid_do_not_need_the_engine(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let game = game(py);

            assert!(
                game.getattr("cached")
                    .is_ok_and(|cached| cached.to_string() == "False")
            );
            assert!(
                game.getattr("_valid")
                    .is_ok_and(|valid| valid.to_string() == "True")
            );
        });
    }

    #[rstest]
    #[case("map_title")]
    #[case("map_subtitle1")]
    #[case("map_subtitle2")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn map_titles_do_not_need_the_engine(_pyshinqlx_setup: (), #[case] property: &str) {
        Python::attach(|py| {
            let result = game(py).getattr(property);

            assert!(
                result
                    .as_ref()
                    .is_ok_and(|value| value.is_instance_of::<PyString>()),
                "{property}: {result:?}"
            );
        });
    }

    #[rstest]
    #[case("cvars")]
    #[case("type")]
    #[case("gametype")]
    #[case("type_short")]
    #[case("map")]
    #[case("red_score")]
    #[case("blue_score")]
    #[case("state")]
    #[case("factory")]
    #[case("factory_title")]
    #[case("hostname")]
    #[case("instagib")]
    #[case("loadout")]
    #[case("maxclients")]
    #[case("timelimit")]
    #[case("fraglimit")]
    #[case("roundlimit")]
    #[case("roundtimelimit")]
    #[case("scorelimit")]
    #[case("capturelimit")]
    #[case("teamsize")]
    #[case("tags")]
    #[case("workshop_items")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn reading_a_property_without_the_engine_raises_an_environment_error(
        _pyshinqlx_setup: (),
        #[case] property: &str,
    ) {
        Python::attach(|py| {
            let result = game(py).getattr(property);

            let is_environment_error = result
                .as_ref()
                .is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py));
            assert!(is_environment_error, "{property}: {result:?}");
        });
    }

    #[rstest]
    #[case("map", "campgrounds")]
    #[case("factory", "ca")]
    #[case("hostname", "My Server")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn writing_a_string_property_without_the_engine_raises_an_environment_error(
        _pyshinqlx_setup: (),
        #[case] property: &str,
        #[case] value: &str,
    ) {
        Python::attach(|py| {
            let result = game(py).setattr(property, PyString::new(py, value));

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[case("maxclients")]
    #[case("timelimit")]
    #[case("fraglimit")]
    #[case("roundlimit")]
    #[case("roundtimelimit")]
    #[case("scorelimit")]
    #[case("capturelimit")]
    #[case("teamsize")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn writing_a_numeric_property_without_the_engine_raises_an_environment_error(
        _pyshinqlx_setup: (),
        #[case] property: &str,
    ) {
        Python::attach(|py| {
            let result = game(py).setattr(property, PyInt::new(py, 8));

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[case("instagib")]
    #[case("loadout")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn writing_a_switch_property_without_the_engine_raises_an_environment_error(
        _pyshinqlx_setup: (),
        #[case] property: &str,
    ) {
        Python::attach(|py| {
            let result = game(py).setattr(property, PyBool::new(py, true));

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[case("tags", "ca")]
    #[case("workshop_items", "1234")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn writing_a_list_property_without_the_engine_raises_an_environment_error(
        _pyshinqlx_setup: (),
        #[case] property: &str,
        #[case] item: &str,
    ) {
        Python::attach(|py| {
            let list = PyList::new(py, [item]).expect("this should not happen");

            let result = game(py).setattr(property, list);

            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }
}

use core::hint::cold_path;
use core::str::FromStr;
use core::sync::atomic::{AtomicBool, Ordering};

use derive_more::Display;
use itertools::Itertools;
use pyo3::basic::CompareOp;
use pyo3::exceptions::{PyException, PyKeyError, PyNotImplementedError, PyValueError};
use pyo3::types::{IntoPyDict, PyBool, PyDict, PyNotImplemented, PyString, PyType};
use pyo3::{BoundObject, IntoPyObjectExt, create_exception, intern};

use super::{
    ConnectionStates, MemberName, PlayerRef, Teams, addadmin, addmod, addscore, ban, demote, mute,
    put, tempban, unmute,
};
use crate::domain::messages;
use crate::domain::player_control::{PlayerChange, PlayerEvent};
use crate::engine::types::{CS_PLAYERS, clientState_t, privileges_t, weapon_t};
use crate::python::channels::AbstractChannelMethods;
use crate::python::prelude::*;
use crate::python::{
    Flight, Holdable, PlayerInfo, PlayerState, PlayerStats, Plugin, Powerups, TellChannel, Vector3,
    Weapons, embed,
};
use crate::{composition, python};

create_exception!(
    pyshinqlx_module,
    NonexistentPlayerError,
    PyException,
    "An exception that is raised when a player that disconnected is being used as if the player were still present."
);

mod dummy;
pub(crate) use self::dummy::{AbstractDummyPlayer, RconDummyPlayer};

impl FromStr for privileges_t {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "none" => Ok(privileges_t::PRIV_NONE),
            "mod" => Ok(privileges_t::PRIV_MOD),
            "admin" => Ok(privileges_t::PRIV_ADMIN),
            _ => {
                cold_path();
                Err("Invalid privilege level.")
            }
        }
    }
}

impl FromStr for weapon_t {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "g" => Ok(weapon_t::WP_GAUNTLET),
            "mg" => Ok(weapon_t::WP_MACHINEGUN),
            "sg" => Ok(weapon_t::WP_SHOTGUN),
            "gl" => Ok(weapon_t::WP_GRENADE_LAUNCHER),
            "rl" => Ok(weapon_t::WP_ROCKET_LAUNCHER),
            "lg" => Ok(weapon_t::WP_LIGHTNING),
            "rg" => Ok(weapon_t::WP_RAILGUN),
            "pg" => Ok(weapon_t::WP_PLASMAGUN),
            "bfg" => Ok(weapon_t::WP_BFG),
            "gh" => Ok(weapon_t::WP_GRAPPLING_HOOK),
            "ng" => Ok(weapon_t::WP_NAILGUN),
            "pl" => Ok(weapon_t::WP_PROX_LAUNCHER),
            "cg" => Ok(weapon_t::WP_CHAINGUN),
            "hmg" => Ok(weapon_t::WP_HMG),
            "hands" => Ok(weapon_t::WP_HANDS),
            _ => {
                cold_path();
                Err("invalid weapon".to_string())
            }
        }
    }
}

/// A class that represents a player on the server.
#[pyclass(
    module = "_player",
    name = "Player",
    subclass,
    frozen,
    str,
    from_py_object
)]
#[derive(Debug, Display)]
#[display("{}", name.read())]
pub(crate) struct Player {
    pub(crate) valid: AtomicBool,
    #[pyo3(name = "_id", get)]
    pub(crate) id: i32,
    pub(crate) player_info: parking_lot::RwLock<PlayerInfo>,
    #[pyo3(name = "_userinfo", get)]
    pub(crate) user_info: String,
    #[pyo3(name = "_steam_id", get)]
    pub(crate) steam_id: i64,
    pub(crate) name: parking_lot::RwLock<String>,
}

impl Clone for Player {
    fn clone(&self) -> Self {
        Self {
            valid: self.valid.load(Ordering::Acquire).into(),
            id: self.id,
            player_info: self.player_info.read().to_owned().into(),
            user_info: self.user_info.to_owned(),
            steam_id: self.steam_id,
            name: self.name.read().to_owned().into(),
        }
    }
}

impl PartialEq for Player {
    fn eq(&self, other: &Self) -> bool {
        self.valid.load(Ordering::Acquire) == other.valid.load(Ordering::Acquire)
            && self.id == other.id
            && *self.player_info.read() == *other.player_info.read()
            && self.user_info == other.user_info
            && self.steam_id == other.steam_id
            && *self.name.read() == *other.name.read()
    }
}

impl From<PlayerInfo> for Player {
    fn from(player_info: PlayerInfo) -> Self {
        // When a player connects, the name field in the client struct has yet to be initialized,
        // so we fall back to the userinfo and try parse it ourselves to get the name if needed.
        let name = if player_info.name.is_empty() {
            python::parse_variables(&player_info.userinfo)
                .get("name")
                .unwrap_or_default()
        } else {
            player_info.name.to_owned()
        };

        Player {
            valid: true.into(),
            id: player_info.client_id,
            user_info: player_info.userinfo.to_owned(),
            steam_id: player_info.steam_id,
            player_info: player_info.into(),
            name: name.into(),
        }
    }
}

impl Player {
    /// Creates a player for the client id. Without further information the player data is
    /// read from the engine. Unlike `py_new` this cannot fail.
    pub(crate) fn from_client_id(client_id: i32, info: Option<PlayerInfo>) -> Self {
        Player {
            id: client_id,
            ..Player::from(info.unwrap_or_else(|| PlayerInfo::from(client_id)))
        }
    }
}

#[pymethods]
impl Player {
    #[new]
    #[pyo3(signature = (client_id, info = None), text_signature = "(client_id, info = None)")]
    pub(crate) fn py_new(client_id: i32, info: Option<PlayerInfo>) -> PyResult<Self> {
        Ok(Self::from_client_id(client_id, info))
    }

    fn __repr__(slf: &Bound<'_, Self>) -> String {
        let Ok(classname) = slf.get_type().qualname() else {
            cold_path();
            return "NonexistentPlayer".to_string();
        };
        let id = slf.get_id();
        let clean_name = slf.get_clean_name();
        let steam_id = slf.get_steam_id();

        if !slf.get().valid.load(Ordering::Acquire) {
            format!("{classname}(INVALID:'{clean_name}':{steam_id})")
        } else {
            format!("{classname}({id}:'{clean_name}':{steam_id})")
        }
    }

    fn __contains__(slf: &Bound<'_, Self>, item: &str) -> PyResult<bool> {
        slf.__contains__(item)
    }

    fn __getitem__(slf: &Bound<'_, Self>, item: &str) -> PyResult<String> {
        slf.__getitem__(item)
    }

    fn __richcmp__<'py>(
        slf: &Bound<'py, Self>,
        other: &Bound<'py, PyAny>,
        op: CompareOp,
    ) -> PyResult<Borrowed<'py, 'py, PyAny>> {
        let negate = match op {
            CompareOp::Eq => false,
            CompareOp::Ne => true,
            _ => return Ok(PyNotImplemented::get(slf.py()).into_any()),
        };
        let steam_id = slf.get().steam_id;
        let equal = other
            .cast::<Self>()
            .map(|other_player| other_player.get().steam_id == steam_id)
            .ok()
            .or_else(|| {
                other
                    .extract::<i64>()
                    .ok()
                    .map(|other_steam_id| other_steam_id == steam_id)
            })
            .unwrap_or(false);
        Ok(PyBool::new(slf.py(), equal != negate).into_any())
    }

    /// Update the player information with the latest data.
    fn update(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.update()
    }

    #[pyo3(
    name = "_invalidate",
    signature = (e = "The player does not exist anymore. Did the player disconnect?"),
    text_signature = "($self, e = \"The player does not exist anymore. Did the player disconnect?\")"
    )]
    fn invalidate(slf: &Bound<'_, Self>, e: &str) -> PyResult<()> {
        slf.invalidate(e)
    }

    /// The cvars the player has set.
    #[getter(cvars)]
    fn get_cvars<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyDict>> {
        slf.get_cvars()
    }

    #[setter(cvars)]
    fn set_cvars(slf: &Bound<'_, Self>, new_cvars: &Bound<'_, PyDict>) -> PyResult<()> {
        slf.set_cvars(new_cvars)
    }

    /// The `steam_id` of the player.
    #[getter(steam_id)]
    fn get_steam_id(slf: &Bound<'_, Self>) -> i64 {
        slf.get_steam_id()
    }

    /// The `id` on the server of the player.
    #[getter(id)]
    fn get_id(slf: &Bound<'_, Self>) -> i32 {
        slf.get_id()
    }

    /// The ip of the player.
    #[getter(ip)]
    fn get_ip(slf: &Bound<'_, Self>) -> String {
        slf.get_ip()
    }

    /// The clan of the player.
    #[getter(clan)]
    fn get_clan(slf: &Bound<'_, Self>) -> String {
        slf.get_clan()
    }

    #[setter(clan)]
    fn set_clan(slf: &Bound<'_, Self>, tag: &str) {
        slf.set_clan(tag)
    }

    /// The name of the player.
    #[getter(name)]
    fn get_name(slf: &Bound<'_, Self>) -> String {
        slf.get_name()
    }

    #[setter(name)]
    fn set_name(slf: &Bound<'_, Self>, value: &str) -> PyResult<()> {
        slf.set_name(value)
    }

    /// The cleaned name of the player, stripped by color codes.
    #[getter(clean_name)]
    fn get_clean_name(slf: &Bound<'_, Self>) -> String {
        slf.get_clean_name()
    }

    /// The port the player is connecting from.
    #[getter(qport)]
    fn get_qport(slf: &Bound<'_, Self>) -> i32 {
        slf.get_qport()
    }

    /// The team of the player.
    #[getter(team)]
    pub(crate) fn get_team(&self, _py: Python<'_>) -> PyResult<String> {
        match Teams::from(self.player_info.read().team) {
            Teams::Invalid => {
                cold_path();
                Err(PyValueError::new_err("invalid team"))
            }
            team => Ok(team.to_string()),
        }
    }

    #[setter(team)]
    fn set_team(slf: &Bound<'_, Self>, new_team: MemberName) -> PyResult<()> {
        slf.set_team(new_team.as_str())
    }

    /// The values of `color1` and `color2` in the player's cvars.
    #[getter(colors)]
    fn get_colors(slf: &Bound<'_, Self>) -> (f32, f32) {
        slf.get_colors()
    }

    #[setter(colors)]
    fn set_colors(slf: &Bound<'_, Self>, new: (i32, i32)) -> PyResult<()> {
        slf.set_colors(new)
    }

    /// The model of the player.
    #[getter(model)]
    fn get_model(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_model()
    }

    #[setter(model)]
    fn set_model(slf: &Bound<'_, Self>, value: &str) -> PyResult<()> {
        slf.set_model(value)
    }

    /// The headmodel of the player.
    #[getter(headmodel)]
    fn get_headmodel(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_headmodel()
    }

    #[setter(headmodel)]
    fn set_headmodel(slf: &Bound<'_, Self>, value: &str) -> PyResult<()> {
        slf.set_headmodel(value)
    }

    /// The handicap of the player.
    #[getter(handicap)]
    fn get_handicap(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_handicap()
    }

    #[setter(handicap)]
    fn set_handicap(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_handicap(value)
    }

    /// The autohop setting of the player.
    #[getter(autohop)]
    fn get_autohop(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_autohop()
    }

    #[setter(autohop)]
    fn set_autohop(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_autohop(value)
    }

    /// The autoaction setting of the player.
    #[getter(autoaction)]
    fn get_autoaction(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_autoaction()
    }

    #[setter(autoaction)]
    fn set_autoaction(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_autoaction(value)
    }

    /// The predictitems setting of the player.
    #[getter(predictitems)]
    fn get_predictitems(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_predictitems()
    }

    #[setter(predictitems)]
    fn set_predictitems(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_predictitems(value)
    }

    /// The connection state of the player.
    #[getter(connection_state)]
    fn get_connection_state(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_connection_state()
    }

    /// The `PlayerState` of the player.
    #[getter(state)]
    fn get_state(slf: &Bound<'_, Self>) -> PyResult<Option<PlayerState>> {
        slf.get_state()
    }

    /// The privileges of the player, `None` without any.
    #[getter(privileges)]
    fn get_privileges(slf: &Bound<'_, Self>) -> Option<String> {
        slf.get_privileges()
    }

    #[setter(privileges)]
    fn set_privileges(slf: &Bound<'_, Self>, value: Option<MemberName>) -> PyResult<()> {
        slf.set_privileges(value.as_ref().map(MemberName::as_str))
    }

    /// The country of the player.
    #[getter(country)]
    fn get_country(slf: &Bound<'_, Self>) -> PyResult<String> {
        slf.get_country()
    }

    #[setter(country)]
    fn set_country(slf: &Bound<'_, Self>, value: &str) -> PyResult<()> {
        slf.set_country(value)
    }

    #[getter(_valid)]
    fn get_valid(slf: &Bound<'_, Self>) -> bool {
        slf.get_valid()
    }

    /// Whether the player is valid.
    #[getter(valid)]
    fn is_valid(slf: &Bound<'_, Self>) -> bool {
        slf.get_valid()
    }

    /// The player's stats.
    #[getter(stats)]
    fn get_stats(slf: &Bound<'_, Self>) -> PyResult<Option<PlayerStats>> {
        slf.get_stats()
    }

    /// Whether the player is a bot of the server.
    #[getter(is_bot)]
    fn get_is_bot(slf: &Bound<'_, Self>) -> PyResult<bool> {
        embed::pyshinqlx_player_is_bot(slf.py(), slf.get().id)
    }

    /// The permission level of the player, 0 to 5.
    #[getter(permission)]
    fn get_permission(slf: &Bound<'_, Self>) -> i32 {
        composition::permission_levels().effective_level(slf.get().steam_id)
    }

    /// The player's current ping.
    #[getter(ping)]
    fn get_ping(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_ping()
    }

    #[pyo3(signature = (reset = false, **kwargs), text_signature = "($self, reset = False, **kwargs)")]
    /// Gather or set the player's position.
    fn position<'py>(
        slf: &Bound<'py, Self>,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Vector3>> {
        slf.position(reset, kwargs)
    }

    #[pyo3(signature = (reset = false, **kwargs), text_signature = "($self, reset = False, **kwargs)")]
    /// Gather or set the player's velocity.
    fn velocity<'py>(
        slf: &Bound<'py, Self>,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Vector3>> {
        slf.velocity(reset, kwargs)
    }

    #[pyo3(signature = (reset = false, **kwargs), text_signature = "($self, reset = False, **kwargs)")]
    /// Gather or set the player's weapons.
    fn weapons<'py>(
        slf: &Bound<'py, Self>,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Weapons>> {
        slf.weapons(reset, kwargs)
    }

    #[pyo3(signature = (new_weapon = None), text_signature = "($self, new_weapon = None)")]
    /// Gather or set the player's currently held weapon.
    fn weapon<'py>(
        slf: &Bound<'py, Self>,
        new_weapon: Option<Bound<'py, PyAny>>,
    ) -> PyResult<StateReading<i32>> {
        slf.weapon(new_weapon)
    }

    #[pyo3(signature = (reset = false, **kwargs), text_signature = "($self, reset = False, **kwargs)")]
    /// Gather or set the player's ammos.
    fn ammo<'py>(
        slf: &Bound<'py, Self>,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Weapons>> {
        slf.ammo(reset, kwargs)
    }

    #[pyo3(signature = (reset = false, **kwargs), text_signature = "($self, reset = False, **kwargs)")]
    /// Gather or set the player's powerups.
    fn powerups<'py>(
        slf: &Bound<'py, Self>,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Powerups>> {
        slf.powerups(reset, kwargs)
    }

    /// The holdable of the player as the name of a `Holdable`.
    #[getter(holdable)]
    fn get_holdable(slf: &Bound<'_, Self>) -> PyResult<Option<String>> {
        slf.get_holdable()
    }

    #[setter(holdable)]
    fn set_holdable(slf: &Bound<'_, Self>, holdable: Option<MemberName>) -> PyResult<()> {
        slf.set_holdable(holdable.as_ref().map(MemberName::as_str))
    }

    /// Drop the player's holdable.
    fn drop_holdable(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.drop_holdable()
    }

    #[pyo3(signature = (reset = false, **kwargs), text_signature = "($self, reset = False, **kwargs)")]
    /// Gather or set the player's flight parameters.
    fn flight<'py>(
        slf: &Bound<'py, Self>,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Flight>> {
        slf.flight(reset, kwargs)
    }

    /// Where the player is.
    #[getter(location)]
    fn get_location(slf: &Bound<'_, Self>) -> PyResult<Vector3> {
        slf.get_location()
    }

    #[setter(location)]
    fn set_location(slf: &Bound<'_, Self>, value: Vector3) -> PyResult<()> {
        slf.set_location(&value).map(|_| ())
    }

    /// The velocity of the player.
    #[getter(speed)]
    fn get_speed(slf: &Bound<'_, Self>) -> PyResult<Vector3> {
        slf.get_speed()
    }

    #[setter(speed)]
    fn set_speed(slf: &Bound<'_, Self>, value: Vector3) -> PyResult<()> {
        slf.set_speed(&value).map(|_| ())
    }

    /// The weapons that the player carries.
    #[getter(weapon_loadout)]
    fn get_weapon_loadout(slf: &Bound<'_, Self>) -> PyResult<Weapons> {
        slf.get_weapon_loadout()
    }

    #[setter(weapon_loadout)]
    fn set_weapon_loadout(slf: &Bound<'_, Self>, value: Weapons) -> PyResult<()> {
        slf.set_weapon_loadout(&value).map(|_| ())
    }

    /// How much ammunition the player has for each weapon.
    #[getter(ammo_counts)]
    fn get_ammo_counts(slf: &Bound<'_, Self>) -> PyResult<Weapons> {
        slf.get_ammo_counts()
    }

    #[setter(ammo_counts)]
    fn set_ammo_counts(slf: &Bound<'_, Self>, value: Weapons) -> PyResult<()> {
        slf.set_ammo_counts(&value).map(|_| ())
    }

    /// How long each powerup of the player lasts.
    #[getter(powerup_times)]
    fn get_powerup_times(slf: &Bound<'_, Self>) -> PyResult<Powerups> {
        slf.get_powerup_times()
    }

    #[setter(powerup_times)]
    fn set_powerup_times(slf: &Bound<'_, Self>, value: Powerups) -> PyResult<()> {
        slf.set_powerup_times(&value).map(|_| ())
    }

    /// The flight parameters of the player.
    #[getter(flight_state)]
    fn get_flight_state(slf: &Bound<'_, Self>) -> PyResult<Flight> {
        slf.get_flight_state()
    }

    #[setter(flight_state)]
    fn set_flight_state(slf: &Bound<'_, Self>, value: Flight) -> PyResult<()> {
        slf.set_flight_state(&value).map(|_| ())
    }

    /// The noclip setting of the player.
    #[getter(noclip)]
    fn get_noclip(slf: &Bound<'_, Self>) -> PyResult<bool> {
        slf.get_noclip()
    }

    #[setter(noclip)]
    fn set_noclip(slf: &Bound<'_, Self>, value: &Bound<'_, PyAny>) -> PyResult<()> {
        slf.set_noclip(value)
    }

    /// The health value of the player.
    #[getter(health)]
    fn get_health(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_health()
    }

    #[setter(health)]
    fn set_health(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_health(value)
    }

    /// The armor value of the player.
    #[getter(armor)]
    fn get_armor(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_armor()
    }

    #[setter(armor)]
    fn set_armor(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_armor(value)
    }

    /// Whether the player is alive or not.
    #[getter(is_alive)]
    fn get_is_alive(slf: &Bound<'_, Self>) -> PyResult<bool> {
        slf.get_is_alive()
    }

    #[setter(is_alive)]
    fn set_is_alive(slf: &Bound<'_, Self>, value: bool) -> PyResult<()> {
        slf.set_is_alive(value)
    }

    /// Whether the player is frozen.
    #[getter(is_frozen)]
    fn get_is_frozen(slf: &Bound<'_, Self>) -> PyResult<bool> {
        slf.get_is_frozen()
    }

    /// Whether the player is typing a chat message.
    #[getter(is_chatting)]
    fn get_is_chatting(slf: &Bound<'_, Self>) -> PyResult<bool> {
        slf.get_is_chatting()
    }

    /// The player's score.
    #[getter(score)]
    fn get_score(slf: &Bound<'_, Self>) -> PyResult<i32> {
        slf.get_score()
    }

    #[setter(score)]
    fn set_score(slf: &Bound<'_, Self>, value: i32) -> PyResult<()> {
        slf.set_score(value)
    }

    /// The player's client channel.
    #[getter(channel)]
    fn get_channel<'py>(slf: &Bound<'py, Self>) -> Option<Bound<'py, TellChannel>> {
        slf.get_channel()
    }

    /// Center print the provided `msg` to this player.
    fn center_print(slf: &Bound<'_, Self>, msg: &str) -> PyResult<()> {
        slf.center_print(msg)
    }

    /// Play a sound to this player.
    fn play_sound(slf: &Bound<'_, Self>, sound_path: &str) -> PyResult<bool> {
        Plugin::play_sound(
            &slf.py().get_type::<Plugin>(),
            sound_path,
            Some(PlayerRef::Player(slf.clone())),
        )
    }

    /// Play a music to this player.
    fn play_music(slf: &Bound<'_, Self>, music_path: &str) -> PyResult<bool> {
        Plugin::play_music(
            &slf.py().get_type::<Plugin>(),
            music_path,
            Some(PlayerRef::Player(slf.clone())),
        )
    }

    /// Stop the sounds playing for this player.
    fn stop_sound(slf: &Bound<'_, Self>) -> PyResult<()> {
        Plugin::stop_sound(
            &slf.py().get_type::<Plugin>(),
            Some(PlayerRef::Player(slf.clone())),
        )
    }

    /// Stop the music playing for this player.
    fn stop_music(slf: &Bound<'_, Self>) -> PyResult<()> {
        Plugin::stop_music(
            &slf.py().get_type::<Plugin>(),
            Some(PlayerRef::Player(slf.clone())),
        )
    }

    #[pyo3(signature = (msg, **kwargs))]
    /// Send this player a message only visible to them.
    fn tell<'py>(
        slf: &Bound<'py, Self>,
        msg: &str,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<()> {
        slf.tell(msg, kwargs)
    }

    #[pyo3(signature = (reason = ""), text_signature = "($self, reason = \"\")")]
    /// Kick the player with an optional reason.
    fn kick(slf: &Bound<'_, Self>, reason: &str) -> PyResult<()> {
        slf.kick(reason)
    }

    /// Ban the player (permanently) from the server.
    fn ban(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.ban()
    }

    /// Temporarily ban the player from the server.
    fn tempban(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.tempban()
    }

    /// Grant the player admin permissions.
    fn addadmin(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.addadmin()
    }

    /// Grant the player moderation permissions.
    fn addmod(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.addmod()
    }

    /// Demote the player, i.e. stripping away all their permissions.
    fn demote(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.demote()
    }

    /// Mute the player.
    fn mute(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.mute()
    }

    /// Unmute the player.
    fn unmute(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.unmute()
    }

    /// Put a player on a specific team.
    pub(crate) fn put(slf: &Bound<'_, Self>, team: MemberName) -> PyResult<()> {
        slf.put(team.as_str())
    }

    /// Add the given score to the player.
    fn addscore(slf: &Bound<'_, Self>, score: i32) -> PyResult<()> {
        slf.addscore(score)
    }

    /// Switch the player with `other_player` on the respective teams.
    fn switch(slf: &Bound<'_, Self>, other_player: &Bound<'_, Player>) -> PyResult<()> {
        slf.switch(other_player)
    }

    #[pyo3(signature = (damage = 0), text_signature = "($self, damage = 0)")]
    /// Slap the player and deal the provided amount of damage.
    fn slap(slf: &Bound<'_, Self>, damage: i32) -> PyResult<()> {
        slf.slap(damage)
    }

    /// Slay (kill) the player instantly.
    fn slay(slf: &Bound<'_, Self>) -> PyResult<()> {
        slf.slay()
    }

    /// Kill the player in the game with a means of death.
    fn slay_with_mod(slf: &Bound<'_, Self>, means_of_death: i32) -> PyResult<()> {
        slf.slay_with_mod(means_of_death)
    }

    #[classmethod]
    /// Retrieve all players.
    pub(crate) fn all_players(cls: &Bound<'_, PyType>) -> PyResult<Vec<Player>> {
        let players_info = embed::pyshinqlx_players_info(cls.py())?;
        cls.py().detach(|| {
            Ok(players_info
                .into_iter()
                .flatten()
                .map(Player::from)
                .collect())
        })
    }
}

/// What a player state accessor gives back: the current value, or whether an update took effect.
#[derive(Debug, PartialEq)]
pub(crate) enum StateReading<T> {
    Current(T),
    Written(bool),
}

#[cfg(test)]
impl<T> StateReading<T> {
    pub(crate) fn current(self) -> Option<T> {
        match self {
            Self::Current(value) => Some(value),
            Self::Written(_) => None,
        }
    }

    pub(crate) fn written(self) -> Option<bool> {
        match self {
            Self::Current(_) => None,
            Self::Written(written) => Some(written),
        }
    }
}

impl<'py, T> IntoPyObject<'py> for StateReading<T>
where
    T: IntoPyObject<'py>,
{
    type Error = PyErr;
    type Output = Bound<'py, PyAny>;
    type Target = PyAny;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        match self {
            Self::Current(value) => value.into_bound_py_any(py),
            Self::Written(written) => written.into_bound_py_any(py),
        }
    }
}

fn set_userinfo_int(
    player: &Bound<'_, Player>,
    key: &str,
    value: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let new_value = value.str()?.to_string();
    if new_value.parse::<i32>().is_err() {
        cold_path();
        let error_msg = format!("invalid literal for int() with base 10: '{new_value}'");
        return Err(PyValueError::new_err(error_msg));
    }

    let mut new_cvars = python::parse_variables(&player.get().player_info.read().userinfo);
    new_cvars.set(key, &new_value);
    let new_cvars_string: String = new_cvars.into();

    let client_command = format!("userinfo \"{new_cvars_string}\"");
    embed::pyshinqlx_client_command(player.py(), player.get().id, &client_command).map(|_| ())
}

fn kwarg_or(kwargs: &Bound<'_, PyDict>, key: &str, current: i32) -> PyResult<i32> {
    kwargs
        .get_item(PyString::new(kwargs.py(), key))?
        .map_or(Ok(current), |value| value.extract::<i32>())
}

fn powerups_from_kwargs(kwargs: &Bound<'_, PyDict>, current: &Powerups) -> PyResult<Powerups> {
    let item = |key: &str, value: i32| -> PyResult<i32> {
        kwargs
            .get_item(PyString::new(kwargs.py(), key))?
            .map_or(Ok(value), |seconds| {
                seconds
                    .extract::<f32>()
                    .map(|seconds| (seconds * 1000.0).floor() as i32)
            })
    };
    Ok(Powerups(
        item("quad", current.0)?,
        item("battlesuit", current.1)?,
        item("haste", current.2)?,
        item("invisibility", current.3)?,
        item("regeneration", current.4)?,
        item("invulnerability", current.5)?,
    ))
}

fn weapons_from_kwargs(kwargs: &Bound<'_, PyDict>, current: &Weapons) -> PyResult<Weapons> {
    let item = |key, value| kwarg_or(kwargs, key, value);
    Ok(Weapons(
        item("g", current.0)?,
        item("mg", current.1)?,
        item("sg", current.2)?,
        item("gl", current.3)?,
        item("rl", current.4)?,
        item("lg", current.5)?,
        item("rg", current.6)?,
        item("pg", current.7)?,
        item("bfg", current.8)?,
        item("gh", current.9)?,
        item("ng", current.10)?,
        item("pl", current.11)?,
        item("cg", current.12)?,
        item("hmg", current.13)?,
        item("hands", current.14)?,
    ))
}

pub(crate) trait PlayerMethods<'py> {
    fn __contains__(&self, item: &str) -> PyResult<bool>;
    fn __getitem__(&self, item: &str) -> PyResult<String>;
    fn update(&self) -> PyResult<()>;
    fn invalidate(&self, e: &str) -> PyResult<()>;
    fn get_cvars(&self) -> PyResult<Bound<'py, PyDict>>;
    fn set_cvars(&self, new_cvars: &Bound<'_, PyDict>) -> PyResult<()>;
    fn get_steam_id(&self) -> i64;
    fn get_id(&self) -> i32;
    fn get_ip(&self) -> String;
    fn get_clan(&self) -> String;
    fn set_clan(&self, tag: &str);
    fn get_name(&self) -> String;
    fn set_name(&self, value: &str) -> PyResult<()>;
    fn get_clean_name(&self) -> String;
    fn get_qport(&self) -> i32;
    #[cfg_attr(not(test), allow(dead_code, reason = "only called from tests"))]
    fn get_team(&self) -> PyResult<String>;
    fn set_team(&self, new_team: &str) -> PyResult<()>;
    fn get_colors(&self) -> (f32, f32);
    fn set_colors(&self, new: (i32, i32)) -> PyResult<()>;
    fn get_model(&self) -> PyResult<String>;
    fn set_model(&self, value: &str) -> PyResult<()>;
    fn get_headmodel(&self) -> PyResult<String>;
    fn set_headmodel(&self, value: &str) -> PyResult<()>;
    fn get_handicap(&self) -> PyResult<String>;
    fn set_handicap(&self, value: &Bound<'py, PyAny>) -> PyResult<()>;
    fn get_autohop(&self) -> PyResult<i32>;
    fn set_autohop(&self, value: &Bound<'py, PyAny>) -> PyResult<()>;
    fn get_autoaction(&self) -> PyResult<i32>;
    fn set_autoaction(&self, value: &Bound<'py, PyAny>) -> PyResult<()>;
    fn get_predictitems(&self) -> PyResult<i32>;
    fn set_predictitems(&self, value: &Bound<'py, PyAny>) -> PyResult<()>;
    fn get_connection_state(&self) -> PyResult<String>;
    fn get_state(&self) -> PyResult<Option<PlayerState>>;
    fn get_privileges(&self) -> Option<String>;
    fn set_privileges(&self, value: Option<&str>) -> PyResult<()>;
    fn get_country(&self) -> PyResult<String>;
    fn set_country(&self, value: &str) -> PyResult<()>;
    fn get_valid(&self) -> bool;
    fn get_stats(&self) -> PyResult<Option<PlayerStats>>;
    fn get_ping(&self) -> PyResult<i32>;
    fn position(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Vector3>>;
    fn velocity(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Vector3>>;
    fn weapons(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Weapons>>;
    fn weapon(&self, new_weapon: Option<Bound<'py, PyAny>>) -> PyResult<StateReading<i32>>;
    fn ammo(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Weapons>>;
    fn powerups(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Powerups>>;
    fn get_holdable(&self) -> PyResult<Option<String>>;
    fn set_holdable(&self, holdable: Option<&str>) -> PyResult<()>;
    fn drop_holdable(&self) -> PyResult<()>;
    fn flight(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Flight>>;
    fn get_location(&self) -> PyResult<Vector3>;
    fn set_location(&self, value: &Vector3) -> PyResult<bool>;
    fn get_speed(&self) -> PyResult<Vector3>;
    fn set_speed(&self, value: &Vector3) -> PyResult<bool>;
    fn get_weapon_loadout(&self) -> PyResult<Weapons>;
    fn set_weapon_loadout(&self, value: &Weapons) -> PyResult<bool>;
    fn get_ammo_counts(&self) -> PyResult<Weapons>;
    fn set_ammo_counts(&self, value: &Weapons) -> PyResult<bool>;
    fn get_powerup_times(&self) -> PyResult<Powerups>;
    fn set_powerup_times(&self, value: &Powerups) -> PyResult<bool>;
    fn get_flight_state(&self) -> PyResult<Flight>;
    fn set_flight_state(&self, value: &Flight) -> PyResult<bool>;
    fn get_noclip(&self) -> PyResult<bool>;
    fn set_noclip(&self, value: &Bound<'py, PyAny>) -> PyResult<()>;
    fn get_health(&self) -> PyResult<i32>;
    fn set_health(&self, value: i32) -> PyResult<()>;
    fn get_armor(&self) -> PyResult<i32>;
    fn set_armor(&self, value: i32) -> PyResult<()>;
    fn get_is_alive(&self) -> PyResult<bool>;
    fn set_is_alive(&self, value: bool) -> PyResult<()>;
    fn get_is_frozen(&self) -> PyResult<bool>;
    fn get_is_chatting(&self) -> PyResult<bool>;
    fn get_score(&self) -> PyResult<i32>;
    fn set_score(&self, value: i32) -> PyResult<()>;
    fn get_channel(&self) -> Option<Bound<'py, TellChannel>>;
    fn center_print(&self, msg: &str) -> PyResult<()>;
    fn tell(&self, msg: &str, kwargs: Option<&Bound<'py, PyDict>>) -> PyResult<()>;
    fn kick(&self, reason: &str) -> PyResult<()>;
    fn ban(&self) -> PyResult<()>;
    fn tempban(&self) -> PyResult<()>;
    fn addadmin(&self) -> PyResult<()>;
    fn addmod(&self) -> PyResult<()>;
    fn demote(&self) -> PyResult<()>;
    fn mute(&self) -> PyResult<()>;
    fn unmute(&self) -> PyResult<()>;
    fn put(&self, team: &str) -> PyResult<()>;
    fn addscore(&self, score: i32) -> PyResult<()>;
    fn switch(&self, other_player: &Bound<'py, Player>) -> PyResult<()>;
    fn slap(&self, damage: i32) -> PyResult<()>;
    fn slay(&self) -> PyResult<()>;
    fn slay_with_mod(&self, means_of_death: i32) -> PyResult<()>;
}

impl<'py> PlayerMethods<'py> for Bound<'py, Player> {
    fn __contains__(&self, item: &str) -> PyResult<bool> {
        if !self.get().valid.load(Ordering::Acquire) {
            cold_path();
            return Err(NonexistentPlayerError::new_err(
                "The player does not exist anymore. Did the player disconnect?",
            ));
        }

        Ok(python::parse_variables(&self.get().user_info)
            .get(item)
            .is_some())
    }

    fn __getitem__(&self, item: &str) -> PyResult<String> {
        if !self.get().valid.load(Ordering::Acquire) {
            cold_path();
            return Err(NonexistentPlayerError::new_err(
                "The player does not exist anymore. Did the player disconnect?",
            ));
        }

        python::parse_variables(&self.get().user_info)
            .get(item)
            .ok_or_else(|| PyKeyError::new_err(format!("'{item}'")))
    }

    fn update(&self) -> PyResult<()> {
        *self.get().player_info.write() = PlayerInfo::from(self.get().id);

        if self.get().player_info.read().steam_id != self.get().steam_id {
            cold_path();
            self.get().valid.store(false, Ordering::Release);
            return Err(NonexistentPlayerError::new_err(
                "The player does not exist anymore. Did the player disconnect?",
            ));
        }

        let name = if self.get().player_info.read().name.is_empty() {
            python::parse_variables(&self.get().player_info.read().userinfo)
                .get("name")
                .unwrap_or_default()
        } else {
            self.get().player_info.read().name.to_owned()
        };
        *self.get().name.write() = name;

        Ok(())
    }

    fn invalidate(&self, e: &str) -> PyResult<()> {
        self.get().valid.store(false, Ordering::Release);
        Err(NonexistentPlayerError::new_err(e.to_string()))
    }

    fn get_cvars(&self) -> PyResult<Bound<'py, PyDict>> {
        if !self.get().valid.load(Ordering::Acquire) {
            cold_path();
            return Err(NonexistentPlayerError::new_err(
                "The player does not exist anymore. Did the player disconnect?",
            ));
        }

        python::parse_variables(&self.get().user_info).into_py_dict(self.py())
    }

    fn set_cvars(&self, new_cvars: &Bound<'_, PyDict>) -> PyResult<()> {
        let new = new_cvars
            .iter()
            .map(|(key, value)| format!(r"\{key}\{value}"))
            .join("");
        let client_command = format!(r#"userinfo "{new}""#);
        embed::pyshinqlx_client_command(self.py(), self.get().id, &client_command).map(|_| ())
    }

    fn get_steam_id(&self) -> i64 {
        self.get().steam_id
    }

    fn get_id(&self) -> i32 {
        self.get().id
    }

    fn get_ip(&self) -> String {
        python::parse_variables(&self.get().user_info)
            .get("ip")
            .map(|value| value.split(':').next().unwrap_or("").to_string())
            .unwrap_or_default()
    }

    fn get_clan(&self) -> String {
        composition::configstrings()
            .get(CS_PLAYERS as u16 + self.get().id as u16)
            .ok()
            .and_then(|configstring| python::parse_variables(&configstring).get("cn"))
            .unwrap_or_default()
    }

    fn set_clan(&self, tag: &str) {
        let config_index = CS_PLAYERS as u16 + self.get().id as u16;
        let configstrings = composition::configstrings();

        let _ = configstrings.get(config_index).map(|configstring| {
            let mut parsed_variables = python::parse_variables(&configstring);
            parsed_variables.set("xcn", tag);
            parsed_variables.set("cn", tag);

            let new_configstring: String = parsed_variables.into();
            let _ = configstrings.set(config_index, &new_configstring);
        });
    }

    fn get_name(&self) -> String {
        format!("{}^7", self.get().name.read().trim_end_matches("^7"))
    }

    fn set_name(&self, value: &str) -> PyResult<()> {
        let mut new_cvars = python::parse_variables(&self.get().user_info);
        new_cvars.set("name", value);
        let new: String = new_cvars.into();

        let client_command = format!("userinfo \"{new}\"");
        embed::pyshinqlx_client_command(self.py(), self.get().id, &client_command).map(|_| ())
    }

    fn get_clean_name(&self) -> String {
        python::clean_text(&(&*self.get().name.read()))
    }

    fn get_qport(&self) -> i32 {
        python::parse_variables(&self.get().user_info)
            .get("qport")
            .map(|value| value.parse::<i32>().unwrap_or(-1))
            .unwrap_or(-1)
    }

    fn get_team(&self) -> PyResult<String> {
        self.get().get_team(self.py())
    }

    fn set_team(&self, new_team: &str) -> PyResult<()> {
        let new_team_lower = new_team.to_lowercase();
        match Teams::from(new_team_lower.as_str()) {
            Teams::Invalid => {
                cold_path();
                Err(PyValueError::new_err("Invalid team."))
            }
            team => {
                let team_change_cmd = format!("put {} {team}", self.get().id);
                python::console_command(&team_change_cmd)
            }
        }
    }

    fn get_colors(&self) -> (f32, f32) {
        let cvars = python::parse_variables(&self.get().user_info);
        let color1 = cvars
            .get("color1")
            .and_then(|value| value.parse::<f32>().ok())
            .unwrap_or(0.0);
        let color2 = cvars
            .get("color2")
            .and_then(|value| value.parse::<f32>().ok())
            .unwrap_or(0.0);
        (color1, color2)
    }

    fn set_colors(&self, new: (i32, i32)) -> PyResult<()> {
        let mut new_cvars = python::parse_variables(&self.get().player_info.read().userinfo);
        new_cvars.set("color1", &format!("{}", new.0));
        new_cvars.set("color2", &format!("{}", new.1));
        let new_cvars_string: String = new_cvars.into();

        let client_command = format!("userinfo \"{new_cvars_string}\"");
        embed::pyshinqlx_client_command(self.py(), self.get().id, &client_command)?;
        Ok(())
    }

    fn get_model(&self) -> PyResult<String> {
        python::parse_variables(&self.get().user_info)
            .get("model")
            .ok_or_else(|| PyKeyError::new_err("'model'"))
    }

    fn set_model(&self, value: &str) -> PyResult<()> {
        let mut new_cvars = python::parse_variables(&self.get().player_info.read().userinfo);
        new_cvars.set("model", value);
        let new_cvars_string: String = new_cvars.into();

        let client_command = format!("userinfo \"{new_cvars_string}\"");
        embed::pyshinqlx_client_command(self.py(), self.get().id, &client_command)?;
        Ok(())
    }

    fn get_headmodel(&self) -> PyResult<String> {
        python::parse_variables(&self.get().user_info)
            .get("headmodel")
            .ok_or_else(|| PyKeyError::new_err("'headmodel'"))
    }

    fn set_headmodel(&self, value: &str) -> PyResult<()> {
        let mut new_cvars = python::parse_variables(&self.get().player_info.read().userinfo);
        new_cvars.set("headmodel", value);
        let new_cvars_string: String = new_cvars.into();

        let client_command = format!("userinfo \"{new_cvars_string}\"");
        embed::pyshinqlx_client_command(self.py(), self.get().id, &client_command).map(|_| ())
    }

    fn get_handicap(&self) -> PyResult<String> {
        python::parse_variables(&self.get().user_info)
            .get("handicap")
            .ok_or_else(|| PyKeyError::new_err("'handicap'"))
    }

    fn set_handicap(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        set_userinfo_int(self, "handicap", value)
    }

    fn get_autohop(&self) -> PyResult<i32> {
        python::parse_variables(&self.get().user_info)
            .get("autohop")
            .map_or_else(
                || {
                    cold_path();
                    Err(PyKeyError::new_err("'autohop'"))
                },
                |value| {
                    value.parse::<i32>().map_err(|_| {
                        let error_msg =
                            format!("invalid literal for int() with base 10: '{value}'");
                        PyValueError::new_err(error_msg)
                    })
                },
            )
    }

    fn set_autohop(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        set_userinfo_int(self, "autohop", value)
    }

    fn get_autoaction(&self) -> PyResult<i32> {
        python::parse_variables(&self.get().user_info)
            .get("autoaction")
            .map_or_else(
                || {
                    cold_path();
                    Err(PyKeyError::new_err("'autoaction'"))
                },
                |value| {
                    value.parse::<i32>().map_err(|_| {
                        let error_msg =
                            format!("invalid literal for int() with base 10: '{value}'");
                        PyValueError::new_err(error_msg)
                    })
                },
            )
    }

    fn set_autoaction(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        set_userinfo_int(self, "autoaction", value)
    }

    fn get_predictitems(&self) -> PyResult<i32> {
        python::parse_variables(&self.get().user_info)
            .get("cg_predictitems")
            .map_or_else(
                || {
                    cold_path();
                    Err(PyKeyError::new_err("'cg_predictitems'"))
                },
                |value| {
                    value.parse::<i32>().map_err(|_| {
                        let error_msg =
                            format!("invalid literal for int() with base 10: '{value}'");
                        PyValueError::new_err(error_msg)
                    })
                },
            )
    }

    fn set_predictitems(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        set_userinfo_int(self, "cg_predictitems", value)
    }

    fn get_connection_state(&self) -> PyResult<String> {
        match clientState_t::try_from(self.get().player_info.read().connection_state)
            .and_then(ConnectionStates::try_from)
        {
            Err(_) => {
                cold_path();
                Err(PyValueError::new_err("invalid clientState"))
            }
            Ok(state) => Ok(state.to_string()),
        }
    }

    fn get_state(&self) -> PyResult<Option<PlayerState>> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
    }

    fn get_privileges(&self) -> Option<String> {
        match privileges_t::from(self.get().player_info.read().privileges) {
            privileges_t::PRIV_MOD => Some("mod".to_string()),
            privileges_t::PRIV_ADMIN => Some("admin".to_string()),
            privileges_t::PRIV_ROOT => Some("root".to_string()),
            privileges_t::PRIV_BANNED => Some("banned".to_string()),
            _ => None,
        }
    }

    fn set_privileges(&self, value: Option<&str>) -> PyResult<()> {
        let new_privileges = self
            .py()
            .detach(|| value.unwrap_or("none").parse::<privileges_t>());

        new_privileges.map_or_else(
            |_| {
                cold_path();
                Err(PyValueError::new_err("Invalid privilege level."))
            },
            |new_privilege| {
                embed::pyshinqlx_set_privileges(self.py(), self.get().id, new_privilege.0)
                    .map(|_| ())
            },
        )
    }

    fn get_country(&self) -> PyResult<String> {
        python::parse_variables(&self.get().user_info)
            .get("country")
            .ok_or_else(|| PyKeyError::new_err("'country'"))
    }

    fn set_country(&self, value: &str) -> PyResult<()> {
        let mut new_cvars =
            python::parse_variables(&self.get().player_info.read().userinfo.to_owned());
        new_cvars.set("country", value);
        let new_cvars_string: String = new_cvars.into();

        let client_command = format!("userinfo \"{new_cvars_string}\"");
        embed::pyshinqlx_client_command(self.py(), self.get().id, &client_command).map(|_| ())
    }

    fn get_valid(&self) -> bool {
        self.get().valid.load(Ordering::Acquire)
    }

    fn get_stats(&self) -> PyResult<Option<PlayerStats>> {
        embed::pyshinqlx_player_stats(self.py(), self.get().id)
    }

    fn get_ping(&self) -> PyResult<i32> {
        embed::pyshinqlx_player_stats(self.py(), self.get().id)
            .map(|opt_stats| opt_stats.map(|stats| stats.ping).unwrap_or(999))
    }

    fn position(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Vector3>> {
        let pos = if reset {
            Vector3(0, 0, 0)
        } else {
            self.get_location()?
        };

        let Some(py_kwargs) = kwargs else {
            return Ok(StateReading::Current(pos));
        };
        let vector = Vector3(
            kwarg_or(py_kwargs, "x", pos.0)?,
            kwarg_or(py_kwargs, "y", pos.1)?,
            kwarg_or(py_kwargs, "z", pos.2)?,
        );

        self.set_location(&vector).map(StateReading::Written)
    }

    fn velocity(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Vector3>> {
        let vel = if reset {
            Vector3(0, 0, 0)
        } else {
            self.get_speed()?
        };

        let Some(py_kwargs) = kwargs else {
            return Ok(StateReading::Current(vel));
        };
        let vector = Vector3(
            kwarg_or(py_kwargs, "x", vel.0)?,
            kwarg_or(py_kwargs, "y", vel.1)?,
            kwarg_or(py_kwargs, "z", vel.2)?,
        );

        self.set_speed(&vector).map(StateReading::Written)
    }

    fn weapons(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Weapons>> {
        let weaps = if reset {
            Weapons(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
        } else {
            self.get_weapon_loadout()?
        };

        let Some(py_kwargs) = kwargs else {
            return Ok(StateReading::Current(weaps));
        };
        let weapons = weapons_from_kwargs(py_kwargs, &weaps)?;

        self.set_weapon_loadout(&weapons).map(StateReading::Written)
    }

    fn weapon(&self, new_weapon: Option<Bound<'py, PyAny>>) -> PyResult<StateReading<i32>> {
        new_weapon
            .map(|weapon| {
                weapon
                    .extract::<i32>()
                    .map_or(
                        weapon.extract::<String>().map_or_else(
                            |_| {
                                cold_path();
                                Err("invalid weapon".to_string())
                            },
                            |py_string| py_string.parse::<weapon_t>(),
                        ),
                        weapon_t::try_from,
                    )
                    .map_or_else(
                        |_| {
                            cold_path();
                            Err(PyValueError::new_err("invalid new_weapon"))
                        },
                        |converted_weapon| {
                            embed::pyshinqlx_set_weapon(
                                self.py(),
                                self.get().id,
                                converted_weapon as i32,
                            )
                            .map(StateReading::Written)
                        },
                    )
            })
            .unwrap_or_else(|| {
                let weapon = embed::pyshinqlx_player_state(self.py(), self.get().id)?
                    .map_or(weapon_t::WP_HANDS as i32, |state| state.weapon);

                Ok(StateReading::Current(weapon))
            })
    }

    fn ammo(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Weapons>> {
        let ammos = if reset {
            Weapons(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)
        } else {
            self.get_ammo_counts()?
        };

        let Some(py_kwargs) = kwargs else {
            return Ok(StateReading::Current(ammos));
        };
        let weapons = weapons_from_kwargs(py_kwargs, &ammos)?;

        self.set_ammo_counts(&weapons).map(StateReading::Written)
    }

    fn powerups(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Powerups>> {
        let powerups = if reset {
            Powerups(0, 0, 0, 0, 0, 0)
        } else {
            self.get_powerup_times()?
        };

        let Some(py_kwargs) = kwargs else {
            return Ok(StateReading::Current(powerups));
        };
        let new_powerups = powerups_from_kwargs(py_kwargs, &powerups)?;

        self.set_powerup_times(&new_powerups)
            .map(StateReading::Written)
    }

    fn get_holdable(&self) -> PyResult<Option<String>> {
        embed::pyshinqlx_player_state(self.py(), self.get().id).map(|opt_state| {
            opt_state
                .filter(|state| state.holdable != Holdable::None)
                .map(|state| state.holdable.to_string())
        })
    }

    fn set_holdable(&self, holdable: Option<&str>) -> PyResult<()> {
        match Holdable::from(holdable) {
            Holdable::Unknown => {
                cold_path();
                Err(PyValueError::new_err("Invalid holdable item."))
            }
            Holdable::Flight => {
                embed::pyshinqlx_set_holdable(self.py(), self.get().id, Holdable::Flight.into())?;
                let flight = Flight(16000, 16000, 1200, 0);
                embed::pyshinqlx_set_flight(self.py(), self.get().id, &flight).map(|_| ())
            }
            value => {
                embed::pyshinqlx_set_holdable(self.py(), self.get().id, value.into()).map(|_| ())
            }
        }
    }

    fn drop_holdable(&self) -> PyResult<()> {
        embed::pyshinqlx_drop_holdable(self.py(), self.get().id).map(|_| ())
    }

    fn flight(
        &self,
        reset: bool,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<StateReading<Flight>> {
        let opt_state = embed::pyshinqlx_player_state(self.py(), self.get().id)?;
        let init_flight = if !opt_state
            .as_ref()
            .is_some_and(|state| state.holdable == Holdable::Flight)
        {
            self.set_holdable(Some("flight"))?;
            true
        } else {
            reset
        };

        let flight = if init_flight {
            Flight(16_000, 16_000, 1_200, 0)
        } else {
            opt_state.map_or(Flight(16_000, 16_000, 1_200, 0), |state| state.flight)
        };

        let Some(py_kwargs) = kwargs else {
            return Ok(StateReading::Current(flight));
        };
        let new_flight = Flight(
            kwarg_or(py_kwargs, "fuel", flight.0)?,
            kwarg_or(py_kwargs, "max_fuel", flight.1)?,
            kwarg_or(py_kwargs, "thrust", flight.2)?,
            kwarg_or(py_kwargs, "refuel", flight.3)?,
        );

        embed::pyshinqlx_set_flight(self.py(), self.get().id, &new_flight)
            .map(StateReading::Written)
    }

    fn get_location(&self) -> PyResult<Vector3> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map_or(Vector3(0, 0, 0), |state| state.position))
    }

    fn set_location(&self, value: &Vector3) -> PyResult<bool> {
        embed::pyshinqlx_set_position(self.py(), self.get().id, value)
    }

    fn get_speed(&self) -> PyResult<Vector3> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map_or(Vector3(0, 0, 0), |state| state.velocity))
    }

    fn set_speed(&self, value: &Vector3) -> PyResult<bool> {
        embed::pyshinqlx_set_velocity(self.py(), self.get().id, value)
    }

    fn get_weapon_loadout(&self) -> PyResult<Weapons> {
        embed::pyshinqlx_player_state(self.py(), self.get().id).map(|opt_state| {
            opt_state.map_or(
                Weapons(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
                |state| state.weapons,
            )
        })
    }

    fn set_weapon_loadout(&self, value: &Weapons) -> PyResult<bool> {
        embed::pyshinqlx_set_weapons(self.py(), self.get().id, value)
    }

    fn get_ammo_counts(&self) -> PyResult<Weapons> {
        embed::pyshinqlx_player_state(self.py(), self.get().id).map(|opt_state| {
            opt_state.map_or(
                Weapons(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
                |state| state.ammo,
            )
        })
    }

    fn set_ammo_counts(&self, value: &Weapons) -> PyResult<bool> {
        embed::pyshinqlx_set_ammo(self.py(), self.get().id, value)
    }

    fn get_powerup_times(&self) -> PyResult<Powerups> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map_or(Powerups(0, 0, 0, 0, 0, 0), |state| state.powerups))
    }

    fn set_powerup_times(&self, value: &Powerups) -> PyResult<bool> {
        embed::pyshinqlx_set_powerups(self.py(), self.get().id, value)
    }

    fn get_flight_state(&self) -> PyResult<Flight> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map_or(Flight(0, 0, 0, 0), |state| state.flight))
    }

    fn set_flight_state(&self, value: &Flight) -> PyResult<bool> {
        let has_flight_holdable = embed::pyshinqlx_player_state(self.py(), self.get().id)?
            .is_some_and(|state| state.holdable == Holdable::Flight);
        if !has_flight_holdable {
            self.set_holdable(Some("flight"))?;
        }
        embed::pyshinqlx_set_flight(self.py(), self.get().id, value)
    }

    fn get_noclip(&self) -> PyResult<bool> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map(|state| state.noclip).unwrap_or(false))
    }

    fn set_noclip(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let noclip_value = value.extract::<bool>().unwrap_or_else(|_| {
            value
                .extract::<i64>()
                .map(|value| value != 0)
                .unwrap_or_else(|_| {
                    value
                        .extract::<String>()
                        .map(|value| !value.is_empty())
                        .unwrap_or(!value.is_none())
                })
        });
        embed::pyshinqlx_noclip(self.py(), self.get().id, noclip_value).map(|_| ())
    }

    fn get_health(&self) -> PyResult<i32> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map(|state| state.health).unwrap_or(0))
    }

    fn set_health(&self, value: i32) -> PyResult<()> {
        embed::pyshinqlx_set_health(self.py(), self.get().id, value).map(|_| ())
    }

    fn get_armor(&self) -> PyResult<i32> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map(|state| state.armor).unwrap_or(0))
    }

    fn set_armor(&self, value: i32) -> PyResult<()> {
        embed::pyshinqlx_set_armor(self.py(), self.get().id, value).map(|_| ())
    }

    fn get_is_alive(&self) -> PyResult<bool> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map(|state| state.is_alive).unwrap_or(false))
    }

    fn set_is_alive(&self, value: bool) -> PyResult<()> {
        let current = self.get_is_alive()?;

        match (current, value) {
            (false, true) => embed::pyshinqlx_player_spawn(self.py(), self.get().id).map(|_| ()),
            (true, false) => {
                self.set_health(0)?;
                let _ = composition::player_control()
                    .apply(self.get().id, PlayerChange::Event(PlayerEvent::Death));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn get_is_frozen(&self) -> PyResult<bool> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map(|state| state.is_frozen).unwrap_or(false))
    }

    fn get_is_chatting(&self) -> PyResult<bool> {
        embed::pyshinqlx_player_state(self.py(), self.get().id)
            .map(|opt_state| opt_state.map(|state| state.is_chatting).unwrap_or(false))
    }

    fn get_score(&self) -> PyResult<i32> {
        embed::pyshinqlx_player_stats(self.py(), self.get().id)
            .map(|opt_stats| opt_stats.map(|stats| stats.score).unwrap_or(0))
    }

    fn set_score(&self, value: i32) -> PyResult<()> {
        embed::pyshinqlx_set_score(self.py(), self.get().id, value).map(|_| ())
    }

    fn get_channel(&self) -> Option<Bound<'py, TellChannel>> {
        Bound::new(
            self.py(),
            TellChannel::py_new(
                self.py(),
                self.get(),
                self.py().None().bind(self.py()),
                None,
            ),
        )
        .ok()
    }

    fn center_print(&self, msg: &str) -> PyResult<()> {
        let cmd = messages::center_print_command(msg);
        embed::pyshinqlx_send_server_command(self.py(), Some(self.get().id), &cmd).map(|_| ())
    }

    fn tell(&self, msg: &str, kwargs: Option<&Bound<'py, PyDict>>) -> PyResult<()> {
        // Dummy players such as the console bring their own `tell`, which calls from Rust must reach.
        if self.cast::<AbstractDummyPlayer>().is_ok() {
            return self
                .call_method(intern!(self.py(), "tell"), (msg,), kwargs)
                .map(|_| ());
        }
        self.get_channel().map_or_else(
            || {
                cold_path();
                Err(PyNotImplementedError::new_err("Player TellChannel"))
            },
            |tell_channel| {
                let limit = kwargs
                    .and_then(|pydict| {
                        pydict
                            .get_item(intern!(self.py(), "limit"))
                            .ok()
                            .flatten()
                            .and_then(|value| value.extract::<i32>().ok())
                    })
                    .unwrap_or(100i32);

                let delimiter = kwargs
                    .and_then(|pydict| {
                        pydict
                            .get_item(intern!(self.py(), "delimiter"))
                            .ok()
                            .flatten()
                            .and_then(|value| value.extract::<String>().ok())
                    })
                    .unwrap_or_else(|| " ".to_owned());

                tell_channel.as_super().reply(msg, limit, &delimiter)
            },
        )
    }

    fn kick(&self, reason: &str) -> PyResult<()> {
        embed::pyshinqlx_kick(self.py(), self.get().id, Some(reason))
    }

    fn ban(&self) -> PyResult<()> {
        ban(self.py(), &PlayerRef::Player(self.clone()))
    }

    fn tempban(&self) -> PyResult<()> {
        tempban(self.py(), &PlayerRef::Player(self.clone()))
    }

    fn addadmin(&self) -> PyResult<()> {
        addadmin(self.py(), &PlayerRef::Player(self.clone()))
    }

    fn addmod(&self) -> PyResult<()> {
        addmod(self.py(), &PlayerRef::Player(self.clone()))
    }

    fn demote(&self) -> PyResult<()> {
        demote(self.py(), &PlayerRef::Player(self.clone()))
    }

    fn mute(&self) -> PyResult<()> {
        mute(self.py(), &PlayerRef::Player(self.clone()))
    }

    fn unmute(&self) -> PyResult<()> {
        unmute(self.py(), &PlayerRef::Player(self.clone()))
    }

    fn put(&self, team: &str) -> PyResult<()> {
        put(self.py(), &PlayerRef::Player(self.clone()), team)
    }

    fn addscore(&self, score: i32) -> PyResult<()> {
        addscore(self.py(), &PlayerRef::Player(self.clone()), score)
    }

    fn switch(&self, other_player: &Bound<'_, Player>) -> PyResult<()> {
        let own_team = self.get_team()?;
        let other_team = other_player.get_team()?;

        if own_team == other_team {
            cold_path();
            return Err(PyValueError::new_err("Both players are on the same team."));
        }

        self.put(&other_team)?;
        other_player.put(&own_team)
    }

    fn slap(&self, damage: i32) -> PyResult<()> {
        let slap_cmd = format!("slap {} {}", self.get().id, damage);
        python::console_command(&slap_cmd)
    }

    fn slay(&self) -> PyResult<()> {
        let slay_cmd = format!("slay {}", self.get().id);
        python::console_command(&slay_cmd)
    }

    fn slay_with_mod(&self, means_of_death: i32) -> PyResult<()> {
        embed::pyshinqlx_slay_with_mod(self.py(), self.get().id, means_of_death).map(|_| ())
    }
}

#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod tests;

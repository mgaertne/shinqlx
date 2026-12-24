use core::hint::cold_path;
use core::sync::atomic::Ordering;

use log::warn;
use pyo3::exceptions::PyValueError;

use crate::composition;
use crate::engine::types::MAX_CLIENTS;
use crate::python::prelude::*;
use crate::python::{ALLOW_FREE_CLIENT, PlayerInfo};

/// Returns a `PlayerInfo` with information about a player by ID.
#[pyfunction(name = "player_info")]
pub(crate) fn pyshinqlx_player_info(
    _py: Python<'_>,
    client_id: i32,
) -> PyResult<Option<PlayerInfo>> {
    {
        if !(0..MAX_CLIENTS as i32).contains(&client_id) {
            cold_path();
            return Err(PyValueError::new_err(format!(
                "client_id needs to be a number from 0 to {}, or None.",
                MAX_CLIENTS - 1
            )));
        }

        let allowed_free_clients = ALLOW_FREE_CLIENT.load(Ordering::Acquire);

        if composition::players()
            .client(client_id)
            .filter(|client| {
                client.is_free() && allowed_free_clients & (1 << client_id as u64) == 0
            })
            .is_some()
        {
            warn!(
                target: "shinqlx",
                func = "player_info"; "WARNING: get_player_info called for CS_FREE client {client_id}."
            );
            return Ok(None);
        };

        Ok(Some(PlayerInfo::from(client_id)))
    }
}

#[cfg(test)]
mod get_player_info_tests {
    use core::sync::atomic::Ordering;

    use pyo3::exceptions::PyValueError;
    use rstest::rstest;

    use crate::domain::players::{CLIENT_ACTIVE, CLIENT_FREE};
    use crate::engine::types::{privileges_t, team_t};
    use crate::python::embed::pyshinqlx_player_info;
    use crate::python::prelude::*;
    use crate::python::{ALLOW_FREE_CLIENT, PlayerInfo};
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_player_info_for_client_id_below_zero(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_player_info(py, -1);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_player_info_for_client_id_above_max_clients(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_player_info(py, 65);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_player_info_for_existing_client(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(16)
                .with_client(2, CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(2, "Mocked Player", team_t::TEAM_RED.0, 0),
        );

        let player_info = Python::attach(|py| pyshinqlx_player_info(py, 2));

        assert_eq!(
            player_info.expect("result was not OK"),
            Some(PlayerInfo {
                client_id: 2,
                name: "Mocked Player".to_string(),
                connection_state: CLIENT_ACTIVE,
                userinfo: "asdf".to_string(),
                steam_id: 1234,
                team: team_t::TEAM_RED.0,
                privileges: privileges_t::PRIV_NONE.0
            })
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_player_info_for_non_allowed_free_client(_pyshinqlx_setup: ()) {
        ALLOW_FREE_CLIENT.store(0, Ordering::Release);
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
            2,
            CLIENT_FREE,
            "asdf",
            1234,
        ));

        let player_info = Python::attach(|py| pyshinqlx_player_info(py, 2));

        assert_eq!(player_info.expect("result was not OK"), None);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_player_info_for_allowed_free_client(_pyshinqlx_setup: ()) {
        ALLOW_FREE_CLIENT.store(1 << 2, Ordering::Release);
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(16)
                .with_client(2, CLIENT_FREE, "asdf", 1234)
                .with_entity(2, "Mocked Player", team_t::TEAM_RED.0, 0),
        );

        let player_info = Python::attach(|py| pyshinqlx_player_info(py, 2));

        assert_eq!(
            player_info.expect("result was not OK"),
            Some(PlayerInfo {
                client_id: 2,
                name: "Mocked Player".to_string(),
                connection_state: CLIENT_FREE,
                userinfo: "asdf".to_string(),
                steam_id: 1234,
                team: team_t::TEAM_RED.0,
                privileges: privileges_t::PRIV_NONE.0
            })
        );
    }
}

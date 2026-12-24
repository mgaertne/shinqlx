use crate::composition;
use crate::python::PlayerInfo;
use crate::python::prelude::*;

/// Returns a list with the `PlayerInfo` of all the players on the server.
#[pyfunction(name = "players_info")]
pub(crate) fn pyshinqlx_players_info(_py: Python<'_>) -> PyResult<Vec<Option<PlayerInfo>>> {
    {
        let players = composition::players();
        let maxclients = players.max_clients()?;

        Ok((0..maxclients)
            .filter_map(|client_id| {
                players
                    .client(client_id)
                    .filter(|client| !client.is_free())
                    .map(|_| Some(PlayerInfo::from(client_id)))
            })
            .collect())
    }
}

#[cfg(test)]
mod get_players_info_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::domain::players::{CLIENT_ACTIVE, CLIENT_FREE};
    use crate::engine::types::{clientState_t, team_t};
    use crate::python::PlayerInfo;
    use crate::python::embed::pyshinqlx_players_info;
    use crate::python::prelude::*;
    use crate::python::pyshinqlx_test_support::default_test_player_info;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_players_info_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_players_info(py);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_players_info_for_existing_clients(_pyshinqlx_setup: ()) {
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(3)
                .with_client(0, CLIENT_ACTIVE, "asdf", 1234)
                .with_client(1, CLIENT_FREE, "asdf", 1234)
                .with_client(2, CLIENT_ACTIVE, "asdf", 1234)
                .with_entity(0, "Mocked Player", team_t::TEAM_RED.0, 0)
                .with_entity(1, "Mocked Player", team_t::TEAM_RED.0, 0)
                .with_entity(2, "Mocked Player", team_t::TEAM_RED.0, 0),
        );
        let players_info = Python::attach(pyshinqlx_players_info);
        assert_eq!(
            players_info.expect("result was not OK"),
            vec![
                Some(PlayerInfo {
                    client_id: 0,
                    name: "Mocked Player".to_string(),
                    connection_state: clientState_t::CS_ACTIVE.0,
                    userinfo: "asdf".to_string(),
                    steam_id: 1234,
                    team: team_t::TEAM_RED.0,
                    ..default_test_player_info()
                }),
                Some(PlayerInfo {
                    client_id: 2,
                    name: "Mocked Player".to_string(),
                    connection_state: clientState_t::CS_ACTIVE.0,
                    userinfo: "asdf".to_string(),
                    steam_id: 1234,
                    team: team_t::TEAM_RED.0,
                    ..default_test_player_info()
                })
            ]
        );
    }
}

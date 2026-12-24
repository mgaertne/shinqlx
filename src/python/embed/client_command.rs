use super::validate_client_id;
use crate::composition;
use crate::python::prelude::*;

/// Tells the server to process a command from a specific client.
#[pyfunction]
#[pyo3(name = "client_command")]
pub(crate) fn pyshinqlx_client_command(
    py: Python<'_>,
    client_id: i32,
    cmd: &str,
) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        let is_connected = composition::players()
            .client(client_id)
            .is_some_and(|client| client.is_connected());
        Ok(is_connected && composition::client_commands().execute(client_id, cmd))
    })
}

#[cfg(test)]
mod client_command_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::domain::client_commands::ClientCall;
    use crate::domain::players::{CLIENT_ACTIVE, CLIENT_FREE, CLIENT_ZOMBIE};
    use crate::python::embed::pyshinqlx_client_command;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_command_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_client_command(py, 0, "asdf");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[case(-1)]
    #[case(42)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_command_for_unusable_client_id(#[case] client_id: i32, _pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let clients = MemoryClientCommands::default().with_client(2);
        let _clients = replace_client_commands(clients.clone());

        Python::attach(|py| {
            let result = pyshinqlx_client_command(py, client_id, "asdf");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });

        assert_eq!(clients.calls(), []);
    }

    #[rstest]
    #[case(CLIENT_ACTIVE)]
    #[case(2)]
    #[case(3)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_command_for_connected_client(#[case] connection_state: i32, _pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
            2,
            connection_state,
            "",
            1234,
        ));
        let clients = MemoryClientCommands::default().with_client(2);
        let _clients = replace_client_commands(clients.clone());

        let result = Python::attach(|py| pyshinqlx_client_command(py, 2, "asdf"));

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            clients.calls(),
            [ClientCall::Execute {
                client_id: 2,
                command: "asdf".to_owned()
            }]
        );
    }

    #[rstest]
    #[case(CLIENT_FREE)]
    #[case(CLIENT_ZOMBIE)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_command_for_free_or_zombie_client(
        #[case] connection_state: i32,
        _pyshinqlx_setup: (),
    ) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
            2,
            connection_state,
            "",
            1234,
        ));
        let clients = MemoryClientCommands::default().with_client(2);
        let _clients = replace_client_commands(clients.clone());

        let result = Python::attach(|py| pyshinqlx_client_command(py, 2, "asdf"));

        assert_eq!(result.expect("result was not OK"), false);
        assert_eq!(clients.calls(), []);
    }
}

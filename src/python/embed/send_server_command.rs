use super::validate_client_id;
use crate::composition;
use crate::domain::messages::{self, without_percent_signs};
use crate::python::prelude::*;

/// Sends a server command to either one specific client or all the clients.
#[pyfunction]
#[pyo3(name = "send_server_command")]
#[pyo3(signature = (client_id, cmd))]
pub(crate) fn pyshinqlx_send_server_command(
    py: Python<'_>,
    client_id: Option<i32>,
    cmd: &str,
) -> PyResult<bool> {
    py.detach(|| match client_id {
        None => {
            composition::client_commands()
                .send_server_command(None, without_percent_signs(cmd).as_ref());
            Ok(true)
        }
        Some(actual_client_id) => {
            validate_client_id(actual_client_id)?;

            Ok(messages::send_to_active_client(
                composition::players().as_ref(),
                composition::client_commands().as_ref(),
                actual_client_id,
                cmd,
            ))
        }
    })
}

#[cfg(test)]
mod send_server_command_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::domain::client_commands::ClientCall;
    use crate::domain::players::{CLIENT_ACTIVE, CLIENT_FREE, CLIENT_ZOMBIE};
    use crate::python::embed::pyshinqlx_send_server_command;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn send_server_command_replaces_percent_signs_in_displayed_text(_pyshinqlx_setup: ()) {
        let clients = MemoryClientCommands::default();
        let _clients = replace_client_commands(clients.clone());

        let result =
            Python::attach(|py| pyshinqlx_send_server_command(py, None, "print \"100% sure\n\""));

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            clients.calls(),
            [ClientCall::ServerCommand {
                client_id: None,
                command: "print \"100\u{ff05} sure\n\"".to_owned()
            }]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn send_server_command_with_no_client_id(_pyshinqlx_setup: ()) {
        let clients = MemoryClientCommands::default();
        let _clients = replace_client_commands(clients.clone());

        let result = Python::attach(|py| pyshinqlx_send_server_command(py, None, "asdf"));

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            clients.calls(),
            [ClientCall::ServerCommand {
                client_id: None,
                command: "asdf".to_owned()
            }]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn send_server_command_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        let clients = MemoryClientCommands::default().with_client(0);
        let _clients = replace_client_commands(clients.clone());

        Python::attach(|py| {
            let result = pyshinqlx_send_server_command(py, Some(0), "asdf");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });

        assert_eq!(clients.calls(), []);
    }

    #[rstest]
    #[case(-1)]
    #[case(42)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn send_server_command_for_unusable_client_id(#[case] client_id: i32, _pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let clients = MemoryClientCommands::default().with_client(2);
        let _clients = replace_client_commands(clients.clone());

        Python::attach(|py| {
            let result = pyshinqlx_send_server_command(py, Some(client_id), "asdf");
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });

        assert_eq!(clients.calls(), []);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn send_server_command_for_active_client(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
            2,
            CLIENT_ACTIVE,
            "",
            1234,
        ));
        let clients = MemoryClientCommands::default().with_client(2);
        let _clients = replace_client_commands(clients.clone());

        let result = Python::attach(|py| pyshinqlx_send_server_command(py, Some(2), "asdf"));

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            clients.calls(),
            [ClientCall::ServerCommand {
                client_id: Some(2),
                command: "asdf".to_owned()
            }]
        );
    }

    #[rstest]
    #[case(CLIENT_FREE)]
    #[case(2)]
    #[case(3)]
    #[case(CLIENT_ZOMBIE)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn send_server_command_for_non_active_client(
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

        let result = Python::attach(|py| pyshinqlx_send_server_command(py, Some(2), "asdf"));

        assert_eq!(result.expect("result was not OK"), false);
        assert_eq!(clients.calls(), []);
    }
}

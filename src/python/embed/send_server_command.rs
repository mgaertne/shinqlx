use alloc::borrow::Cow;

use super::validate_client_id;
use crate::composition;
use crate::python::prelude::*;

const FULL_WIDTH_PERCENT: char = '\u{ff05}';
const DISPLAYED_COMMANDS: [&str; 4] = ["print", "chat", "tchat", "cp"];

/// The server treats a `%` in the text of a command as the start of a printf placeholder and does not
/// display the text. Commands that show text therefore get the full width percent sign instead.
fn without_percent_signs(cmd: &str) -> Cow<'_, str> {
    let shows_text = cmd
        .split_whitespace()
        .next()
        .is_some_and(|command| DISPLAYED_COMMANDS.contains(&command));
    if shows_text && cmd.contains('%') {
        Cow::Owned(cmd.replace('%', &FULL_WIDTH_PERCENT.to_string()))
    } else {
        Cow::Borrowed(cmd)
    }
}

/// Sends a server command to either one specific client or all the clients.
#[pyfunction]
#[pyo3(name = "send_server_command")]
#[pyo3(signature = (client_id, cmd))]
pub(crate) fn pyshinqlx_send_server_command(
    py: Python<'_>,
    client_id: Option<i32>,
    cmd: &str,
) -> PyResult<bool> {
    let cmd = without_percent_signs(cmd);
    py.detach(|| match client_id {
        None => {
            composition::client_commands().send_server_command(None, cmd.as_ref());
            Ok(true)
        }
        Some(actual_client_id) => {
            validate_client_id(actual_client_id)?;

            let is_active = composition::players()
                .client(actual_client_id)
                .is_some_and(|client| client.is_active());
            Ok(is_active
                && composition::client_commands()
                    .send_server_command(Some(actual_client_id), cmd.as_ref()))
        }
    })
}

#[cfg(test)]
mod percent_sign_tests {
    use rstest::rstest;

    use super::without_percent_signs;

    #[rstest]
    #[case("print \"100% sure\n\"", "print \"100％ sure\n\"")]
    #[case("chat \"%s %d\"", "chat \"％s ％d\"")]
    #[case("tchat \"50%\"", "tchat \"50％\"")]
    #[case("cp \"%n\"", "cp \"％n\"")]
    #[case("print \"no placeholder\n\"", "print \"no placeholder\n\"")]
    #[case("cs 0 \"a%b\"", "cs 0 \"a%b\"")]
    #[case("clearSounds", "clearSounds")]
    #[case("", "")]
    fn percent_signs_are_replaced_in_commands_that_show_text(
        #[case] cmd: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(without_percent_signs(cmd), expected);
    }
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

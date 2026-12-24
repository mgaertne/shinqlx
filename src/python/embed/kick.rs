use core::hint::cold_path;

use pyo3::exceptions::PyValueError;

use super::validate_client_id;
use crate::composition;
use crate::python::prelude::*;

/// Kicks a player, optionally with a reason.
#[pyfunction]
#[pyo3(name = "kick")]
#[pyo3(signature = (client_id, reason=None), text_signature = "(client_id, reason=None)")]
pub(crate) fn pyshinqlx_kick(py: Python<'_>, client_id: i32, reason: Option<&str>) -> PyResult<()> {
    py.detach(|| {
        validate_client_id(client_id)?;

        let is_active = composition::players()
            .client(client_id)
            .is_some_and(|client| client.is_active());
        let reason = reason
            .filter(|rsn| !rsn.is_empty())
            .unwrap_or("was kicked.");
        if is_active && composition::client_commands().drop_client(client_id, reason) {
            Ok(())
        } else {
            cold_path();
            Err(PyValueError::new_err(
                "client_id must be the ID of an active player.",
            ))
        }
    })
}

#[cfg(test)]
mod kick_tests {
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::domain::client_commands::ClientCall;
    use crate::domain::players::{CLIENT_ACTIVE, CLIENT_FREE, CLIENT_ZOMBIE};
    use crate::python::embed::pyshinqlx_kick;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn kick_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_kick(py, 0, None);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn kick_with_client_id_below_zero(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_kick(py, -1, None);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn kick_with_client_id_too_large(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_kick(py, 42, None);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[case(CLIENT_FREE)]
    #[case(CLIENT_ZOMBIE)]
    #[case(2)]
    #[case(3)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn kick_with_client_id_for_non_active_client(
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

        Python::attach(|py| {
            let result = pyshinqlx_kick(py, 2, None);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });

        assert_eq!(clients.calls(), []);
    }

    #[rstest]
    #[case(None, "was kicked.")]
    #[case(Some("please go away!"), "please go away!")]
    #[case(Some(""), "was kicked.")]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn kick_with_client_id_for_active_client(
        #[case] reason: Option<&str>,
        #[case] expected_reason: &str,
        _pyshinqlx_setup: (),
    ) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
            2,
            CLIENT_ACTIVE,
            "",
            1234,
        ));
        let clients = MemoryClientCommands::default().with_client(2);
        let _clients = replace_client_commands(clients.clone());

        let result = Python::attach(|py| pyshinqlx_kick(py, 2, reason));

        assert!(result.is_ok());
        assert_eq!(
            clients.calls(),
            [ClientCall::Drop {
                client_id: 2,
                reason: expected_reason.to_owned()
            }]
        );
    }
}

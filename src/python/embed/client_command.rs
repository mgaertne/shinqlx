use tap::TryConv;

use super::validate_client_id;
#[cfg(test)]
use crate::hooks::mock_hooks::shinqlx_execute_client_command;
#[cfg(not(test))]
use crate::hooks::shinqlx_execute_client_command;
use crate::{engine::types::clientState_t, prelude::*, python::prelude::*};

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

        let opt_client = client_id.try_conv::<Client>().ok().filter(|client| {
            ![clientState_t::CS_FREE, clientState_t::CS_ZOMBIE].contains(&client.get_state())
        });
        let returned = opt_client.is_some();
        if returned {
            shinqlx_execute_client_command(opt_client, cmd, true);
        }
        Ok(returned)
    })
}

#[cfg(test)]
mod client_command_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::{
        engine::types::clientState_t,
        hooks::mock_hooks,
        python::{embed::pyshinqlx_client_command, prelude::*},
        test_prelude::*,
    };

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
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_command_for_client_id_below_zero(_pyshinqlx_setup: ()) {
        let hook_ctx = mock_hooks::shinqlx_execute_client_command_context();
        hook_ctx.expect().times(0);

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_client_command(py, -1, "asdf");
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn client_command_for_client_id_above_max_clients(_pyshinqlx_setup: ()) {
        let hook_ctx = mock_hooks::shinqlx_execute_client_command_context();
        hook_ctx.expect().times(0);

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_client_command(py, 42, "asdf");
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[case(clientState_t::CS_ACTIVE)]
    #[case(clientState_t::CS_CONNECTED)]
    #[case(clientState_t::CS_PRIMED)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn send_server_command_for_active_client(
        #[case] clientstate: clientState_t,
        _pyshinqlx_setup: (),
    ) {
        let client_from_ctx = MockClient::from_context();
        client_from_ctx.expect().returning(move |_client_id| {
            let mut mock_client = MockClient::new();
            mock_client.expect_get_state().return_const(clientstate);
            mock_client
        });

        let hook_ctx = mock_hooks::shinqlx_execute_client_command_context();
        hook_ctx
            .expect()
            .withf(|client, cmd, &client_ok| client.is_some() && cmd == "asdf" && client_ok)
            .times(1);

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            let result = Python::attach(|py| pyshinqlx_client_command(py, 2, "asdf"));
            assert_eq!(result.expect("result was not OK"), true);
        });
    }

    #[rstest]
    #[case(clientState_t::CS_FREE)]
    #[case(clientState_t::CS_ZOMBIE)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn send_server_command_for_non_active_free_client(
        #[case] clientstate: clientState_t,
        _pyshinqlx_setup: (),
    ) {
        let client_try_from_ctx = MockClient::from_context();
        client_try_from_ctx.expect().returning(move |_client_id| {
            let mut mock_client = MockClient::new();
            mock_client.expect_get_state().return_const(clientstate);
            mock_client
        });

        let hook_ctx = mock_hooks::shinqlx_execute_client_command_context();
        hook_ctx.expect().times(0);

        MockEngineBuilder::default().with_max_clients(16).run(|| {
            let result = Python::attach(|py| pyshinqlx_client_command(py, 2, "asdf"));
            assert_eq!(result.expect("result was not OK"), false);
        });
    }
}

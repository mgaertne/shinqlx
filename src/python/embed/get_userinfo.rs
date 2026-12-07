use core::sync::atomic::Ordering;

use super::validate_client_id;
use crate::{
    composition,
    python::{ALLOW_FREE_CLIENT, prelude::*},
};

/// Returns a string with a player's userinfo.
#[pyfunction(name = "get_userinfo")]
pub(crate) fn pyshinqlx_get_userinfo(_py: Python<'_>, client_id: i32) -> PyResult<Option<String>> {
    {
        validate_client_id(client_id)?;

        Ok(composition::players()
            .client(client_id)
            .filter(|client| {
                let allowed_free_clients = ALLOW_FREE_CLIENT.load(Ordering::Acquire);
                !client.is_free() || allowed_free_clients & (1 << client_id as u64) != 0
            })
            .map(|client| client.user_info))
    }
}

#[cfg(test)]
mod get_userinfo_tests {
    use core::sync::atomic::Ordering;

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::{
        engine::types::clientState_t,
        python::{ALLOW_FREE_CLIENT, embed::pyshinqlx_get_userinfo, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_userinfo_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_get_userinfo(py, 0);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_userinfo_for_client_id_below_zero(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_get_userinfo(py, -1);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_userinfo_for_client_id_above_max_clients(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default().with_max_clients(16).run(|| {
            Python::attach(|py| {
                let result = pyshinqlx_get_userinfo(py, 42);
                assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
            });
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_userinfo_for_existing_client(_pyshinqlx_setup: ()) {
        let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
            2,
            clientState_t::CS_ACTIVE.0,
            "asdf",
            0,
        ));

        MockEngineBuilder::default().run(|| {
            let userinfo = Python::attach(|py| pyshinqlx_get_userinfo(py, 2));
            assert_eq!(
                userinfo.expect("result was not OK"),
                Some("asdf".to_string())
            );
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_userinfo_for_non_allowed_free_client(_pyshinqlx_setup: ()) {
        ALLOW_FREE_CLIENT.store(0, Ordering::Release);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
            2,
            clientState_t::CS_FREE.0,
            "asdf",
            0,
        ));

        MockEngineBuilder::default().run(|| {
            let userinfo = Python::attach(|py| pyshinqlx_get_userinfo(py, 2));
            assert_eq!(userinfo.expect("result was not OK"), None);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn get_userinfo_for_allowed_free_client(_pyshinqlx_setup: ()) {
        ALLOW_FREE_CLIENT.store(1 << 2, Ordering::Release);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
            2,
            clientState_t::CS_FREE.0,
            "asdf",
            0,
        ));

        MockEngineBuilder::default().run(|| {
            let userinfo = Python::attach(|py| pyshinqlx_get_userinfo(py, 2));
            assert_eq!(
                userinfo.expect("result was not OK"),
                Some("asdf".to_string())
            );
        });
    }
}

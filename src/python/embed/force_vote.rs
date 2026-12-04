use tap::TryConv;

use crate::{
    engine::types::{clientState_t, voteState_t},
    prelude::*,
    python::{prelude::*, with_main_engine},
};

/// Forces the current vote to either fail or pass.
#[pyfunction]
#[pyo3(name = "force_vote", signature = (_pass))]
pub(crate) fn pyshinqlx_force_vote(py: Python<'_>, _pass: bool) -> PyResult<bool> {
    py.detach(|| {
        if CurrentLevel::try_get()
            .ok()
            .and_then(|current_level| current_level.get_vote_time())
            .is_none()
        {
            return Ok(false);
        }

        with_main_engine(|main_engine| {
            let maxclients = main_engine.get_max_clients();

            let vote = if _pass {
                voteState_t::VOTE_YES
            } else {
                voteState_t::VOTE_NO
            };
            let voters = (0..maxclients)
                .filter(|i| {
                    (*i).try_conv::<Client>()
                        .ok()
                        .filter(|client| client.get_state() == clientState_t::CS_ACTIVE)
                        .is_some()
                })
                .filter_map(|client_id| client_id.try_conv::<GameEntity>().ok())
                .filter_map(|game_entity| game_entity.get_game_client().ok());
            for mut game_client in voters {
                game_client.set_vote_state(vote);
            }
            Ok(true)
        })
    })
}

#[cfg(test)]
mod force_vote_tests {
    use mockall::predicate;
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::{
        engine::types::{clientState_t, voteState_t},
        prelude::*,
        python::{embed::pyshinqlx_force_vote, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        let current_level_try_get_ctx = MockCurrentLevel::try_get_context();
        current_level_try_get_ctx.expect().returning(|| {
            let mut mock_level = MockCurrentLevel::new();
            mock_level.expect_get_vote_time().return_const(21);
            Ok(mock_level)
        });

        Python::attach(|py| {
            let result = pyshinqlx_force_vote(py, true);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_when_no_vote_is_running(_pyshinqlx_setup: ()) {
        let current_level_try_get_ctx = MockCurrentLevel::try_get_context();
        current_level_try_get_ctx
            .expect()
            .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));

        let result = Python::attach(|py| pyshinqlx_force_vote(py, false));
        assert_eq!(result.expect("result was not OK"), false);
    }

    #[rstest]
    #[case(clientState_t::CS_ZOMBIE)]
    #[case(clientState_t::CS_CONNECTED)]
    #[case(clientState_t::CS_FREE)]
    #[case(clientState_t::CS_PRIMED)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_for_non_active_client(#[case] clientstate: clientState_t, _pyshinqlx_setup: ()) {
        let current_level_try_get_ctx = MockCurrentLevel::try_get_context();
        current_level_try_get_ctx.expect().returning(|| {
            let mut mock_level = MockCurrentLevel::new();
            mock_level.expect_get_vote_time().return_const(21);
            Ok(mock_level)
        });

        let client_from_ctx = MockClient::from_context();
        client_from_ctx
            .expect()
            .with(predicate::eq(0))
            .returning(move |_| {
                let mut mock_client = MockClient::new();
                mock_client.expect_get_state().return_const(clientstate);
                mock_client
            });

        MockEngineBuilder::default().with_max_clients(1).run(|| {
            let result = Python::attach(|py| pyshinqlx_force_vote(py, true));

            assert_eq!(result.expect("result was not OK"), true);
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_for_active_client_with_no_game_client(_pyshinqlx_setup: ()) {
        let current_level_try_get_ctx = MockCurrentLevel::try_get_context();
        current_level_try_get_ctx.expect().returning(|| {
            let mut mock_level = MockCurrentLevel::new();
            mock_level.expect_get_vote_time().return_const(21);
            Ok(mock_level)
        });

        let client_from_ctx = MockClient::from_context();
        client_from_ctx
            .expect()
            .with(predicate::eq(0))
            .returning(|_| {
                let mut mock_client = MockClient::new();
                mock_client
                    .expect_get_state()
                    .return_const(clientState_t::CS_ACTIVE);
                mock_client
            });

        MockGameEntityBuilder::default()
            .with_game_client(|| Err(QuakeLiveEngineError::MainEngineNotInitialized))
            .run(predicate::eq(0), || {
                MockEngineBuilder::default().with_max_clients(1).run(|| {
                    let result = Python::attach(|py| pyshinqlx_force_vote(py, true));

                    assert_eq!(result.expect("result was not OK"), true);
                });
            });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_for_active_client_forces_vote(_pyshinqlx_setup: ()) {
        let current_level_try_get_ctx = MockCurrentLevel::try_get_context();
        current_level_try_get_ctx.expect().returning(|| {
            let mut mock_level = MockCurrentLevel::new();
            mock_level.expect_get_vote_time().return_const(21);
            Ok(mock_level)
        });

        let client_from_ctx = MockClient::from_context();
        client_from_ctx
            .expect()
            .with(predicate::eq(0))
            .returning(|_| {
                let mut mock_client = MockClient::new();
                mock_client
                    .expect_get_state()
                    .return_const(clientState_t::CS_ACTIVE);
                mock_client
            });

        MockGameEntityBuilder::default()
            .with_game_client(|| {
                let mut mock_game_client = MockGameClient::new();
                mock_game_client
                    .expect_set_vote_state()
                    .with(predicate::eq(voteState_t::VOTE_YES))
                    .times(1);
                Ok(mock_game_client)
            })
            .run(predicate::eq(0), || {
                MockEngineBuilder::default().with_max_clients(1).run(|| {
                    let result = Python::attach(|py| pyshinqlx_force_vote(py, true));

                    assert_eq!(result.expect("result was not OK"), true);
                });
            });
    }
}

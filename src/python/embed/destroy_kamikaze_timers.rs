use tap::TryConv;

use crate::{engine::qagame::game_entity::entity_id_limit, prelude::*, python::prelude::*};

/// Removes all current kamikaze timers.
#[pyfunction]
#[pyo3(name = "destroy_kamikaze_timers")]
pub(crate) fn pyshinqlx_destroy_kamikaze_timers(py: Python<'_>) -> PyResult<bool> {
    py.detach(|| {
        let mut in_use_entities: Vec<GameEntity> = (0..entity_id_limit())
            .filter_map(|i| (i as i32).try_conv::<GameEntity>().ok())
            .filter(|game_entity| game_entity.in_use())
            .collect();

        let dead_clients = in_use_entities
            .iter()
            .filter(|&game_entity| game_entity.get_health() <= 0)
            .filter_map(|game_entity| game_entity.get_game_client().ok());
        for mut game_client in dead_clients {
            game_client.remove_kamikaze_flag();
        }

        for game_entity in &mut in_use_entities {
            if game_entity.is_kamikaze_timer() {
                game_entity.free_entity();
            }
        }

        Ok(true)
    })
}

#[cfg(test)]
mod destroy_kamikaze_timers_tests {
    use mockall::predicate;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::{
        prelude::*,
        python::{embed::pyshinqlx_destroy_kamikaze_timers, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn destroy_kamikaze_timers_for_not_in_use_game_entity(_pyshinqlx_setup: ()) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| false);
                mock_game_entity.expect_get_health().returning(|| 0);
                mock_game_entity
                    .expect_is_kamikaze_timer()
                    .returning(|| true);
                mock_game_entity.expect_free_entity().times(0);
                mock_game_entity
            });

        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity.expect_get_health().returning(|| 42);
            mock_game_entity.expect_get_game_client().times(0);
            mock_game_entity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_game_entity
                .expect_is_kamikaze_timer()
                .returning(|| false);
            mock_game_entity.expect_free_entity().times(0);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_destroy_kamikaze_timers);
        assert_eq!(result.expect("result was not OK"), true);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn destroy_kamikaze_timers_for_in_use_non_kamikaze_timer(_pyshinqlx_setup: ()) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| true);
                mock_game_entity.expect_get_health().returning(|| 42);
                mock_game_entity.expect_get_game_client().times(0);
                mock_game_entity
                    .expect_is_kamikaze_timer()
                    .returning(|| false);
                mock_game_entity.expect_free_entity().times(0);
                mock_game_entity
            });

        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity.expect_get_health().returning(|| 42);
            mock_game_entity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_game_entity
                .expect_is_kamikaze_timer()
                .returning(|| false);
            mock_game_entity.expect_free_entity().times(0);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_destroy_kamikaze_timers);
        assert_eq!(result.expect("result was not OK"), true);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn destroy_kamikaze_timers_for_in_use_kamikaze_timer_with_health(_pyshinqlx_setup: ()) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| true);
                mock_game_entity.expect_get_health().returning(|| 42);
                mock_game_entity.expect_get_game_client().times(0);
                mock_game_entity
                    .expect_is_kamikaze_timer()
                    .returning(|| true);
                mock_game_entity.expect_free_entity().times(1);
                mock_game_entity
            });

        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity.expect_get_health().returning(|| 42);
            mock_game_entity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_game_entity
                .expect_is_kamikaze_timer()
                .returning(|| false);
            mock_game_entity.expect_free_entity().times(0);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_destroy_kamikaze_timers);
        assert_eq!(result.expect("result was not OK"), true);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn destroy_kamikaze_timers_for_in_use_kamikaze_timer_with_no_health_but_no_game_client(
        _pyshinqlx_setup: (),
    ) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| true);
                mock_game_entity.expect_get_health().returning(|| 0);
                mock_game_entity
                    .expect_get_game_client()
                    .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
                mock_game_entity
                    .expect_is_kamikaze_timer()
                    .returning(|| true);
                mock_game_entity.expect_free_entity().times(1);
                mock_game_entity
            });

        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity.expect_get_health().returning(|| 42);
            mock_game_entity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_game_entity
                .expect_is_kamikaze_timer()
                .returning(|| false);
            mock_game_entity.expect_free_entity().times(0);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_destroy_kamikaze_timers);
        assert_eq!(result.expect("result was not OK"), true);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn destroy_kamikaze_timers_for_in_use_kamikaze_timer_with_no_health_but_game_client(
        _pyshinqlx_setup: (),
    ) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| true);
            mock_game_entity.expect_get_health().returning(|| 0);
            mock_game_entity.expect_get_game_client().returning(|| {
                let mut mock_game_client = MockGameClient::new();
                mock_game_client.expect_remove_kamikaze_flag().times(1);
                Ok(mock_game_client)
            });
            mock_game_entity
                .expect_is_kamikaze_timer()
                .returning(|| true);
            mock_game_entity.expect_free_entity().times(1);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_destroy_kamikaze_timers);
        assert_eq!(result.expect("result was not OK"), true);
    }
}

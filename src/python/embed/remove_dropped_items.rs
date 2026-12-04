use tap::TryConv;

use crate::{engine::qagame::game_entity::entity_id_limit, prelude::*, python::prelude::*};

/// Removes all dropped items.
#[pyfunction]
#[pyo3(name = "remove_dropped_items")]
pub(crate) fn pyshinqlx_remove_dropped_items(py: Python<'_>) -> PyResult<bool> {
    py.detach(|| {
        let dropped_items = (0..entity_id_limit())
            .filter_map(|i| (i as i32).try_conv::<GameEntity>().ok())
            .filter(|game_entity| {
                game_entity.in_use() && game_entity.has_flags() && game_entity.is_dropped_item()
            });
        for mut game_entity in dropped_items {
            game_entity.free_entity();
        }
    });

    Ok(true)
}

#[cfg(test)]
mod remove_dropped_items_tests {
    use mockall::predicate;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::{
        python::{embed::pyshinqlx_remove_dropped_items, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn remove_dropped_items_for_unused_entity(_pyshinqlx_setup: ()) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(1))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| false);
                mock_game_entity.expect_has_flags().returning(|| true);
                mock_game_entity.expect_is_dropped_item().returning(|| true);
                mock_game_entity.expect_free_entity().times(0);
                mock_game_entity
            });
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity.expect_has_flags().returning(|| false);
            mock_game_entity
                .expect_is_dropped_item()
                .returning(|| false);
            mock_game_entity.expect_free_entity().times(0);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_remove_dropped_items);
        assert_eq!(result.expect("result was not OK"), true);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn remove_dropped_items_for_entity_without_flags(_pyshinqlx_setup: ()) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(1))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| true);
                mock_game_entity.expect_has_flags().returning(|| false);
                mock_game_entity.expect_is_dropped_item().returning(|| true);
                mock_game_entity.expect_free_entity().times(0);
                mock_game_entity
            });
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity.expect_has_flags().returning(|| false);
            mock_game_entity
                .expect_is_dropped_item()
                .returning(|| false);
            mock_game_entity.expect_free_entity().times(0);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_remove_dropped_items);
        assert_eq!(result.expect("result was not OK"), true);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn remove_dropped_items_for_non_dropped_entity(_pyshinqlx_setup: ()) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(1))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| true);
                mock_game_entity.expect_has_flags().returning(|| true);
                mock_game_entity
                    .expect_is_dropped_item()
                    .returning(|| false);
                mock_game_entity.expect_free_entity().times(0);
                mock_game_entity
            });
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity.expect_has_flags().returning(|| false);
            mock_game_entity
                .expect_is_dropped_item()
                .returning(|| false);
            mock_game_entity.expect_free_entity().times(0);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_remove_dropped_items);
        assert_eq!(result.expect("result was not OK"), true);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn remove_dropped_items_for_removable_dropped_entities(_pyshinqlx_setup: ()) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| true);
            mock_game_entity.expect_has_flags().returning(|| true);
            mock_game_entity.expect_is_dropped_item().returning(|| true);
            mock_game_entity.expect_free_entity().times(1);
            mock_game_entity
        });

        let result = Python::attach(pyshinqlx_remove_dropped_items);
        assert_eq!(result.expect("result was not OK"), true);
    }
}

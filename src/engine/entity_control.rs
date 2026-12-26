use tap::TryConv;

use super::qagame::game_entity::entity_id_limit;
use super::types::{entityType_t, meansOfDeath_t};
use super::{GameEntity, GameItem};
use crate::domain::entity_control::{EntityChange, EntityControl};

/// Adapter of the entity control port: changes the entities of the running game, looked up on each
/// call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EngineEntityControl;

fn in_use_entities() -> impl Iterator<Item = GameEntity> {
    (0..entity_id_limit())
        .filter_map(|i| (i as i32).try_conv::<GameEntity>().ok())
        .filter(|game_entity| game_entity.in_use())
}

impl EntityControl for EngineEntityControl {
    fn apply(&self, entity_id: i32, change: EntityChange) -> bool {
        let Some(mut game_entity) = entity_id
            .try_conv::<GameEntity>()
            .ok()
            .filter(|game_entity| match change {
                EntityChange::Free | EntityChange::Move(_) => game_entity.in_use(),
                EntityChange::ReplaceItem(_) => {
                    game_entity.in_use() && game_entity.is_game_item(entityType_t::ET_ITEM)
                }
                EntityChange::Slay(_) => game_entity.get_game_client().is_ok(),
            })
        else {
            return false;
        };

        match change {
            EntityChange::Free => game_entity.free_entity(),
            EntityChange::Move(position) => {
                game_entity.set_origin(position);
                return game_entity.link();
            }
            EntityChange::ReplaceItem(item_id) => game_entity.replace_item(item_id),
            EntityChange::Slay(means_of_death) => {
                if game_entity.get_health() > 0
                    && let Ok(means_of_death) = means_of_death.try_conv::<meansOfDeath_t>()
                {
                    game_entity.slay_with_mod(means_of_death);
                }
            }
        }
        true
    }

    fn remove_dropped_items(&self) {
        let dropped_items =
            in_use_entities().filter(|entity| entity.has_flags() && entity.is_dropped_item());
        for mut game_entity in dropped_items {
            game_entity.free_entity();
        }
    }

    fn destroy_kamikaze_timers(&self) {
        let mut entities: Vec<GameEntity> = in_use_entities().collect();

        let dead_clients = entities
            .iter()
            .filter(|&game_entity| game_entity.get_health() <= 0)
            .filter_map(|game_entity| game_entity.get_game_client().ok());
        for mut game_client in dead_clients {
            game_client.remove_kamikaze_flag();
        }

        for game_entity in &mut entities {
            if game_entity.is_kamikaze_timer() {
                game_entity.free_entity();
            }
        }
    }

    fn set_weapon_respawn_time(&self, respawn_time: i32) {
        let respawning_weapons = in_use_entities().filter(GameEntity::is_respawning_weapon);
        for mut game_entity in respawning_weapons {
            game_entity.set_respawn_time(respawn_time);
        }
    }

    fn spawn(&self, vars: &[(String, String)]) -> bool {
        GameEntity::spawn_from_vars(vars)
    }

    #[cfg_attr(
        test,
        allow(
            irrefutable_let_patterns,
            reason = "the mocked item converts infallibly"
        )
    )]
    fn spawn_item(&self, item_id: i32, position: [i32; 3]) {
        if let Ok(mut game_item) = item_id.try_conv::<GameItem>() {
            game_item.spawn((position[0], position[1], position[2]));
        }
    }
}

#[cfg(test)]
mod engine_entity_control_tests {
    use mockall::predicate;

    use super::{EngineEntityControl, EntityControl};
    use crate::prelude::*;
    use crate::test_prelude::*;

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn destroy_kamikaze_timers_for_not_in_use_game_entity() {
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

        EngineEntityControl.destroy_kamikaze_timers();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn destroy_kamikaze_timers_for_in_use_non_kamikaze_timer() {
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

        EngineEntityControl.destroy_kamikaze_timers();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn destroy_kamikaze_timers_for_in_use_kamikaze_timer_with_health() {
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

        EngineEntityControl.destroy_kamikaze_timers();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn destroy_kamikaze_timers_for_in_use_kamikaze_timer_with_no_health_but_no_game_client() {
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

        EngineEntityControl.destroy_kamikaze_timers();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn destroy_kamikaze_timers_for_in_use_kamikaze_timer_with_no_health_but_game_client() {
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

        EngineEntityControl.destroy_kamikaze_timers();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn remove_dropped_items_for_unused_entity() {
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

        EngineEntityControl.remove_dropped_items();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn remove_dropped_items_for_entity_without_flags() {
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

        EngineEntityControl.remove_dropped_items();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn remove_dropped_items_for_non_dropped_entity() {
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

        EngineEntityControl.remove_dropped_items();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn remove_dropped_items_for_removable_dropped_entities() {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| true);
            mock_game_entity.expect_has_flags().returning(|| true);
            mock_game_entity.expect_is_dropped_item().returning(|| true);
            mock_game_entity.expect_free_entity().times(1);
            mock_game_entity
        });

        EngineEntityControl.remove_dropped_items();
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn force_weapon_respawn_time_with_non_in_use_weapon() {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| false);
                mock_game_entity
                    .expect_is_respawning_weapon()
                    .returning(|| true);
                mock_game_entity.expect_set_respawn_time().times(0);
                mock_game_entity
            });
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity
                .expect_is_respawning_weapon()
                .returning(|| false);
            mock_game_entity.expect_set_respawn_time().times(0);
            mock_game_entity
        });

        EngineEntityControl.set_weapon_respawn_time(123);
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn force_weapon_respawn_time_with_non_respawning_weapon() {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_in_use().returning(|| true);
                mock_game_entity
                    .expect_is_respawning_weapon()
                    .returning(|| false);
                mock_game_entity.expect_set_respawn_time().times(0);
                mock_game_entity
            });
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| false);
            mock_game_entity
                .expect_is_respawning_weapon()
                .returning(|| false);
            mock_game_entity.expect_set_respawn_time().times(0);
            mock_game_entity
        });

        EngineEntityControl.set_weapon_respawn_time(123);
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes about a minute per test under Miri")]
    #[serial]
    fn force_weapon_respawn_time_sets_respawn_time_on_in_use_respawning_weapons() {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_in_use().returning(|| true);
            mock_game_entity
                .expect_is_respawning_weapon()
                .returning(|| true);
            mock_game_entity
                .expect_set_respawn_time()
                .with(predicate::eq(123))
                .times(1);
            mock_game_entity
        });

        EngineEntityControl.set_weapon_respawn_time(123);
    }
}

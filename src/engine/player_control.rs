use tap::{TapOptional, TryConv};

use crate::MAIN_ENGINE;
use crate::domain::player_control::{PlayerChange, PlayerControl, PlayerEvent};
use crate::engine::types::{entity_event_t, voteState_t};
use crate::engine::{GameAddEvent, GameClient, GameEntity};
#[cfg(test)]
use crate::hooks::mock_hooks::shinqlx_client_spawn;
#[cfg(not(test))]
use crate::hooks::shinqlx_client_spawn;

/// Adapter of the player control port: changes the entities and game clients of the running
/// engine, looked up on each call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EnginePlayerControl;

impl PlayerControl for EnginePlayerControl {
    fn apply(&self, client_id: i32, change: PlayerChange) -> bool {
        match change {
            PlayerChange::Health(health) => with_entity(client_id, |entity| {
                entity.set_health(health);
                true
            }),
            PlayerChange::Event(event) => show_event(client_id, event),
            PlayerChange::DropHoldable => drop_holdable(client_id),
            PlayerChange::Spawn => spawn(client_id),
            PlayerChange::Vote(pass) => with_game_client(client_id, |game_client| {
                game_client.set_vote_state(if pass {
                    voteState_t::VOTE_YES
                } else {
                    voteState_t::VOTE_NO
                });
                true
            }),
            PlayerChange::Noclip(activate) => with_game_client(client_id, |game_client| {
                let differs = game_client.get_noclip() != activate;
                if differs {
                    game_client.set_noclip(activate);
                }
                differs
            }),
            client_change => with_game_client(client_id, |game_client| {
                change_game_client(game_client, client_change);
                true
            }),
        }
    }
}

fn with_entity(client_id: i32, action: impl FnOnce(&mut GameEntity) -> bool) -> bool {
    client_id
        .try_conv::<GameEntity>()
        .ok()
        .is_some_and(|mut entity| action(&mut entity))
}

fn with_game_client(client_id: i32, action: impl FnOnce(&mut GameClient) -> bool) -> bool {
    client_id
        .try_conv::<GameEntity>()
        .ok()
        .and_then(|entity| entity.get_game_client().ok())
        .is_some_and(|mut game_client| action(&mut game_client))
}

fn change_game_client(game_client: &mut GameClient, change: PlayerChange) {
    match change {
        PlayerChange::Armor(armor) => game_client.set_armor(armor),
        PlayerChange::Weapon(weapon) => game_client.set_weapon(weapon),
        PlayerChange::Weapons(weapons) => game_client.set_weapons(weapons),
        PlayerChange::Ammos(ammos) => game_client.set_ammos(ammos),
        PlayerChange::Powerups(powerups) => game_client.set_powerups(powerups),
        PlayerChange::Holdable(holdable) => game_client.set_holdable(holdable),
        PlayerChange::Flight(flight) => game_client.set_flight(flight),
        PlayerChange::Invulnerability(time) => game_client.set_invulnerability(time),
        PlayerChange::Score(score) => game_client.set_score(score),
        PlayerChange::Velocity(velocity) => {
            game_client.set_velocity((velocity[0], velocity[1], velocity[2]))
        }
        PlayerChange::Position(position) => {
            game_client.set_position((position[0], position[1], position[2]))
        }
        PlayerChange::Privileges(privileges) => game_client.set_privileges(privileges),
        PlayerChange::Health(_)
        | PlayerChange::Event(_)
        | PlayerChange::Noclip(_)
        | PlayerChange::DropHoldable
        | PlayerChange::Spawn
        | PlayerChange::Vote(_) => {}
    }
}

const PAIN_EVENT_PARAMETER: i32 = 99;

fn show_event(client_id: i32, event: PlayerEvent) -> bool {
    let Some(main_engine) = MAIN_ENGINE.load().as_ref().map(|engine| engine.clone()) else {
        return false;
    };
    with_entity(client_id, |entity| {
        let client_number = entity.get_client_number();
        let (event, parameter) = match event {
            PlayerEvent::Death => (entity_event_t::EV_DEATH1, client_number),
            PlayerEvent::Pain => (entity_event_t::EV_PAIN, PAIN_EVENT_PARAMETER),
            PlayerEvent::Gib => (entity_event_t::EV_GIB_PLAYER, client_number),
        };
        main_engine.game_add_event(entity, event, parameter);
        true
    })
}

fn drop_holdable(client_id: i32) -> bool {
    with_game_client(client_id, |game_client| {
        game_client.remove_kamikaze_flag();
        true
    });

    client_id
        .try_conv::<GameEntity>()
        .ok()
        .filter(|entity| {
            entity
                .get_game_client()
                .ok()
                .is_some_and(|game_client| game_client.get_holdable() != HOLDABLE_NONE)
        })
        .tap_some_mut(|entity| entity.drop_holdable())
        .is_some()
}

fn spawn(client_id: i32) -> bool {
    client_id
        .try_conv::<GameEntity>()
        .ok()
        .filter(|entity| entity.get_game_client().is_ok())
        .tap_some_mut(|entity| {
            if let Ok(mut game_client) = entity.get_game_client() {
                game_client.spawn();
            }
            shinqlx_client_spawn(entity);
        })
        .is_some()
}

const HOLDABLE_NONE: i32 = 0;

#[cfg(test)]
mod engine_player_control_tests {
    use mockall::{Sequence, predicate};
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{EnginePlayerControl, PlayerChange, PlayerControl, PlayerEvent};
    use crate::engine::types::entity_event_t;
    use crate::engine::{MockGameClient, QuakeLiveEngineError};
    use crate::hooks::mock_hooks;
    use crate::test_prelude::*;

    #[rstest]
    #[serial]
    fn game_client_changes_without_game_client_are_refused() {
        MockGameEntityBuilder::default()
            .with_game_client(|| Err(QuakeLiveEngineError::MainEngineNotInitialized))
            .run(predicate::always(), || {
                assert!(!EnginePlayerControl.apply(2, PlayerChange::Score(5)));
            });
    }

    #[rstest]
    #[case(0, false)]
    #[case(27, true)]
    #[serial]
    fn drop_holdable_removes_the_kamikaze_flag_and_drops_a_carried_item(
        #[case] carried: i32,
        #[case] dropped: bool,
    ) {
        let mut seq = Sequence::new();
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx
            .expect()
            .times(1)
            .in_sequence(&mut seq)
            .returning(|_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity.expect_get_game_client().returning(|| {
                    let mut mock_game_client = MockGameClient::new();
                    mock_game_client.expect_remove_kamikaze_flag().times(1);
                    Ok(mock_game_client)
                });
                mock_game_entity
            });
        game_entity_from_ctx
            .expect()
            .times(1)
            .in_sequence(&mut seq)
            .returning(move |_| {
                let mut mock_game_entity = MockGameEntity::new();
                mock_game_entity
                    .expect_get_game_client()
                    .returning(move || {
                        let mut mock_game_client = MockGameClient::new();
                        mock_game_client.expect_get_holdable().return_const(carried);
                        Ok(mock_game_client)
                    });
                mock_game_entity
                    .expect_drop_holdable()
                    .times(usize::from(dropped));
                mock_game_entity
            });

        assert_eq!(
            EnginePlayerControl.apply(2, PlayerChange::DropHoldable),
            dropped
        );
    }

    #[rstest]
    #[case(PlayerEvent::Death, entity_event_t::EV_DEATH1, 42)]
    #[case(PlayerEvent::Pain, entity_event_t::EV_PAIN, 99)]
    #[case(PlayerEvent::Gib, entity_event_t::EV_GIB_PLAYER, 42)]
    #[serial]
    fn events_are_shown_with_the_parameter_the_game_expects(
        #[case] event: PlayerEvent,
        #[case] expected_event: entity_event_t,
        #[case] expected_parameter: i32,
    ) {
        let game_entity_from_ctx = MockGameEntity::from_context();
        game_entity_from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity.expect_get_client_number().return_const(42);
            mock_game_entity
        });

        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_game_add_event()
                    .withf(move |_entity, &entity_event, &event_param| {
                        entity_event == expected_event && event_param == expected_parameter
                    })
                    .times(1);
            })
            .run(|| {
                assert!(EnginePlayerControl.apply(2, PlayerChange::Event(event)));
            });
    }

    #[test]
    #[serial]
    fn events_without_engine_are_refused() {
        assert!(!EnginePlayerControl.apply(2, PlayerChange::Event(PlayerEvent::Death)));
    }

    #[rstest]
    #[serial]
    fn spawn_resets_the_game_client_and_calls_the_spawn_hook() {
        let client_spawn_ctx = mock_hooks::shinqlx_client_spawn_context();
        client_spawn_ctx.expect().returning_st(|_| ()).times(1);

        MockGameEntityBuilder::default()
            .with_game_client(|| {
                let mut mock_game_client = MockGameClient::new();
                mock_game_client.expect_spawn().times(..=1);
                Ok(mock_game_client)
            })
            .run(predicate::always(), || {
                assert!(EnginePlayerControl.apply(2, PlayerChange::Spawn));
            });
    }

    #[rstest]
    #[case(true, true, false)]
    #[case(true, false, true)]
    #[case(false, true, true)]
    #[case(false, false, false)]
    #[serial]
    fn noclip_only_changes_when_the_state_differs(
        #[case] current: bool,
        #[case] activate: bool,
        #[case] changes: bool,
    ) {
        MockGameEntityBuilder::default()
            .with_game_client(move || {
                let mut mock_game_client = MockGameClient::new();
                mock_game_client.expect_get_noclip().return_const(current);
                mock_game_client
                    .expect_set_noclip::<bool>()
                    .with(predicate::eq(activate))
                    .times(usize::from(changes));
                Ok(mock_game_client)
            })
            .run(predicate::always(), || {
                assert_eq!(
                    EnginePlayerControl.apply(2, PlayerChange::Noclip(activate)),
                    changes
                );
            });
    }
}

use tap::{TapOptional, TryConv};

#[cfg(test)]
use crate::hooks::mock_hooks::shinqlx_client_spawn;
#[cfg(not(test))]
use crate::hooks::shinqlx_client_spawn;
use crate::{
    domain::player_control::{PlayerChange, PlayerControl},
    engine::{GameClient, GameEntity},
};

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
            PlayerChange::DropHoldable => drop_holdable(client_id),
            PlayerChange::Spawn => spawn(client_id),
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
        | PlayerChange::Noclip(_)
        | PlayerChange::DropHoldable
        | PlayerChange::Spawn => {}
    }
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
    use mockall::predicate;
    use rstest::rstest;

    use super::{EnginePlayerControl, PlayerChange, PlayerControl};
    use crate::{
        engine::{MockGameClient, QuakeLiveEngineError},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn game_client_changes_without_game_client_are_refused() {
        MockGameEntityBuilder::default()
            .with_game_client(|| Err(QuakeLiveEngineError::MainEngineNotInitialized))
            .run(predicate::always(), || {
                assert!(!EnginePlayerControl.apply(2, PlayerChange::Score(5)));
            });
    }

    #[rstest]
    #[case(true, true, false)]
    #[case(true, false, true)]
    #[case(false, true, true)]
    #[case(false, false, false)]
    #[cfg_attr(miri, ignore)]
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

use core::hint::cold_path;

use tap::TryConv;

use super::{Client, GameEntity};
use crate::MAIN_ENGINE;
use crate::domain::EngineUnavailable;
use crate::domain::game_events::Team;
use crate::domain::players::{
    ClientView, ConnectionState, EntityView, PlayerCondition, PlayerStateView, PlayerStatsView,
    Players, PrivilegeLevel, Weapon,
};

/// Adapter of the players port: the clients and entities of the running engine, looked up on each
/// call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EnginePlayers;

impl Players for EnginePlayers {
    fn max_clients(&self) -> Result<i32, EngineUnavailable> {
        MAIN_ENGINE
            .load()
            .as_ref()
            .map(|main_engine| main_engine.get_max_clients())
            .ok_or_else(|| {
                cold_path();
                EngineUnavailable
            })
    }

    fn client(&self, client_id: i32) -> Option<ClientView> {
        client_id
            .try_conv::<Client>()
            .ok()
            .map(|client| ClientView {
                connection_state: ConnectionState::from_code(client.get_state().0)
                    .unwrap_or_default(),
                user_info: client.get_user_info().into_owned(),
                steam_id: client.get_steam_id(),
                is_bot: client.is_bot(),
            })
    }

    fn entity(&self, client_id: i32) -> Option<EntityView> {
        client_id
            .try_conv::<GameEntity>()
            .ok()
            .map(|game_entity| EntityView {
                name: game_entity.get_player_name(),
                team: Team::from_code(game_entity.get_team().0).unwrap_or(Team::Spectator),
                privileges: PrivilegeLevel::from_code(game_entity.get_privileges().0)
                    .unwrap_or_default(),
            })
    }

    fn state(&self, client_id: i32) -> Option<PlayerStateView> {
        let game_entity = client_id.try_conv::<GameEntity>().ok()?;
        let game_client = game_entity.get_game_client().ok()?;
        let mut condition = PlayerCondition::empty();
        condition.set(PlayerCondition::ALIVE, game_client.is_alive());
        condition.set(PlayerCondition::NOCLIP, game_client.get_noclip());
        condition.set(PlayerCondition::CHATTING, game_client.is_chatting());
        condition.set(PlayerCondition::FROZEN, game_client.is_frozen());
        Some(PlayerStateView {
            condition,
            position: game_client.get_position(),
            velocity: game_client.get_velocity(),
            health: game_entity.get_health(),
            armor: game_client.get_armor(),
            weapon: Weapon::from_code(game_client.get_weapon().into()),
            weapons: game_client.get_weapons(),
            ammo: game_client.get_ammos(),
            powerups: game_client.get_powerups(),
            holdable: game_client.get_holdable(),
            flight_fuel: game_client.get_current_flight_fuel(),
            flight_max_fuel: game_client.get_max_flight_fuel(),
            flight_thrust: game_client.get_flight_thrust(),
            flight_refuel: game_client.get_flight_refuel(),
        })
    }

    fn stats(&self, client_id: i32) -> Option<PlayerStatsView> {
        let game_client = client_id
            .try_conv::<GameEntity>()
            .ok()?
            .get_game_client()
            .ok()?;
        Some(PlayerStatsView {
            score: game_client.get_score(),
            kills: game_client.get_kills(),
            deaths: game_client.get_deaths(),
            damage_dealt: game_client.get_damage_dealt(),
            damage_taken: game_client.get_damage_taken(),
            time_on_team: game_client.get_time_on_team(),
            ping: game_client.get_ping(),
        })
    }
}

#[cfg(test)]
mod engine_players_tests {
    use mockall::predicate;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{EnginePlayers, EngineUnavailable, Players};
    use crate::domain::game_events::Team;
    use crate::domain::players::{
        CLIENT_ACTIVE, CLIENT_FREE, ClientView, ConnectionState, EntityView, PlayerCondition,
        PrivilegeLevel, Weapon,
    };
    use crate::engine::types::{clientState_t, privileges_t, team_t, weapon_t};
    use crate::prelude::*;
    use crate::python::{Holdable, pyshinqlx_test_support};
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn max_clients_without_engine_reports_it() {
        assert_eq!(EnginePlayers.max_clients(), Err(EngineUnavailable));
    }

    #[test]
    #[serial]
    fn max_clients_comes_from_the_main_engine() {
        MockEngineBuilder::default()
            .with_max_clients(16)
            .run(|| assert_eq!(EnginePlayers.max_clients(), Ok(16)));
    }

    fn game_entity_with_client() -> MockGameEntity {
        game_entity_with_flags(true, true, true, true)
    }

    fn game_entity_with_flags(
        alive: bool,
        noclip: bool,
        chatting: bool,
        frozen: bool,
    ) -> MockGameEntity {
        let mut mock_game_entity = MockGameEntity::new();
        mock_game_entity
            .expect_get_game_client()
            .returning(move || {
                let mut mock_game_client = MockGameClient::new();
                mock_game_client
                    .expect_get_position()
                    .returning(|| (1.0, 2.0, 3.0));
                mock_game_client
                    .expect_get_velocity()
                    .returning(|| (4.0, 5.0, 6.0));
                mock_game_client.expect_is_alive().returning(move || alive);
                mock_game_client.expect_get_armor().returning(|| 456);
                mock_game_client
                    .expect_get_noclip()
                    .returning(move || noclip);
                mock_game_client
                    .expect_get_weapon()
                    .returning(|| weapon_t::WP_NAILGUN);
                mock_game_client
                    .expect_get_weapons()
                    .returning(|| [1, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 1]);
                mock_game_client
                    .expect_get_ammos()
                    .returning(|| [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
                mock_game_client
                    .expect_get_powerups()
                    .returning(|| [12, 34, 56, 78, 90, 24]);
                mock_game_client
                    .expect_get_holdable()
                    .returning(|| Holdable::Kamikaze.into());
                mock_game_client
                    .expect_get_current_flight_fuel()
                    .returning(|| 12);
                mock_game_client
                    .expect_get_max_flight_fuel()
                    .returning(|| 34);
                mock_game_client.expect_get_flight_thrust().returning(|| 56);
                mock_game_client.expect_get_flight_refuel().returning(|| 78);
                mock_game_client
                    .expect_is_chatting()
                    .returning(move || chatting);
                mock_game_client
                    .expect_is_frozen()
                    .returning(move || frozen);
                mock_game_client.expect_get_score().returning(|| 42);
                mock_game_client.expect_get_kills().returning(|| 7);
                mock_game_client.expect_get_deaths().returning(|| 9);
                mock_game_client
                    .expect_get_damage_dealt()
                    .returning(|| 5000);
                mock_game_client
                    .expect_get_damage_taken()
                    .returning(|| 4200);
                mock_game_client.expect_get_time_on_team().returning(|| 123);
                mock_game_client.expect_get_ping().returning(|| 9);
                Ok(mock_game_client)
            });
        mock_game_entity.expect_get_health().returning(|| 123);
        mock_game_entity
    }

    #[test]
    #[serial]
    fn the_state_comes_from_the_game_client_of_the_entity() {
        let from_ctx = MockGameEntity::from_context();
        from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| game_entity_with_client());

        assert_eq!(
            EnginePlayers.state(2),
            Some(pyshinqlx_test_support::default_player_state_view())
        );
    }

    #[rstest]
    #[case(true, false, false, false, PlayerCondition::ALIVE)]
    #[case(false, true, false, false, PlayerCondition::NOCLIP)]
    #[case(false, false, true, false, PlayerCondition::CHATTING)]
    #[case(false, false, false, true, PlayerCondition::FROZEN)]
    #[case(false, false, false, false, PlayerCondition::empty())]
    #[serial]
    fn every_flag_of_the_condition_comes_from_its_own_question(
        #[case] alive: bool,
        #[case] noclip: bool,
        #[case] chatting: bool,
        #[case] frozen: bool,
        #[case] expected: PlayerCondition,
    ) {
        let from_ctx = MockGameEntity::from_context();
        from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(move |_| game_entity_with_flags(alive, noclip, chatting, frozen));

        assert_eq!(
            EnginePlayers.state(2).map(|view| view.condition),
            Some(expected)
        );
    }

    #[test]
    #[serial]
    fn the_stats_come_from_the_game_client_of_the_entity() {
        let from_ctx = MockGameEntity::from_context();
        from_ctx
            .expect()
            .with(predicate::eq(2))
            .returning(|_| game_entity_with_client());

        assert_eq!(
            EnginePlayers.stats(2),
            Some(pyshinqlx_test_support::default_player_stats_view())
        );
    }

    #[test]
    #[serial]
    fn an_entity_without_game_client_has_neither_state_nor_stats() {
        let from_ctx = MockGameEntity::from_context();
        from_ctx.expect().returning(|_| {
            let mut mock_game_entity = MockGameEntity::new();
            mock_game_entity
                .expect_get_game_client()
                .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));
            mock_game_entity
        });

        assert_eq!(EnginePlayers.state(2), None);
        assert_eq!(EnginePlayers.stats(2), None);
    }

    #[test]
    #[serial]
    fn the_client_comes_from_the_slot_of_the_engine() {
        let mut mock_client = MockClient::new();
        mock_client
            .expect_get_state()
            .return_const(clientState_t::CS_ACTIVE);
        mock_client
            .expect_get_user_info()
            .returning(|| r"\name\Mynx".into());
        mock_client.expect_get_steam_id().return_const(1234u64);
        mock_client.expect_is_bot().return_const(true);
        let from_ctx = MockClient::from_context();
        from_ctx
            .expect()
            .with(predicate::eq(2))
            .return_once_st(|_| mock_client);

        assert_eq!(
            EnginePlayers.client(2),
            Some(ClientView {
                connection_state: ConnectionState::Active,
                user_info: r"\name\Mynx".to_owned(),
                steam_id: 1234,
                is_bot: true,
            })
        );
    }

    #[test]
    #[serial]
    fn the_entity_comes_from_the_game_entity_of_the_slot() {
        let mut mock_game_entity = MockGameEntity::new();
        mock_game_entity
            .expect_get_player_name()
            .returning(|| "Mynx".to_owned());
        mock_game_entity
            .expect_get_team()
            .return_const(team_t::TEAM_RED);
        mock_game_entity
            .expect_get_privileges()
            .return_const(privileges_t::PRIV_ADMIN);
        let from_ctx = MockGameEntity::from_context();
        from_ctx
            .expect()
            .with(predicate::eq(2))
            .return_once_st(|_| mock_game_entity);

        assert_eq!(
            EnginePlayers.entity(2),
            Some(EntityView {
                name: "Mynx".to_owned(),
                team: Team::Red,
                privileges: PrivilegeLevel::Admin,
            })
        );
    }

    #[test]
    fn the_numbers_of_the_domain_match_the_engine() {
        assert_eq!(CLIENT_FREE, clientState_t::CS_FREE.0);
        assert_eq!(CLIENT_ACTIVE, clientState_t::CS_ACTIVE.0);
        assert_eq!(ConnectionState::Zombie.code(), clientState_t::CS_ZOMBIE.0);
        assert_eq!(
            ConnectionState::Connected.code(),
            clientState_t::CS_CONNECTED.0
        );
        assert_eq!(ConnectionState::Primed.code(), clientState_t::CS_PRIMED.0);
        assert_eq!(Team::Spectator.code(), team_t::TEAM_SPECTATOR.0);
        assert_eq!(PrivilegeLevel::Banned.code(), privileges_t::PRIV_BANNED.0);
        assert_eq!(PrivilegeLevel::Root.code(), privileges_t::PRIV_ROOT.0);
        assert_eq!(Weapon::Gauntlet.code(), i32::from(weapon_t::WP_GAUNTLET));
        assert_eq!(Weapon::Hands.code(), i32::from(weapon_t::WP_HANDS));
    }
}

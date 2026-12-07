use core::hint::cold_path;

use tap::TryConv;

use super::{Client, GameEntity};
use crate::{
    MAIN_ENGINE,
    domain::players::{ClientView, EntityView, Players, PlayersError},
};

/// Adapter of the players port: the clients and entities of the running engine, looked up on each
/// call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EnginePlayers;

impl Players for EnginePlayers {
    fn max_clients(&self) -> Result<i32, PlayersError> {
        MAIN_ENGINE
            .load()
            .as_ref()
            .map(|main_engine| main_engine.get_max_clients())
            .ok_or_else(|| {
                cold_path();
                PlayersError::EngineUnavailable
            })
    }

    fn client(&self, client_id: i32) -> Option<ClientView> {
        client_id
            .try_conv::<Client>()
            .ok()
            .map(|client| ClientView {
                connection_state: client.get_state().0,
                user_info: client.get_user_info().into_owned(),
                steam_id: client.get_steam_id(),
            })
    }

    fn entity(&self, client_id: i32) -> Option<EntityView> {
        client_id
            .try_conv::<GameEntity>()
            .ok()
            .map(|game_entity| EntityView {
                name: game_entity.get_player_name(),
                team: game_entity.get_team().0,
                privileges: game_entity.get_privileges().0,
            })
    }
}

#[cfg(test)]
mod engine_players_tests {
    use pretty_assertions::assert_eq;

    use super::{EnginePlayers, Players, PlayersError};
    use crate::{
        domain::players::{CLIENT_ACTIVE, CLIENT_FREE},
        engine::types::clientState_t,
        test_prelude::*,
    };

    #[test]
    #[serial]
    fn max_clients_without_engine_reports_it() {
        assert_eq!(
            EnginePlayers.max_clients(),
            Err(PlayersError::EngineUnavailable)
        );
    }

    #[test]
    #[serial]
    fn max_clients_comes_from_the_main_engine() {
        MockEngineBuilder::default()
            .with_max_clients(16)
            .run(|| assert_eq!(EnginePlayers.max_clients(), Ok(16)));
    }

    #[test]
    fn the_free_state_matches_the_engine() {
        assert_eq!(CLIENT_FREE, clientState_t::CS_FREE.0);
        assert_eq!(CLIENT_ACTIVE, clientState_t::CS_ACTIVE.0);
    }
}

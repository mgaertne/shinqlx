//! Port for reading the players on the server.

use core::fmt;

/// The connection state of a client slot that can be reused for a new connection.
pub(crate) const CLIENT_FREE: i32 = 0;

/// The connection state of a client that has left and is about to be freed.
pub(crate) const CLIENT_ZOMBIE: i32 = 1;

/// The connection state of a client that is fully in the game.
pub(crate) const CLIENT_ACTIVE: i32 = 4;

/// Why the players could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum PlayersError {
    /// The engine behind the players is not available yet.
    EngineUnavailable,
}

impl fmt::Display for PlayersError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EngineUnavailable => f.write_str("main quake live engine not set"),
        }
    }
}

impl core::error::Error for PlayersError {}

/// What the server knows about the connection of a client slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClientView {
    /// Raw connection state of the slot, `CLIENT_FREE` for unused slots.
    pub(crate) connection_state: i32,
    pub(crate) user_info: String,
    pub(crate) steam_id: u64,
}

impl ClientView {
    pub(crate) fn is_free(&self) -> bool {
        self.connection_state == CLIENT_FREE
    }

    pub(crate) fn is_active(&self) -> bool {
        self.connection_state == CLIENT_ACTIVE
    }

    /// The client is connected, it is neither unused nor on its way out.
    pub(crate) fn is_connected(&self) -> bool {
        ![CLIENT_FREE, CLIENT_ZOMBIE].contains(&self.connection_state)
    }
}

/// What the game knows about the player behind a client slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntityView {
    pub(crate) name: String,
    pub(crate) team: i32,
    pub(crate) privileges: i32,
}

/// What the game knows about the state of a player in the game.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlayerStateView {
    pub(crate) is_alive: bool,
    pub(crate) position: (f32, f32, f32),
    pub(crate) velocity: (f32, f32, f32),
    pub(crate) health: i32,
    pub(crate) armor: i32,
    pub(crate) noclip: bool,
    /// The raw number of the weapon in use.
    pub(crate) weapon: i32,
    pub(crate) weapons: [i32; 15],
    pub(crate) ammo: [i32; 15],
    pub(crate) powerups: [i32; 6],
    /// The raw number of the holdable item, `0` for none.
    pub(crate) holdable: i32,
    pub(crate) flight_fuel: i32,
    pub(crate) flight_max_fuel: i32,
    pub(crate) flight_thrust: i32,
    pub(crate) flight_refuel: i32,
    pub(crate) is_chatting: bool,
    pub(crate) is_frozen: bool,
}

/// What the game knows about the score of a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlayerStatsView {
    pub(crate) score: i32,
    pub(crate) kills: i32,
    pub(crate) deaths: i32,
    pub(crate) damage_dealt: i32,
    pub(crate) damage_taken: i32,
    /// The time in milliseconds the player has been on a team.
    pub(crate) time_on_team: i32,
    pub(crate) ping: i32,
}

/// Reads the client slots and the player entities of the server.
pub(crate) trait Players: Send + Sync {
    /// The number of client slots of the server.
    fn max_clients(&self) -> Result<i32, PlayersError>;

    /// The connection of the slot, or `None` if the engine has no such client.
    fn client(&self, client_id: i32) -> Option<ClientView>;

    /// The player entity of the slot, or `None` if the game has no such entity.
    fn entity(&self, client_id: i32) -> Option<EntityView>;

    /// The state of the player in the slot, or `None` if the game has no player there.
    fn state(&self, client_id: i32) -> Option<PlayerStateView>;

    /// The stats of the player in the slot, or `None` if the game has no player there.
    fn stats(&self, client_id: i32) -> Option<PlayerStatsView>;
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::{collections::BTreeMap, sync::Arc};

    use parking_lot::Mutex;

    use super::{ClientView, EntityView, PlayerStateView, PlayerStatsView, Players, PlayersError};

    #[derive(Debug, Default)]
    struct State {
        max_clients: Option<i32>,
        clients: BTreeMap<i32, ClientView>,
        entities: BTreeMap<i32, EntityView>,
        states: BTreeMap<i32, PlayerStateView>,
        stats: BTreeMap<i32, PlayerStatsView>,
    }

    /// Players in memory, so tests need no engine structures.
    ///
    /// Without `with_max_clients` the engine counts as unavailable. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryPlayers {
        state: Arc<Mutex<State>>,
    }

    impl MemoryPlayers {
        pub(crate) fn with_max_clients(self, max_clients: i32) -> Self {
            self.state.lock().max_clients = Some(max_clients);
            self
        }

        pub(crate) fn with_client(
            self,
            client_id: i32,
            connection_state: i32,
            user_info: impl Into<String>,
            steam_id: u64,
        ) -> Self {
            self.state.lock().clients.insert(
                client_id,
                ClientView {
                    connection_state,
                    user_info: user_info.into(),
                    steam_id,
                },
            );
            self
        }

        pub(crate) fn with_entity(
            self,
            client_id: i32,
            name: impl Into<String>,
            team: i32,
            privileges: i32,
        ) -> Self {
            self.state.lock().entities.insert(
                client_id,
                EntityView {
                    name: name.into(),
                    team,
                    privileges,
                },
            );
            self
        }

        pub(crate) fn with_state(self, client_id: i32, state: PlayerStateView) -> Self {
            self.state.lock().states.insert(client_id, state);
            self
        }

        pub(crate) fn with_stats(self, client_id: i32, stats: PlayerStatsView) -> Self {
            self.state.lock().stats.insert(client_id, stats);
            self
        }
    }

    impl Players for MemoryPlayers {
        fn max_clients(&self) -> Result<i32, PlayersError> {
            self.state
                .lock()
                .max_clients
                .ok_or(PlayersError::EngineUnavailable)
        }

        fn client(&self, client_id: i32) -> Option<ClientView> {
            self.state.lock().clients.get(&client_id).cloned()
        }

        fn entity(&self, client_id: i32) -> Option<EntityView> {
            self.state.lock().entities.get(&client_id).cloned()
        }

        fn state(&self, client_id: i32) -> Option<PlayerStateView> {
            self.state.lock().states.get(&client_id).cloned()
        }

        fn stats(&self, client_id: i32) -> Option<PlayerStatsView> {
            self.state.lock().stats.get(&client_id).cloned()
        }
    }
}

#[cfg(test)]
mod memory_players_tests {
    use pretty_assertions::assert_eq;

    use super::{CLIENT_FREE, Players, PlayersError, memory::MemoryPlayers};

    #[test]
    fn without_max_clients_the_engine_is_unavailable() {
        assert_eq!(
            MemoryPlayers::default().max_clients(),
            Err(PlayersError::EngineUnavailable)
        );
    }

    #[test]
    fn known_slots_are_returned_and_unknown_ones_are_not() {
        let players = MemoryPlayers::default()
            .with_max_clients(8)
            .with_client(2, 4, r"\name\Mynx", 42)
            .with_entity(2, "Mynx", 1, 0);

        assert_eq!(players.max_clients(), Ok(8));
        let client = players.client(2).expect("client 2 is set");
        assert_eq!(client.user_info, r"\name\Mynx");
        assert_eq!(client.steam_id, 42);
        assert!(!client.is_free());
        assert_eq!(players.entity(2).expect("entity 2 is set").name, "Mynx");
        assert_eq!(players.client(3), None);
        assert_eq!(players.entity(3), None);
    }

    #[test]
    fn a_free_slot_is_free() {
        let players = MemoryPlayers::default().with_client(0, CLIENT_FREE, "", 0);

        assert!(players.client(0).expect("client 0 is set").is_free());
    }
}

//! Port for reading the players on the server.

use super::EngineUnavailable;
use super::game_events::Team;

/// The connection state of a client slot that can be reused for a new connection, as the engine
/// numbers it.
#[cfg(test)]
pub(crate) const CLIENT_FREE: i32 = 0;

/// The connection state of a client that has left and is about to be freed, as the engine numbers
/// it.
#[cfg(test)]
pub(crate) const CLIENT_ZOMBIE: i32 = 1;

/// The connection state of a client that is fully in the game, as the engine numbers it.
#[cfg(test)]
pub(crate) const CLIENT_ACTIVE: i32 = 4;

/// How far a client is connected to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ConnectionState {
    /// The slot can be reused for a new connection.
    #[default]
    Free,
    /// The client has left and the slot is about to be freed.
    Zombie,
    /// The client is connecting and has no game state yet.
    Connected,
    /// The game state has been sent, but the client has not played yet.
    Primed,
    /// The client is fully in the game.
    Active,
}

impl ConnectionState {
    /// The state of the number the engine uses, `None` for a number that names no state.
    pub(crate) fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Free),
            1 => Some(Self::Zombie),
            2 => Some(Self::Connected),
            3 => Some(Self::Primed),
            4 => Some(Self::Active),
            _ => None,
        }
    }

    /// The number the engine gives the state.
    pub(crate) fn code(self) -> i32 {
        match self {
            Self::Free => 0,
            Self::Zombie => 1,
            Self::Connected => 2,
            Self::Primed => 3,
            Self::Active => 4,
        }
    }
}

/// What the server lets a player do, as the game keeps it for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PrivilegeLevel {
    Banned,
    #[default]
    None,
    Moderator,
    Admin,
    Root,
}

impl PrivilegeLevel {
    /// The level of the number the game uses, `None` for a number that names no level.
    pub(crate) fn from_code(code: i32) -> Option<Self> {
        match code {
            -1 => Some(Self::Banned),
            0 => Some(Self::None),
            1 => Some(Self::Moderator),
            2 => Some(Self::Admin),
            3 => Some(Self::Root),
            _ => None,
        }
    }

    /// The number the game gives the level.
    pub(crate) fn code(self) -> i32 {
        match self {
            Self::Banned => -1,
            Self::None => 0,
            Self::Moderator => 1,
            Self::Admin => 2,
            Self::Root => 3,
        }
    }
}

/// The weapons of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Weapon {
    Gauntlet,
    MachineGun,
    Shotgun,
    GrenadeLauncher,
    RocketLauncher,
    Lightning,
    Railgun,
    PlasmaGun,
    Bfg,
    GrapplingHook,
    NailGun,
    ProxLauncher,
    ChainGun,
    Hmg,
    Hands,
}

impl Weapon {
    /// The weapon of the number the game uses, `None` for no weapon (`0`) and for a number that
    /// names no weapon.
    pub(crate) fn from_code(code: i32) -> Option<Self> {
        match code {
            1 => Some(Self::Gauntlet),
            2 => Some(Self::MachineGun),
            3 => Some(Self::Shotgun),
            4 => Some(Self::GrenadeLauncher),
            5 => Some(Self::RocketLauncher),
            6 => Some(Self::Lightning),
            7 => Some(Self::Railgun),
            8 => Some(Self::PlasmaGun),
            9 => Some(Self::Bfg),
            10 => Some(Self::GrapplingHook),
            11 => Some(Self::NailGun),
            12 => Some(Self::ProxLauncher),
            13 => Some(Self::ChainGun),
            14 => Some(Self::Hmg),
            15 => Some(Self::Hands),
            _ => None,
        }
    }

    /// The number the game gives the weapon.
    pub(crate) fn code(self) -> i32 {
        match self {
            Self::Gauntlet => 1,
            Self::MachineGun => 2,
            Self::Shotgun => 3,
            Self::GrenadeLauncher => 4,
            Self::RocketLauncher => 5,
            Self::Lightning => 6,
            Self::Railgun => 7,
            Self::PlasmaGun => 8,
            Self::Bfg => 9,
            Self::GrapplingHook => 10,
            Self::NailGun => 11,
            Self::ProxLauncher => 12,
            Self::ChainGun => 13,
            Self::Hmg => 14,
            Self::Hands => 15,
        }
    }
}

/// What the server knows about the connection of a client slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClientView {
    /// How far the client is connected, `Free` for unused slots.
    pub(crate) connection_state: ConnectionState,
    pub(crate) user_info: String,
    pub(crate) steam_id: u64,
    /// The client is a bot of the server, not a connection over the network.
    pub(crate) is_bot: bool,
}

impl ClientView {
    pub(crate) fn is_free(&self) -> bool {
        self.connection_state == ConnectionState::Free
    }

    pub(crate) fn is_active(&self) -> bool {
        self.connection_state == ConnectionState::Active
    }

    /// The client is connected, it is neither unused nor on its way out.
    pub(crate) fn is_connected(&self) -> bool {
        !matches!(
            self.connection_state,
            ConnectionState::Free | ConnectionState::Zombie
        )
    }

    /// The value of a key in the user info of the client.
    pub(crate) fn info_value(&self, key: &str) -> Option<&str> {
        let mut fields = self.user_info.split('\\').skip(1);
        while let Some(name) = fields.next() {
            let value = fields.next()?;
            if name.eq_ignore_ascii_case(key) {
                return Some(value);
            }
        }
        None
    }

    /// The `userinfo` command that gives the key the value and keeps the rest; a key that the user
    /// info does not have yet is added at the end.
    pub(crate) fn userinfo_command_with(&self, key: &str, value: &str) -> String {
        let mut pairs = Vec::new();
        let mut fields = self.user_info.split('\\').skip(1);
        while let Some(name) = fields.next() {
            pairs.push((name, fields.next().unwrap_or_default()));
        }
        let mut found = false;
        let values = pairs
            .iter()
            .flat_map(|&(name, old)| {
                let same = name.eq_ignore_ascii_case(key);
                found |= same;
                [r"\", name, r"\", if same { value } else { old }]
            })
            .collect::<String>();
        let added = if found {
            String::new()
        } else {
            format!(r"\{key}\{value}")
        };
        format!(r#"userinfo "{values}{added}""#)
    }

    /// The IP address the client connected from, without the port; empty if the user info has none.
    pub(crate) fn ip(&self) -> &str {
        self.info_value("ip")
            .and_then(|address| address.split(':').next())
            .unwrap_or_default()
    }
}

/// What the game knows about the player behind a client slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntityView {
    pub(crate) name: String,
    pub(crate) team: Team,
    pub(crate) privileges: PrivilegeLevel,
}

bitflags::bitflags! {
    /// What is the case with a player in the game at the moment.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) struct PlayerCondition: u8 {
        const ALIVE = 1;
        const NOCLIP = 1 << 1;
        const CHATTING = 1 << 2;
        const FROZEN = 1 << 3;
    }
}

/// What the game knows about the state of a player in the game.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlayerStateView {
    pub(crate) condition: PlayerCondition,
    pub(crate) position: (f32, f32, f32),
    pub(crate) velocity: (f32, f32, f32),
    pub(crate) health: i32,
    pub(crate) armor: i32,
    /// The weapon in use, `None` if the player holds none.
    pub(crate) weapon: Option<Weapon>,
    pub(crate) weapons: [i32; 15],
    pub(crate) ammo: [i32; 15],
    pub(crate) powerups: [i32; 6],
    /// The raw number of the holdable item, `0` for none.
    pub(crate) holdable: i32,
    pub(crate) flight_fuel: i32,
    pub(crate) flight_max_fuel: i32,
    pub(crate) flight_thrust: i32,
    pub(crate) flight_refuel: i32,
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
    fn max_clients(&self) -> Result<i32, EngineUnavailable>;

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
    use alloc::collections::BTreeMap;
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{
        ClientView, ConnectionState, EngineUnavailable, EntityView, PlayerStateView,
        PlayerStatsView, Players, PrivilegeLevel, Team,
    };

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
                    connection_state: ConnectionState::from_code(connection_state)
                        .unwrap_or_default(),
                    user_info: user_info.into(),
                    steam_id,
                    is_bot: false,
                },
            );
            self
        }

        pub(crate) fn with_bot(self, client_id: i32) -> Self {
            if let Some(client) = self.state.lock().clients.get_mut(&client_id) {
                client.is_bot = true;
            }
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
                    team: Team::from_code(team).unwrap_or(Team::Spectator),
                    privileges: PrivilegeLevel::from_code(privileges).unwrap_or_default(),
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
        fn max_clients(&self) -> Result<i32, EngineUnavailable> {
            self.state.lock().max_clients.ok_or(EngineUnavailable)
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
    use rstest::rstest;

    use super::memory::MemoryPlayers;
    use super::{
        CLIENT_ACTIVE, CLIENT_FREE, ConnectionState, EngineUnavailable, Players, PrivilegeLevel,
        Team, Weapon,
    };

    #[test]
    fn without_max_clients_the_engine_is_unavailable() {
        assert_eq!(
            MemoryPlayers::default().max_clients(),
            Err(EngineUnavailable)
        );
    }

    #[test]
    fn known_slots_are_returned_and_unknown_ones_are_not() {
        let players = MemoryPlayers::default()
            .with_max_clients(8)
            .with_client(2, 4, r"\name\Mynx", 42)
            .with_entity(2, "Mynx", 1, 3);

        assert_eq!(players.max_clients(), Ok(8));
        let client = players.client(2).expect("client 2 is set");
        assert_eq!(client.user_info, r"\name\Mynx");
        assert_eq!(client.steam_id, 42);
        assert!(!client.is_free());
        let entity = players.entity(2).expect("entity 2 is set");
        assert_eq!(
            (entity.name.as_str(), entity.team, entity.privileges),
            ("Mynx", Team::Red, PrivilegeLevel::Root)
        );
        assert_eq!(players.client(3), None);
        assert_eq!(players.entity(3), None);
    }

    #[rstest]
    #[case(r"\name\Mynx\ip\192.0.2.7:27960\rate\25000", "192.0.2.7")]
    #[case(r"\IP\192.0.2.8\name\Mynx", "192.0.2.8")]
    #[case(r"\name\Mynx", "")]
    #[case(r"\name\Mynx\ip", "")]
    #[case("", "")]
    fn the_ip_of_a_client_comes_from_its_user_info_without_the_port(
        #[case] user_info: &str,
        #[case] expected: &str,
    ) {
        let players = MemoryPlayers::default().with_client(1, CLIENT_ACTIVE, user_info, 1);

        let client = players.client(1).expect("client 1 is set");

        assert_eq!(client.ip(), expected);
    }

    #[rstest]
    #[case(r"\name\Mynx\rate\25000", r#"userinfo "\name\^1Mynx\rate\25000""#)]
    #[case(r"\Name\Mynx\rate\25000", r#"userinfo "\Name\^1Mynx\rate\25000""#)]
    #[case(r"\rate\25000", r#"userinfo "\rate\25000\name\^1Mynx""#)]
    #[case("", r#"userinfo "\name\^1Mynx""#)]
    fn the_userinfo_command_changes_one_value_and_keeps_the_rest(
        #[case] user_info: &str,
        #[case] expected: &str,
    ) {
        let players = MemoryPlayers::default().with_client(1, CLIENT_ACTIVE, user_info, 1);

        let client = players.client(1).expect("client 1 is set");

        assert_eq!(client.userinfo_command_with("name", "^1Mynx"), expected);
    }

    #[test]
    fn the_numbers_of_the_engine_name_their_states_and_levels() {
        let states = (0..=4)
            .map(|code| ConnectionState::from_code(code).map(ConnectionState::code))
            .collect::<Vec<_>>();
        let levels = (-1..=3)
            .map(|code| PrivilegeLevel::from_code(code).map(PrivilegeLevel::code))
            .collect::<Vec<_>>();

        assert_eq!(states, (0..=4).map(Some).collect::<Vec<_>>());
        assert_eq!(levels, (-1..=3).map(Some).collect::<Vec<_>>());
        assert_eq!(ConnectionState::from_code(5), None);
        assert_eq!(PrivilegeLevel::from_code(4), None);
        assert_eq!(Team::Blue.code(), 2);
    }

    #[test]
    fn every_weapon_has_its_number_and_no_other_number_names_one() {
        let codes = (1..=15)
            .map(|code| Weapon::from_code(code).map(Weapon::code))
            .collect::<Vec<_>>();

        assert_eq!(codes, (1..=15).map(Some).collect::<Vec<_>>());
        assert_eq!(Weapon::from_code(0), None);
        assert_eq!(Weapon::from_code(16), None);
    }

    #[test]
    fn a_slot_in_a_state_nobody_knows_counts_as_free() {
        let players = MemoryPlayers::default().with_client(0, 9, "", 0);

        assert!(players.client(0).expect("client 0 is set").is_free());
    }

    #[test]
    fn a_free_slot_is_free() {
        let players = MemoryPlayers::default().with_client(0, CLIENT_FREE, "", 0);

        assert!(players.client(0).expect("client 0 is set").is_free());
    }
}

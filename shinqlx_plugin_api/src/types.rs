//! The plain values that the events and the host talk about.

use core::fmt;

/// The slot of a client on the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClientId(i32);

impl ClientId {
    /// The client in the slot `id`.
    #[must_use]
    pub const fn new(id: i32) -> Self {
        Self(id)
    }

    /// The number of the slot.
    #[must_use]
    pub const fn get(self) -> i32 {
        self.0
    }
}

impl From<i32> for ClientId {
    fn from(id: i32) -> Self {
        Self::new(id)
    }
}

impl fmt::Display for ClientId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The team a player plays in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Team {
    /// Everybody against everybody, as in free for all.
    Free,
    /// The red team.
    Red,
    /// The blue team.
    Blue,
    /// Watching without playing.
    Spectator,
}

/// Who a chat message is meant for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ChatScope {
    /// Everybody on the server.
    Everybody,
    /// The team of the player.
    Team,
}

/// What the server knows about a player.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PlayerInfo {
    /// The slot of the player.
    pub client_id: ClientId,
    /// The name as the player shows it, with the color codes.
    pub name: String,
    /// The Steam ID of the player.
    pub steam_id: u64,
    /// The team the player plays in.
    pub team: Team,
}

impl PlayerInfo {
    /// The information about the player in the slot `client_id`.
    #[must_use]
    pub fn new(client_id: ClientId, name: impl Into<String>, steam_id: u64, team: Team) -> Self {
        Self {
            client_id,
            name: name.into(),
            steam_id,
            team,
        }
    }
}

#[cfg(test)]
mod types_tests {
    use pretty_assertions::assert_eq;

    use super::{ClientId, PlayerInfo, Team};

    #[test]
    fn a_client_id_is_the_number_of_its_slot() {
        let id = ClientId::from(7);

        assert_eq!(id.get(), 7);
        assert_eq!(id, ClientId::new(7));
        assert_eq!(id.to_string(), "7");
    }

    #[test]
    fn the_client_ids_are_ordered_by_slot() {
        assert!(ClientId::new(2) < ClientId::new(10));
    }

    #[test]
    fn player_info_keeps_what_it_is_given() {
        let player = PlayerInfo::new(ClientId::new(3), "^1bob", 76_561_198_000_000_000, Team::Red);

        assert_eq!(player.client_id, ClientId::new(3));
        assert_eq!(player.name, "^1bob");
        assert_eq!(player.steam_id, 76_561_198_000_000_000);
        assert_eq!(player.team, Team::Red);
    }
}

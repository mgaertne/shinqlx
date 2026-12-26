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

/// The team a player asks for with the `team` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TeamChoice {
    /// A team the player named.
    Team(Team),
    /// The player leaves the choice to the server.
    Any,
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

/// What hurt or killed a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum MeansOfDeath {
    /// The server does not tell what it was.
    #[default]
    Unknown,
    /// The shotgun.
    Shotgun,
    /// The gauntlet.
    Gauntlet,
    /// The machine gun.
    Machinegun,
    /// A grenade that hit directly.
    Grenade,
    /// The blast of a grenade.
    GrenadeSplash,
    /// A rocket that hit directly.
    Rocket,
    /// The blast of a rocket.
    RocketSplash,
    /// A plasma shot that hit directly.
    Plasma,
    /// The splash of a plasma shot.
    PlasmaSplash,
    /// The railgun.
    Railgun,
    /// The lightning gun.
    Lightning,
    /// A BFG shot that hit directly.
    Bfg,
    /// The blast of a BFG shot.
    BfgSplash,
    /// Drowning.
    Water,
    /// Slime.
    Slime,
    /// Lava.
    Lava,
    /// Being crushed by a door or a platform.
    Crush,
    /// A telefrag.
    Telefrag,
    /// A fall from too high.
    Falling,
    /// The player killed themselves.
    Suicide,
    /// A laser of the map.
    TargetLaser,
    /// A hurt trigger of the map.
    TriggerHurt,
    /// The nail gun.
    Nail,
    /// The chain gun.
    Chaingun,
    /// A proximity mine.
    ProximityMine,
    /// A kamikaze.
    Kamikaze,
    /// The juiced powerup.
    Juiced,
    /// The grappling hook.
    Grapple,
    /// A change of the team.
    SwitchTeams,
    /// Thawing in Freeze Tag.
    Thaw,
    /// A discharge of the lightning gun under water.
    LightningDischarge,
    /// The heavy machine gun.
    Hmg,
    /// A headshot of the railgun.
    RailgunHeadshot,
}

impl MeansOfDeath {
    /// All the causes, in the order of the numbers that the game gives them.
    pub const ALL: [Self; 34] = [
        Self::Unknown,
        Self::Shotgun,
        Self::Gauntlet,
        Self::Machinegun,
        Self::Grenade,
        Self::GrenadeSplash,
        Self::Rocket,
        Self::RocketSplash,
        Self::Plasma,
        Self::PlasmaSplash,
        Self::Railgun,
        Self::Lightning,
        Self::Bfg,
        Self::BfgSplash,
        Self::Water,
        Self::Slime,
        Self::Lava,
        Self::Crush,
        Self::Telefrag,
        Self::Falling,
        Self::Suicide,
        Self::TargetLaser,
        Self::TriggerHurt,
        Self::Nail,
        Self::Chaingun,
        Self::ProximityMine,
        Self::Kamikaze,
        Self::Juiced,
        Self::Grapple,
        Self::SwitchTeams,
        Self::Thaw,
        Self::LightningDischarge,
        Self::Hmg,
        Self::RailgunHeadshot,
    ];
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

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

/// What the game knows about a player in the game: how well the player is and how the player did.
///
/// The fields are public to read and to set when a test builds one with [`PlayerState::new`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct PlayerState {
    /// Whether the player is alive.
    pub alive: bool,
    /// Whether the player is frozen, as in Freeze Tag.
    pub frozen: bool,
    /// The health of the player.
    pub health: i32,
    /// The armor of the player.
    pub armor: i32,
    /// The weapon in use, as the game numbers the weapons (`0` for none, `1` for the gauntlet).
    pub weapon: i32,
    /// Where the player is.
    pub position: [f32; 3],
    /// How fast the player moves.
    pub velocity: [f32; 3],
    /// The score of the player.
    pub score: i32,
    /// The kills of the player in this game.
    pub kills: i32,
    /// The deaths of the player in this game.
    pub deaths: i32,
    /// The damage the player dealt in this game.
    pub damage_dealt: i32,
    /// The damage the player took in this game.
    pub damage_taken: i32,
    /// How long the player has been on a team, in milliseconds.
    pub time_on_team: i32,
    /// The ping of the player in milliseconds.
    pub ping: i32,
}

impl PlayerState {
    /// A player that is alive, with no health, no score and no ping yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            alive: true,
            ..Self::default()
        }
    }
}

/// Where a game is on its way from the warmup to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GameState {
    /// The players are warming up and the game has not started.
    Warmup,
    /// The countdown to the start runs.
    Countdown,
    /// The game is on.
    InProgress,
}

/// Where a round of a round based game is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RoundState {
    /// Before the first round.
    Pregame,
    /// The players get ready for the round.
    RoundWarmup,
    /// The teams are shuffled between the rounds.
    RoundShuffle,
    /// The round is on.
    RoundBegun,
    /// The round has been decided.
    RoundOver,
    /// After the last round.
    Postgame,
}

/// The game that is running: the map, the factory, how far it is, the scores and the limits.
///
/// The fields are public to read and to set when a test builds one with [`GameInfo::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct GameInfo {
    /// The short name of the map.
    pub map: String,
    /// The short name of the factory the game runs on.
    pub factory: String,
    /// How far the game is, `None` if the server does not tell.
    pub state: Option<GameState>,
    /// Where the round is, `None` if there is no level or no round.
    pub round_state: Option<RoundState>,
    /// The score of the red team.
    pub red_score: i32,
    /// The score of the blue team.
    pub blue_score: i32,
    /// The time limit in minutes, `0` for none.
    pub timelimit: i32,
    /// The frag limit, `0` for none.
    pub fraglimit: i32,
    /// The number of rounds, `0` for no limit.
    pub roundlimit: i32,
    /// The time limit of a round in seconds, `0` for none.
    pub roundtimelimit: i32,
    /// The score limit, `0` for none.
    pub scorelimit: i32,
    /// The capture limit, `0` for none.
    pub capturelimit: i32,
    /// The size of a team.
    pub teamsize: i32,
    /// The number of slots on the server.
    pub maxclients: i32,
}

impl GameInfo {
    /// A game on the map and the factory, with no state, no scores and no limits.
    #[must_use]
    pub fn new(map: impl Into<String>, factory: impl Into<String>) -> Self {
        Self {
            map: map.into(),
            factory: factory.into(),
            state: None,
            round_state: None,
            red_score: 0,
            blue_score: 0,
            timelimit: 0,
            fraglimit: 0,
            roundlimit: 0,
            roundtimelimit: 0,
            scorelimit: 0,
            capturelimit: 0,
            teamsize: 0,
            maxclients: 0,
        }
    }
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

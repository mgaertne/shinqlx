//! What the server knows about the running game, read from the serverinfo, the scores and the level.

use super::configstring::ConfigstringStore;
use super::derived_events::parse_pairs;
use super::level::Level;

const SERVERINFO: u16 = 0;
const SCORES_RED: u16 = 6;
const SCORES_BLUE: u16 = 7;

/// Where a game is on its way from the warmup to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GameState {
    Warmup,
    Countdown,
    InProgress,
}

impl GameState {
    /// The state the cvar `g_gameState` names, `None` for a name that the game does not use.
    pub(crate) fn from_cvar(value: &str) -> Option<Self> {
        match value {
            "PRE_GAME" => Some(Self::Warmup),
            "COUNT_DOWN" => Some(Self::Countdown),
            "IN_PROGRESS" => Some(Self::InProgress),
            _ => None,
        }
    }

    /// The name that the plugins know the state by.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Warmup => "warmup",
            Self::Countdown => "countdown",
            Self::InProgress => "in_progress",
        }
    }
}

/// Where a round of a round based game is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RoundState {
    Pregame,
    RoundWarmup,
    RoundShuffle,
    RoundBegun,
    RoundOver,
    Postgame,
}

impl RoundState {
    /// The state of the number the game uses, `None` for a number that names no state.
    pub(crate) fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Pregame),
            1 => Some(Self::RoundWarmup),
            2 => Some(Self::RoundShuffle),
            3 => Some(Self::RoundBegun),
            4 => Some(Self::RoundOver),
            5 => Some(Self::Postgame),
            _ => None,
        }
    }

    /// The name that the plugins know the state by.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Pregame => "pregame",
            Self::RoundWarmup => "round_warmup",
            Self::RoundShuffle => "round_shuffle",
            Self::RoundBegun => "round_begun",
            Self::RoundOver => "round_over",
            Self::Postgame => "postgame",
        }
    }
}

/// The game that is running: the map, the factory, how far it is, the scores and the limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameInfo {
    pub(crate) map: String,
    pub(crate) factory: String,
    pub(crate) state: Option<GameState>,
    pub(crate) round_state: Option<RoundState>,
    pub(crate) red_score: i32,
    pub(crate) blue_score: i32,
    pub(crate) timelimit: i32,
    pub(crate) fraglimit: i32,
    pub(crate) roundlimit: i32,
    pub(crate) roundtimelimit: i32,
    pub(crate) scorelimit: i32,
    pub(crate) capturelimit: i32,
    pub(crate) teamsize: i32,
    pub(crate) maxclients: i32,
}

/// Reads the running game, `None` while the server loads a map and has no serverinfo.
pub(crate) fn read(configstrings: &dyn ConfigstringStore, level: &dyn Level) -> Option<GameInfo> {
    let serverinfo = configstrings.get(SERVERINFO).ok()?;
    if serverinfo.is_empty() {
        return None;
    }
    let pairs = parse_pairs(&serverinfo);
    let text = |key: &str| {
        pairs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    let number = |key: &str| text(key).parse::<i32>().unwrap_or_default();
    let score = |index: u16| {
        configstrings
            .get(index)
            .ok()
            .and_then(|value| value.parse::<i32>().ok())
            .unwrap_or_default()
    };

    Some(GameInfo {
        map: text("mapname"),
        factory: text("g_factory"),
        state: GameState::from_cvar(&text("g_gameState")),
        round_state: level.round_state().and_then(RoundState::from_code),
        red_score: score(SCORES_RED),
        blue_score: score(SCORES_BLUE),
        timelimit: number("timelimit"),
        fraglimit: number("fraglimit"),
        roundlimit: number("roundlimit"),
        roundtimelimit: number("roundtimelimit"),
        scorelimit: number("scorelimit"),
        capturelimit: number("capturelimit"),
        teamsize: number("teamsize"),
        maxclients: number("sv_maxclients"),
    })
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{GameInfo, GameState, RoundState, read};
    use crate::domain::configstring::memory::MemoryConfigstrings;
    use crate::domain::level::memory::MemoryLevel;

    const SERVERINFO: &str = "\\mapname\\campgrounds\\g_factory\\ca\\g_gameState\\IN_PROGRESS\
        \\timelimit\\15\\fraglimit\\50\\roundlimit\\10\\roundtimelimit\\120\\scorelimit\\150\
        \\capturelimit\\8\\teamsize\\4\\sv_maxclients\\16";

    #[rstest]
    #[case("PRE_GAME", Some(GameState::Warmup), "warmup")]
    #[case("COUNT_DOWN", Some(GameState::Countdown), "countdown")]
    #[case("IN_PROGRESS", Some(GameState::InProgress), "in_progress")]
    fn the_game_state_comes_from_the_cvar_and_has_its_name(
        #[case] cvar: &str,
        #[case] state: Option<GameState>,
        #[case] name: &str,
    ) {
        assert_eq!(GameState::from_cvar(cvar), state);
        assert_eq!(state.map(GameState::name), Some(name));
    }

    #[test]
    fn a_game_state_that_the_game_does_not_use_is_none() {
        assert_eq!(GameState::from_cvar("SOMETHING"), None);
        assert_eq!(GameState::from_cvar(""), None);
    }

    #[rstest]
    #[case(0, "pregame")]
    #[case(1, "round_warmup")]
    #[case(2, "round_shuffle")]
    #[case(3, "round_begun")]
    #[case(4, "round_over")]
    #[case(5, "postgame")]
    fn the_round_state_comes_from_its_number_and_has_its_name(
        #[case] code: i32,
        #[case] name: &str,
    ) {
        assert_eq!(
            RoundState::from_code(code).map(RoundState::name),
            Some(name)
        );
    }

    #[rstest]
    #[case(-1)]
    #[case(6)]
    fn a_number_that_names_no_round_state_is_none(#[case] code: i32) {
        assert_eq!(RoundState::from_code(code), None);
    }

    #[test]
    fn the_game_is_read_from_the_serverinfo_the_scores_and_the_level() {
        let configstrings = MemoryConfigstrings::default()
            .with(0, SERVERINFO)
            .with(6, "7")
            .with(7, "3");
        let level = MemoryLevel::running().with_round_state(3);

        assert_eq!(
            read(&configstrings, &level),
            Some(GameInfo {
                map: "campgrounds".to_owned(),
                factory: "ca".to_owned(),
                state: Some(GameState::InProgress),
                round_state: Some(RoundState::RoundBegun),
                red_score: 7,
                blue_score: 3,
                timelimit: 15,
                fraglimit: 50,
                roundlimit: 10,
                roundtimelimit: 120,
                scorelimit: 150,
                capturelimit: 8,
                teamsize: 4,
                maxclients: 16,
            })
        );
    }

    #[test]
    fn the_scores_and_the_round_state_default_when_there_is_nothing_to_read() {
        let configstrings = MemoryConfigstrings::default().with(0, "\\mapname\\thunderstruck");

        let game = read(&configstrings, &MemoryLevel::default()).expect("a game");

        assert_eq!(
            (
                game.map.as_str(),
                game.red_score,
                game.blue_score,
                game.round_state,
                game.state
            ),
            ("thunderstruck", 0, 0, None, None)
        );
    }

    #[rstest]
    #[case("")]
    fn there_is_no_game_without_a_serverinfo(#[case] serverinfo: &str) {
        let configstrings = MemoryConfigstrings::default().with(0, serverinfo);

        assert_eq!(read(&configstrings, &MemoryLevel::default()), None);
    }
}

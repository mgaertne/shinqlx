use derive_more::Display;

use crate::domain::players::PlayerStatsView;
use crate::python::prelude::*;

/// A player's score and some basic stats.
#[pyclass(
    module = "_shinqlx",
    name = "PlayerStats",
    frozen,
    get_all,
    sequence,
    str
)]
#[derive(Debug, PartialEq, Display)]
#[display(
    "PlayerStats(score={score}, kills={kills}, deaths={deaths}, \
    damage_dealt={damage_dealt}, damage_taken={damage_taken}, \
    time={time}, ping={ping})"
)]
pub(crate) struct PlayerStats {
    /// The player's primary score.
    pub(crate) score: i32,
    /// The player's number of kills.
    pub(crate) kills: i32,
    /// The player's number of deaths.
    pub(crate) deaths: i32,
    /// The player's total damage dealt.
    pub(crate) damage_dealt: i32,
    /// The player's total damage taken.
    pub(crate) damage_taken: i32,
    /// The time in milliseconds the player has been on a team since the game started.
    pub(crate) time: i32,
    /// The player's ping.
    pub(crate) ping: i32,
}

impl From<PlayerStatsView> for PlayerStats {
    fn from(view: PlayerStatsView) -> Self {
        Self {
            score: view.score,
            kills: view.kills,
            deaths: view.deaths,
            damage_dealt: view.damage_dealt,
            damage_taken: view.damage_taken,
            time: view.time_on_team,
            ping: view.ping,
        }
    }
}

#[pymethods]
impl PlayerStats {
    fn __repr__(&self) -> String {
        format!("{self}")
    }
}

#[cfg(test)]
mod player_stats_tests {
    use pretty_assertions::assert_eq;

    use super::PlayerStats;
    use crate::python::pyshinqlx_test_support;

    fn default_player_stats() -> PlayerStats {
        PlayerStats {
            score: 42,
            kills: 7,
            deaths: 9,
            damage_dealt: 5000,
            damage_taken: 4200,
            time: 123,
            ping: 9,
        }
    }

    #[test]
    fn player_stats_to_str() {
        assert_eq!(
            format!("{}", default_player_stats()),
            "PlayerStats(score=42, kills=7, deaths=9, damage_dealt=5000, damage_taken=4200, \
            time=123, ping=9)"
        );
    }

    #[test]
    fn player_stats_repr() {
        assert_eq!(
            default_player_stats().__repr__(),
            "PlayerStats(score=42, kills=7, deaths=9, damage_dealt=5000, damage_taken=4200, \
            time=123, ping=9)"
        );
    }

    #[test]
    fn player_stats_from_view() {
        assert_eq!(
            PlayerStats::from(pyshinqlx_test_support::default_player_stats_view()),
            default_player_stats()
        );
    }
}

//! The score and the clock of the match, as the configstrings of the game tell them.

use alloc::string::String;
use core::time::Duration;

use crate::events::info_value;
use crate::without_colors;

const SERVERINFO: u16 = 0;
const WARMUP: u16 = 5;
const FIRST_SCORE: u16 = 6;
const SECOND_SCORE: u16 = 7;
const LEVEL_START: u16 = 13;
const INTERMISSION: u16 = 14;
const FIRST_LEADER: u16 = 659;
const SECOND_LEADER: u16 = 660;
const ROUND_START: u16 = 662;
const PAUSE_START: u16 = 669;
/// The score of a place nobody holds.
const NO_SCORE: i32 = -9999;
/// How long before the end of a round its clock is shown, in milliseconds.
const LAST_OF_A_ROUND: i64 = 30_000;

/// The time of the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchClock {
    /// The match has not begun.
    Warmup,
    /// How long the match has been running.
    Running(Duration),
    /// How long the match has been running beyond its time limit.
    Overtime(Duration),
}

/// How the match stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// Of red and blue in team games, of the first two places otherwise.
    pub scores: [Option<i32>; 2],
    /// Who holds the first two places of a game without teams, without color codes.
    pub leaders: [String; 2],
    /// The time of the match.
    pub clock: MatchClock,
    /// How long the round still lasts, told only shortly before its end.
    pub round_left: Option<Duration>,
}

/// What the configstrings have told so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Book {
    scores: [Option<i32>; 2],
    leaders: [String; 2],
    warmup: bool,
    level_start: i32,
    /// The server time the clock stands still at, because of a pause.
    paused_at: Option<i32>,
    /// The server time the match ended at.
    ended_at: Option<i32>,
    round_start: Option<i32>,
    /// In minutes.
    time_limit: u32,
    /// In seconds.
    round_limit: u32,
}

fn milliseconds(passed: i64) -> Duration {
    Duration::from_millis(u64::try_from(passed).unwrap_or_default())
}

impl Book {
    /// Takes what a configstring tells at this server time.
    pub(crate) fn configstring(&mut self, index: u16, value: &[u8], server_time: i32) {
        let value = String::from_utf8_lossy(value);
        let time = || value.parse().ok().filter(|&time: &i32| time > 0);
        let score = || value.parse().ok().filter(|&score| score != NO_SCORE);
        let limit = |key| {
            info_value(&value, key)
                .and_then(|limit| limit.parse().ok())
                .unwrap_or_default()
        };
        match index {
            SERVERINFO => {
                self.time_limit = limit("timelimit");
                self.round_limit = limit("roundtimelimit");
            }
            WARMUP => self.warmup = info_value(&value, "time").is_some_and(|time| time != "0"),
            FIRST_SCORE => self.scores[0] = score(),
            SECOND_SCORE => self.scores[1] = score(),
            LEVEL_START => self.level_start = value.parse().unwrap_or_default(),
            INTERMISSION => self.ended_at = (value == "1").then_some(server_time),
            FIRST_LEADER => self.leaders[0] = without_colors(&value),
            SECOND_LEADER => self.leaders[1] = without_colors(&value),
            ROUND_START => self.round_start = time(),
            PAUSE_START => self.paused_at = time(),
            _ => {}
        }
    }

    pub(crate) fn at(&self, server_time: i32) -> Standing {
        let now = self.ended_at.or(self.paused_at).unwrap_or(server_time);
        let passed = i64::from(now) - i64::from(self.level_start);
        let limit = i64::from(self.time_limit) * 60_000;
        let clock = match passed {
            _ if self.warmup => MatchClock::Warmup,
            _ if limit > 0 && passed > limit => MatchClock::Overtime(milliseconds(passed - limit)),
            _ => MatchClock::Running(milliseconds(passed)),
        };
        let round_left = self
            .round_start
            .filter(|_| !self.warmup && self.ended_at.is_none())
            .map(|start| i64::from(self.round_limit) * 1000 - (i64::from(now) - i64::from(start)))
            .filter(|&left| left > 0 && left <= LAST_OF_A_ROUND)
            .map(milliseconds);
        Standing {
            scores: self.scores,
            leaders: self.leaders.clone(),
            clock,
            round_left,
        }
    }
}

#[cfg(test)]
mod standing_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    fn told(configstrings: &[(u16, &str)]) -> Book {
        let mut book = Book::default();
        for &(index, value) in configstrings {
            book.configstring(index, value.as_bytes(), 90_000);
        }
        book
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[rstest]
    #[case::warmup(&[(WARMUP, "\\time\\-1")], MatchClock::Warmup)]
    #[case::countdown(&[(WARMUP, "\\time\\50000")], MatchClock::Warmup)]
    #[case::running(&[(WARMUP, "\\time\\0"), (LEVEL_START, "40000")], MatchClock::Running(SECOND * 60))]
    #[case::paused(&[(LEVEL_START, "40000"), (PAUSE_START, "70000")], MatchClock::Running(SECOND * 30))]
    #[case::gone_on(&[(PAUSE_START, "70000"), (PAUSE_START, ""), (LEVEL_START, "60000")], MatchClock::Running(SECOND * 40))]
    #[case::overtime(&[(SERVERINFO, "\\timelimit\\1"), (LEVEL_START, "25000")], MatchClock::Overtime(SECOND * 15))]
    fn the_clock_runs_from_the_begin_of_the_match(
        #[case] configstrings: &[(u16, &str)],
        #[case] expected: MatchClock,
    ) {
        assert_eq!(told(configstrings).at(100_000).clock, expected);
    }

    #[rstest]
    #[case::early(61_000, None)]
    #[case::near_its_end(70_000, Some(SECOND * 30))]
    #[case::over(100_000, None)]
    fn the_end_of_a_round_is_counted_down(
        #[case] server_time: i32,
        #[case] expected: Option<Duration>,
    ) {
        let book = told(&[(SERVERINFO, "\\roundtimelimit\\60"), (ROUND_START, "40000")]);

        assert_eq!(book.at(server_time).round_left, expected);
    }

    #[test]
    fn places_nobody_holds_have_no_score() {
        let book = told(&[
            (FIRST_SCORE, "3"),
            (SECOND_SCORE, "-9999"),
            (FIRST_LEADER, "^1Sarge"),
        ]);

        let standing = book.at(0);

        assert_eq!(standing.scores, [Some(3), None]);
        assert_eq!(standing.leaders, ["Sarge".into(), String::new()]);
    }
}

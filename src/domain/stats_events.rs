//! What the stats messages of the game say about a match: its start and end, its rounds and the
//! teams of the players.

use core::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use super::game_events::Team;
use super::player_death::StatsPlayer;

/// A match starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameStart {
    /// The name of the map.
    pub(crate) map: String,
    /// The factory of the game.
    pub(crate) factory: String,
    /// The data of the message as JSON text.
    pub(crate) json: String,
}

/// A round is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoundEnd {
    /// The number of the round.
    pub(crate) round: i32,
    /// The team that won, `None` if no team won.
    pub(crate) team_won: Option<Team>,
    /// The data of the message as JSON text.
    pub(crate) json: String,
}

/// A match is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameEnd {
    /// Whether the match was aborted.
    pub(crate) aborted: bool,
    /// The name of the map.
    pub(crate) map: String,
    /// The message of the game about why the match ended.
    pub(crate) exit_message: String,
    /// The data of the message as JSON text.
    pub(crate) json: String,
}

/// A player went to another team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TeamSwitch {
    /// The player who switched.
    pub(crate) player: StatsPlayer,
    /// The team the player left.
    pub(crate) old_team: Team,
    /// The team the player joined.
    pub(crate) new_team: Team,
}

/// What a stats message of the game tells about a match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MatchEvent {
    Start(GameStart),
    RoundOver(RoundEnd),
    End(GameEnd),
    TeamSwitch(TeamSwitch),
}

/// Reads the stats messages in the order they come. It remembers whether a match runs, because
/// the report of a match only counts after the start of one.
#[derive(Debug, Default)]
pub(crate) struct MatchReader {
    in_progress: AtomicBool,
}

impl MatchReader {
    /// The event of a stats message, `None` for the messages that tell nothing about a match.
    pub(crate) fn read(&self, stats: &Value) -> Option<MatchEvent> {
        let data = &stats["DATA"];
        match stats["TYPE"].as_str()? {
            "MATCH_STARTED" => {
                self.in_progress.store(true, Ordering::Release);
                Some(MatchEvent::Start(GameStart {
                    map: text_of(data, "MAP"),
                    factory: text_of(data, "FACTORY"),
                    json: data.to_string(),
                }))
            }
            "ROUND_OVER" => Some(MatchEvent::RoundOver(RoundEnd {
                round: data["ROUND"]
                    .as_i64()
                    .and_then(|round| i32::try_from(round).ok())
                    .unwrap_or_default(),
                team_won: data["TEAM_WON"].as_str().and_then(team_named),
                json: data.to_string(),
            })),
            "MATCH_REPORT" => self.in_progress.swap(false, Ordering::AcqRel).then(|| {
                MatchEvent::End(GameEnd {
                    aborted: data["ABORTED"].as_bool().unwrap_or_default(),
                    map: text_of(data, "MAP"),
                    exit_message: text_of(data, "EXIT_MSG"),
                    json: data.to_string(),
                })
            }),
            "PLAYER_SWITCHTEAM" => team_switch(&data["KILLER"]).map(MatchEvent::TeamSwitch),
            _ => None,
        }
    }
}

fn text_of(data: &Value, key: &str) -> String {
    data[key].as_str().unwrap_or_default().to_owned()
}

fn team_named(name: &str) -> Option<Team> {
    match name.to_ascii_uppercase().as_str() {
        "FREE" => Some(Team::Free),
        "RED" => Some(Team::Red),
        "BLUE" => Some(Team::Blue),
        "SPECTATOR" => Some(Team::Spectator),
        _ => None,
    }
}

fn team_switch(player: &Value) -> Option<TeamSwitch> {
    let old_team = team_named(player["OLD_TEAM"].as_str()?)?;
    let new_team = team_named(player["TEAM"].as_str()?)?;
    (old_team != new_team).then_some(TeamSwitch {
        player: StatsPlayer::from_value(player)?,
        old_team,
        new_team,
    })
}

#[cfg(test)]
mod stats_events_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use serde_json::{Value, json};

    use super::{GameEnd, MatchEvent, MatchReader, RoundEnd, TeamSwitch, team_named};
    use crate::domain::game_events::Team;
    use crate::domain::player_death::StatsPlayer;

    fn message(kind: &str, data: &Value) -> Value {
        json!({ "DATA": data, "TYPE": kind })
    }

    fn started() -> Value {
        message(
            "MATCH_STARTED",
            &json!({ "MAP": "campgrounds", "FACTORY": "ca", "MATCH_GUID": "abc" }),
        )
    }

    fn report(aborted: bool) -> Value {
        message(
            "MATCH_REPORT",
            &json!({
                "ABORTED": aborted,
                "MAP": "campgrounds",
                "EXIT_MSG": "Roundlimit hit.",
                "TSCORE0": 3,
                "TSCORE1": 8
            }),
        )
    }

    #[test]
    fn a_match_starts_with_its_map_and_factory() {
        let reader = MatchReader::default();

        let Some(MatchEvent::Start(start)) = reader.read(&started()) else {
            panic!("the message should start a match");
        };

        assert_eq!(
            (start.map.as_str(), start.factory.as_str()),
            ("campgrounds", "ca")
        );
        assert_eq!(
            serde_json::from_str::<Value>(&start.json).ok(),
            Some(started()["DATA"].clone())
        );
    }

    #[rstest]
    #[case(json!({ "ROUND": 10, "TEAM_WON": "RED" }), 10, Some(Team::Red))]
    #[case(json!({ "ROUND": 3, "TEAM_WON": "blue" }), 3, Some(Team::Blue))]
    #[case(json!({ "ROUND": 4, "TEAM_WON": "DRAW" }), 4, None)]
    #[case(json!({ "TEAM_WON": "RED" }), 0, Some(Team::Red))]
    fn a_round_is_over_with_the_team_that_won(
        #[case] data: Value,
        #[case] round: i32,
        #[case] team_won: Option<Team>,
    ) {
        let event = MatchReader::default().read(&message("ROUND_OVER", &data));

        assert_eq!(
            event,
            Some(MatchEvent::RoundOver(RoundEnd {
                round,
                team_won,
                json: data.to_string()
            }))
        );
    }

    #[test]
    fn a_report_ends_the_match_that_started() {
        let reader = MatchReader::default();
        reader.read(&started());

        let event = reader.read(&report(true));

        assert_eq!(
            event,
            Some(MatchEvent::End(GameEnd {
                aborted: true,
                map: "campgrounds".to_owned(),
                exit_message: "Roundlimit hit.".to_owned(),
                json: report(true)["DATA"].to_string()
            }))
        );
    }

    #[test]
    fn a_report_without_a_started_match_ends_nothing() {
        let reader = MatchReader::default();

        assert_eq!(reader.read(&report(false)), None);
    }

    #[test]
    fn a_match_ends_only_once() {
        let reader = MatchReader::default();
        reader.read(&started());

        assert!(reader.read(&report(false)).is_some());
        assert_eq!(reader.read(&report(false)), None);
    }

    #[rstest]
    #[case("SPECTATOR", "BLUE", Some((Team::Spectator, Team::Blue)))]
    #[case("red", "Free", Some((Team::Red, Team::Free)))]
    #[case("RED", "RED", None)]
    #[case("RED", "SOMEWHERE", None)]
    fn a_player_switches_to_another_team(
        #[case] old_team: &str,
        #[case] new_team: &str,
        #[case] expected: Option<(Team, Team)>,
    ) {
        let data = json!({
            "KILLER": {
                "NAME": "Anna",
                "STEAM_ID": "76561198000000001",
                "OLD_TEAM": old_team,
                "TEAM": new_team
            }
        });

        let event = MatchReader::default().read(&message("PLAYER_SWITCHTEAM", &data));

        assert_eq!(
            event,
            expected.map(|(old_team, new_team)| MatchEvent::TeamSwitch(TeamSwitch {
                player: StatsPlayer {
                    steam_id: Some(76_561_198_000_000_001),
                    name: "Anna".to_owned()
                },
                old_team,
                new_team
            }))
        );
    }

    #[test]
    fn a_team_switch_without_a_player_name_tells_nothing() {
        let data = json!({ "KILLER": { "OLD_TEAM": "RED", "TEAM": "BLUE" } });

        assert_eq!(
            MatchReader::default().read(&message("PLAYER_SWITCHTEAM", &data)),
            None
        );
    }

    #[rstest]
    #[case(json!({ "TYPE": "PLAYER_MEDAL", "DATA": {} }))]
    #[case(json!({ "DATA": {} }))]
    #[case(json!({ "TYPE": 3 }))]
    fn other_messages_tell_nothing_about_a_match(#[case] stats: Value) {
        assert_eq!(MatchReader::default().read(&stats), None);
    }

    #[test]
    fn the_names_of_the_teams_are_read_in_any_case() {
        assert_eq!(team_named("spectator"), Some(Team::Spectator));
        assert_eq!(team_named("Draw"), None);
    }
}

//! The death of a player as the stats of the game report it.

use serde_json::Value;

/// A player as the stats of the game name them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StatsPlayer {
    /// The SteamID64, `None` for bots and for players without one.
    pub(crate) steam_id: Option<i64>,
    /// The name with its color codes.
    pub(crate) name: String,
}

impl StatsPlayer {
    pub(crate) fn from_value(value: &Value) -> Option<Self> {
        Some(Self {
            steam_id: value["STEAM_ID"]
                .as_str()
                .and_then(|steam_id| steam_id.parse::<i64>().ok())
                .filter(|&steam_id| steam_id > 0),
            name: value["NAME"].as_str()?.to_owned(),
        })
    }
}

/// How a player died.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeathKind {
    /// Another player killed them.
    Kill,
    /// A player of their own team killed them.
    TeamKill,
    /// They killed themselves.
    Suicide,
    /// The world killed them.
    World,
}

/// A player died.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlayerDeath {
    /// The player who died.
    pub(crate) victim: StatsPlayer,
    /// The player who killed them, `None` for a death by the world.
    pub(crate) killer: Option<StatsPlayer>,
    /// What killed them, as the stats name it, for example `ROCKET`.
    pub(crate) cause: String,
    /// How they died.
    pub(crate) kind: DeathKind,
    /// The data of the message as JSON text.
    pub(crate) json: String,
}

impl PlayerDeath {
    /// Reads a stats message; `None` if it is no `PLAYER_DEATH` or lacks the name of the victim.
    #[cfg(test)]
    pub(crate) fn from_message(message: &str) -> Option<Self> {
        Self::from_stats(&serde_json::from_str::<Value>(message).ok()?)
    }

    /// Reads a stats message that is parsed already, with the same rules as `from_message`.
    pub(crate) fn from_stats(stats: &Value) -> Option<Self> {
        if stats["TYPE"].as_str() != Some("PLAYER_DEATH") {
            return None;
        }

        let data = &stats["DATA"];
        let killer = StatsPlayer::from_value(&data["KILLER"]);
        let kind = if data["SUICIDE"].as_bool() == Some(true) {
            DeathKind::Suicide
        } else if data["TEAMKILL"].as_bool() == Some(true) {
            DeathKind::TeamKill
        } else if killer.is_none() {
            DeathKind::World
        } else {
            DeathKind::Kill
        };

        Some(Self {
            victim: StatsPlayer::from_value(&data["VICTIM"])?,
            killer,
            cause: data["MOD"].as_str().unwrap_or_default().to_owned(),
            kind,
            json: data.to_string(),
        })
    }
}

#[cfg(test)]
mod player_death_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{DeathKind, PlayerDeath, StatsPlayer};

    const KILL: &str = r#"{"DATA":{"KILLER":{"NAME":"^1Alice^7","STEAM_ID":"76561198000000001"},"MOD":"ROCKET","SUICIDE":false,"TEAMKILL":false,"VICTIM":{"NAME":"Bob","STEAM_ID":"0"},"WARMUP":false},"TYPE":"PLAYER_DEATH"}"#;

    #[test]
    fn a_parsed_message_reads_like_its_text() {
        let stats = serde_json::from_str(KILL).expect("the test data was no json");

        assert_eq!(
            PlayerDeath::from_stats(&stats),
            PlayerDeath::from_message(KILL)
        );
    }

    #[test]
    fn a_kill_names_both_players_and_the_cause() {
        let death = PlayerDeath::from_message(KILL).expect("the message should be a death");

        assert_eq!(
            death,
            PlayerDeath {
                victim: StatsPlayer {
                    steam_id: None,
                    name: "Bob".to_owned()
                },
                killer: Some(StatsPlayer {
                    steam_id: Some(76_561_198_000_000_001),
                    name: "^1Alice^7".to_owned()
                }),
                cause: "ROCKET".to_owned(),
                kind: DeathKind::Kill,
                json: death.json.clone(),
            }
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&death.json).ok(),
            serde_json::from_str::<serde_json::Value>(KILL)
                .ok()
                .map(|stats| stats["DATA"].clone())
        );
    }

    #[rstest]
    #[case(
        r#""KILLER":null,"MOD":"LAVA","SUICIDE":false,"TEAMKILL":false"#,
        DeathKind::World
    )]
    #[case(r#""MOD":"LAVA","SUICIDE":true"#, DeathKind::Suicide)]
    #[case(
        r#""KILLER":{"NAME":"Eve"},"MOD":"RAILGUN","SUICIDE":false,"TEAMKILL":true"#,
        DeathKind::TeamKill
    )]
    #[case(
        r#""KILLER":{"NAME":"Bob"},"MOD":"GRENADE_SPLASH","SUICIDE":true"#,
        DeathKind::Suicide
    )]
    fn the_kind_follows_the_flags_and_the_killer(#[case] fields: &str, #[case] kind: DeathKind) {
        let message =
            format!(r#"{{"DATA":{{{fields},"VICTIM":{{"NAME":"Bob"}}}},"TYPE":"PLAYER_DEATH"}}"#);

        let death = PlayerDeath::from_message(&message).expect("the message should be a death");

        assert_eq!(death.kind, kind);
    }

    #[rstest]
    #[case("not json")]
    #[case(r#"{"DATA":{},"TYPE":"PLAYER_DEATH"}"#)]
    #[case(r#"{"DATA":{"VICTIM":{"NAME":"Bob"}},"TYPE":"PLAYER_MEDAL"}"#)]
    #[case(r#"{"DATA":{"VICTIM":{"STEAM_ID":"1"}},"TYPE":"PLAYER_DEATH"}"#)]
    fn a_message_that_is_no_death_is_ignored(#[case] message: &str) {
        assert_eq!(PlayerDeath::from_message(message), None);
    }

    #[test]
    fn a_death_without_a_cause_has_an_empty_one() {
        let death = PlayerDeath::from_message(
            r#"{"DATA":{"VICTIM":{"NAME":"Bob"}},"TYPE":"PLAYER_DEATH"}"#,
        )
        .expect("the message should be a death");

        assert_eq!(death.cause, "");
        assert_eq!(death.kind, DeathKind::World);
    }
}

//! What is known about a recording without reading it: a `.json` file next to it.

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::findings::{Finding, Scope, Thresholds};

const EXTENSION: &str = "json";

/// The map and the start are required, so that other json files are not taken for sidecars.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sidecar {
    /// The map that was played.
    pub map: String,
    /// The factory of the game, like `ca`.
    #[serde(default)]
    pub factory: String,
    /// The short name like `ca`.
    #[serde(default)]
    pub gametype: String,
    /// The version of the format of the recording. Missing for recordings of 0.9.0 and for those
    /// described only after the fact; the header of the recording is authoritative.
    #[serde(default)]
    pub format: Option<u16>,
    /// Seconds since the Unix epoch, like all times here.
    pub started: u64,
    /// When the recording ended; missing while it runs and after a crash of the server.
    #[serde(default)]
    pub ended: Option<u64>,
    /// Whether a match was played, not only the warmup.
    #[serde(default)]
    pub match_played: bool,
    /// Everyone who was in the game, once for every stay.
    #[serde(default)]
    pub players: Vec<PlayerEntry>,
    /// Who asked to keep the recording.
    #[serde(default)]
    pub requests: Vec<Request>,
    /// The identifier the stats of the game give the match.
    #[serde(default)]
    pub match_guid: Option<String>,
    /// How the match ended.
    #[serde(default)]
    pub result: Option<MatchResult>,
    /// The latest standing of everyone the game reported on.
    #[serde(default)]
    pub scores: Vec<PlayerScore>,
    /// How the finished recording was looked through for moments worth a review; missing if it
    /// was not.
    #[serde(default)]
    pub review: Option<Review>,
    /// What the review found, see [`crate::findings`].
    #[serde(default)]
    pub findings: Vec<FindingEntry>,
}

/// The thresholds and the scope a review used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    /// Whether the warmup was looked at, not only the match.
    pub warmup: bool,
    /// See [`Thresholds::afk`].
    pub afk_seconds: u64,
    /// See [`Thresholds::team_damage`].
    pub team_damage: u32,
    /// See [`Thresholds::gap`].
    pub gap_milliseconds: u64,
    /// See [`Thresholds::gaps`].
    pub gaps: u32,
    /// See [`Thresholds::rail_first_command_hits`].
    pub rail_first_command_hits: u32,
    /// See [`Thresholds::rail_first_command_percent`].
    pub rail_first_command_percent: u32,
    /// See [`Thresholds::tracking_frames`].
    #[serde(default = "default_tracking_frames")]
    pub tracking_frames: u32,
    /// See [`Thresholds::tracking_percent`].
    #[serde(default = "default_tracking_percent")]
    pub tracking_percent: u32,
    /// See [`Thresholds::tracking_factor`].
    #[serde(default = "default_tracking_factor")]
    pub tracking_factor: u32,
}

fn default_tracking_frames() -> u32 {
    Thresholds::default().tracking_frames
}

fn default_tracking_percent() -> u32 {
    Thresholds::default().tracking_percent
}

fn default_tracking_factor() -> u32 {
    Thresholds::default().tracking_factor
}

impl Review {
    /// Notes how a recording was looked through.
    #[must_use]
    pub fn new(thresholds: &Thresholds, scope: Scope) -> Self {
        Self {
            warmup: scope == Scope::MatchAndWarmup,
            afk_seconds: thresholds.afk.as_secs(),
            team_damage: thresholds.team_damage,
            gap_milliseconds: u64::try_from(thresholds.gap.as_millis()).unwrap_or(u64::MAX),
            gaps: thresholds.gaps,
            rail_first_command_hits: thresholds.rail_first_command_hits,
            rail_first_command_percent: thresholds.rail_first_command_percent,
            tracking_frames: thresholds.tracking_frames,
            tracking_percent: thresholds.tracking_percent,
            tracking_factor: thresholds.tracking_factor,
        }
    }
}

/// A finding of a review, as a hint for the admins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingEntry {
    /// The kind, like `afk`, see [`FindingKind::name`](crate::findings::FindingKind::name).
    pub kind: String,
    /// Whether it hints at a broken rule, see [`FindingKind::is_suspicion`](crate::findings::FindingKind::is_suspicion).
    pub suspicious: bool,
    /// The SteamID of the player; the game tells none for bots.
    pub steam_id: Option<u64>,
    /// The name of the player without color codes.
    pub name: String,
    /// The client number.
    pub client_id: u8,
    /// What was measured, like `no input, longest 16 s`.
    pub text: String,
    /// The moments to look at, in milliseconds since the begin of the recording.
    pub moments: Vec<u64>,
}

impl From<&Finding> for FindingEntry {
    fn from(finding: &Finding) -> Self {
        Self {
            kind: finding.kind.name().into(),
            suspicious: finding.kind.is_suspicion(),
            steam_id: finding.stay.steam_id,
            name: finding.stay.name.clone().unwrap_or_default(),
            client_id: finding.stay.client,
            text: finding.kind.to_string(),
            moments: finding
                .moments
                .iter()
                .map(|moment| u64::try_from(moment.as_millis()).unwrap_or(u64::MAX))
                .collect(),
        }
    }
}

/// Who asked to keep a recording.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestSource {
    /// A player, an admin or a plugin.
    #[default]
    Manual,
    /// The review of the finished recording, because a finding is suspicious.
    Auto,
}

/// How the match ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchResult {
    /// Whether the match was aborted.
    pub aborted: bool,
    /// The score of the red team.
    pub red_score: i32,
    /// The score of the blue team.
    pub blue_score: i32,
}

/// What the game reported about a player at the end of the match or when leaving it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerScore {
    /// The SteamID of the player.
    pub steam_id: u64,
    /// The name with color codes.
    pub name: String,
    /// `free`, `red`, `blue` or `spectator`.
    pub team: String,
    /// The score of the player.
    pub score: i32,
}

/// Someone who was in the game during the recording.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerEntry {
    /// Made up by the engine for bots.
    pub steam_id: u64,
    /// The latest name with color codes.
    pub name: String,
    /// The client number.
    pub client_id: u8,
}

impl PlayerEntry {
    fn is_same_stay(&self, other: &Self) -> bool {
        self.client_id == other.client_id && self.steam_id == other.steam_id
    }
}

/// The wish to keep a recording.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    /// The SteamID of who asked, if a player did.
    #[serde(default)]
    pub requested_by: Option<u64>,
    /// Why it should be kept; may be empty.
    #[serde(default)]
    pub reason: String,
    /// When it was asked for.
    pub time: u64,
    /// Whether someone asked or the review; missing in sidecars written before reviews existed.
    #[serde(default)]
    pub source: RequestSource,
}

impl Request {
    /// Whether this replaces an earlier request: everyone asks only once for a recording.
    #[must_use]
    pub fn replaces(&self, earlier: &Self) -> bool {
        self.requested_by == earlier.requested_by && self.source == earlier.source
    }
}

impl Sidecar {
    /// Adds new players and renames known ones, returning whether anything changed.
    pub fn add_players(&mut self, seen: impl IntoIterator<Item = PlayerEntry>) -> bool {
        seen.into_iter().fold(false, |changed, player| {
            match self
                .players
                .iter_mut()
                .find(|known| known.is_same_stay(&player))
            {
                Some(known) if *known == player => changed,
                Some(known) => {
                    *known = player;
                    true
                }
                None => {
                    self.players.push(player);
                    true
                }
            }
        })
    }

    /// Returns whether this was news.
    pub fn note_match(&mut self) -> bool {
        !core::mem::replace(&mut self.match_played, true)
    }

    /// Adds a request to keep the recording, replacing an earlier one of the same requester.
    pub fn add_request(&mut self, request: Request) {
        self.requests.retain(|earlier| !request.replaces(earlier));
        self.requests.push(request);
    }

    /// Whether someone asked to keep the recording.
    #[must_use]
    pub fn is_requested(&self) -> bool {
        !self.requests.is_empty()
    }

    /// Takes the match, its result and the scores from a stats message of the game, returning
    /// whether anything changed. What happens in the warmup is not part of the match.
    pub fn note_stats(&mut self, message: &str) -> bool {
        let Ok(message) = serde_json::from_str::<Value>(message) else {
            return false;
        };
        let (kind, data) = (message["TYPE"].as_str(), &message["DATA"]);
        if data["WARMUP"].as_bool() == Some(true) {
            return false;
        }
        let Some(guid) = data["MATCH_GUID"].as_str().filter(|guid| !guid.is_empty()) else {
            return false;
        };
        let mut changed = false;
        if kind == Some("MATCH_STARTED") || self.match_guid.is_none() {
            changed = self.begin_match(guid);
        }
        if self.match_guid.as_deref() != Some(guid) {
            return changed;
        }
        match kind {
            Some("MATCH_REPORT") => self.note_result(data) || changed,
            Some("PLAYER_STATS") => self.note_score(data) || changed,
            _ => changed,
        }
    }

    fn begin_match(&mut self, guid: &str) -> bool {
        if self.match_guid.as_deref() == Some(guid) {
            return false;
        }
        self.match_guid = Some(guid.into());
        self.result = None;
        self.scores.clear();
        true
    }

    fn note_result(&mut self, data: &Value) -> bool {
        let result = MatchResult {
            aborted: data["ABORTED"].as_bool().unwrap_or_default(),
            red_score: number(&data["TSCORE0"]),
            blue_score: number(&data["TSCORE1"]),
        };
        self.result.replace(result) != Some(result)
    }

    fn note_score(&mut self, data: &Value) -> bool {
        let score = PlayerScore {
            steam_id: data["STEAM_ID"]
                .as_str()
                .and_then(|steam_id| steam_id.parse().ok())
                .unwrap_or_default(),
            name: data["NAME"].as_str().unwrap_or_default().into(),
            team: team_name(number(&data["TEAM"])).into(),
            score: number(&data["SCORE"]),
        };
        match self
            .scores
            .iter_mut()
            .find(|known| known.steam_id == score.steam_id && known.name == score.name)
        {
            Some(known) if *known == score => false,
            Some(known) => {
                *known = score;
                true
            }
            None => {
                self.scores.push(score);
                true
            }
        }
    }
}

fn number(value: &Value) -> i32 {
    value
        .as_i64()
        .and_then(|number| i32::try_from(number).ok())
        .unwrap_or_default()
}

fn team_name(team: i32) -> &'static str {
    match team {
        1 => "red",
        2 => "blue",
        3 => "spectator",
        _ => "free",
    }
}

/// Where the sidecar of a recording is.
#[must_use]
pub fn path_of(recording: &Path) -> PathBuf {
    recording.with_extension(EXTENSION)
}

/// Reads the content of a sidecar.
pub fn parse(content: &[u8]) -> io::Result<Sidecar> {
    serde_json::from_slice(content).map_err(|error| invalid_data(&error))
}

/// `None` if the recording has no sidecar.
pub fn read(recording: &Path) -> io::Result<Option<Sidecar>> {
    match fs::read(path_of(recording)) {
        Ok(content) => parse(&content).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Replaces the sidecar as a whole, so that readers never see half of it.
pub fn write(recording: &Path, sidecar: &Sidecar) -> io::Result<()> {
    let path = path_of(recording);
    let unfinished = path.with_extension("json.tmp");
    let content = serde_json::to_vec_pretty(sidecar).map_err(|error| invalid_data(&error))?;
    fs::write(&unfinished, content)?;
    fs::rename(unfinished, path)
}

// Without its `std` feature the error of serde_json does not convert into `io::Error`.
fn invalid_data(error: &serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

#[cfg(test)]
mod sidecar_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;
    use crate::findings::FindingKind;

    fn player(steam_id: u64, name: &str, client_id: u8) -> PlayerEntry {
        PlayerEntry {
            steam_id,
            name: name.into(),
            client_id,
        }
    }

    #[test]
    fn players_are_listed_once_per_stay_with_their_latest_name() {
        let mut sidecar = Sidecar::default();

        assert!(sidecar.add_players([player(7, "First", 0), player(8, "Second", 1)]));
        assert!(!sidecar.add_players([player(7, "First", 0), player(8, "Second", 1)]));
        assert!(sidecar.add_players([player(7, "Renamed", 0), player(9, "Third", 1)]));
        assert!(sidecar.add_players([player(7, "Renamed", 3)]));

        assert_eq!(
            sidecar.players,
            [
                player(7, "Renamed", 0),
                player(8, "Second", 1),
                player(9, "Third", 1),
                player(7, "Renamed", 3),
            ]
        );
    }

    #[test]
    fn a_match_is_noted_once() {
        let mut sidecar = Sidecar::default();

        assert!(sidecar.note_match());
        assert!(!sidecar.note_match());
        assert!(sidecar.match_played);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn what_is_written_next_to_a_recording_is_read_again() {
        let directory = tempfile::tempdir().expect("a directory");
        let recording = directory.path().join("20260101_100000_aerowalk.dm_sqx");
        let sidecar = Sidecar {
            map: "aerowalk".into(),
            factory: "duel".into(),
            started: 10,
            ended: Some(20),
            match_played: true,
            players: vec![player(76_561_198_000_000_001, "^1Red", 2)],
            requests: vec![Request {
                requested_by: None,
                reason: "check".into(),
                time: 15,
                source: RequestSource::Auto,
            }],
            gametype: "duel".into(),
            format: Some(2),
            match_guid: Some("guid".into()),
            result: Some(MatchResult {
                aborted: false,
                red_score: 3,
                blue_score: 1,
            }),
            scores: vec![PlayerScore {
                steam_id: 76_561_198_000_000_001,
                name: "^1Red".into(),
                team: "red".into(),
                score: 12,
            }],
            review: Some(Review::new(&Thresholds::default(), Scope::Match)),
            findings: vec![FindingEntry {
                kind: "afk".into(),
                suspicious: false,
                steam_id: Some(76_561_198_000_000_001),
                name: "Red".into(),
                client_id: 2,
                text: "no input, longest 16 s".into(),
                moments: vec![61_000],
            }],
        };

        assert_eq!(read(&recording).expect("readable"), None);
        write(&recording, &sidecar).expect("written");

        assert_eq!(read(&recording).expect("readable"), Some(sidecar));
        assert_eq!(fs::read_dir(directory.path()).expect("readable").count(), 1);
    }

    fn stats(kind: &str, data: &str) -> String {
        format!(r#"{{"DATA":{{{data}}},"TYPE":"{kind}"}}"#)
    }

    #[test]
    fn a_sidecar_before_reviews_has_none_and_manual_requests() {
        let sidecar: Sidecar = serde_json::from_str(
            r#"{"map":"campgrounds","started":1,"requests":[{"requested_by":7,"reason":"","time":2}]}"#,
        )
        .expect("a sidecar");

        assert_eq!(sidecar.review, None);
        assert!(sidecar.findings.is_empty());
        assert_eq!(sidecar.requests[0].source, RequestSource::Manual);
    }

    fn request(requested_by: Option<u64>, source: RequestSource) -> Request {
        Request {
            requested_by,
            reason: String::new(),
            time: 1,
            source,
        }
    }

    #[rstest]
    #[case::same_player(Some(7), RequestSource::Manual, Some(7), RequestSource::Manual, true)]
    #[case::other_player(Some(8), RequestSource::Manual, Some(7), RequestSource::Manual, false)]
    #[case::review_again(None, RequestSource::Auto, None, RequestSource::Auto, true)]
    #[case::plugin_after_review(None, RequestSource::Auto, None, RequestSource::Manual, false)]
    fn a_request_replaces_only_the_one_of_the_same_requester(
        #[case] earlier_by: Option<u64>,
        #[case] earlier_source: RequestSource,
        #[case] later_by: Option<u64>,
        #[case] later_source: RequestSource,
        #[case] replaced: bool,
    ) {
        let (earlier, later) = (
            request(earlier_by, earlier_source),
            request(later_by, later_source),
        );

        assert_eq!(later.replaces(&earlier), replaced);
    }

    #[test]
    fn a_finding_is_noted_with_its_player_text_and_moments() {
        let finding = Finding {
            stay: crate::Stay {
                client: 4,
                number: 1,
                name: Some("Bot".into()),
                steam_id: None,
            },
            kind: FindingKind::RailFirstCommand { first: 7, hits: 9 },
            moments: vec![core::time::Duration::from_millis(1500)],
        };

        assert_eq!(
            FindingEntry::from(&finding),
            FindingEntry {
                kind: "rail_first_command".into(),
                suspicious: true,
                steam_id: None,
                name: "Bot".into(),
                client_id: 4,
                text: "7 of 9 railgun hits in the first command on the target".into(),
                moments: vec![1500],
            }
        );
    }

    #[test]
    fn a_sidecar_of_0_9_0_names_no_format() {
        let sidecar: Sidecar =
            serde_json::from_str(r#"{"map":"campgrounds","started":1767297600}"#)
                .expect("a sidecar");

        assert_eq!(sidecar.format, None);
    }

    #[test]
    fn the_stats_of_a_match_describe_it() {
        let mut sidecar = Sidecar::default();
        let messages = [
            stats("MATCH_STARTED", r#""MATCH_GUID":"first""#),
            stats(
                "MATCH_REPORT",
                r#""MATCH_GUID":"first","ABORTED":false,"TSCORE0":3,"TSCORE1":1"#,
            ),
            stats(
                "PLAYER_STATS",
                r#""MATCH_GUID":"first","WARMUP":false,"STEAM_ID":"7","NAME":"Red","TEAM":1,"SCORE":4"#,
            ),
            stats(
                "PLAYER_STATS",
                r#""MATCH_GUID":"first","WARMUP":false,"STEAM_ID":"7","NAME":"Red","TEAM":1,"SCORE":9"#,
            ),
        ];

        assert!(messages.iter().all(|message| sidecar.note_stats(message)));
        assert!(!sidecar.note_stats(&messages[3]));

        assert_eq!(sidecar.match_guid.as_deref(), Some("first"));
        assert_eq!(
            sidecar.result,
            Some(MatchResult {
                aborted: false,
                red_score: 3,
                blue_score: 1,
            })
        );
        assert_eq!(
            sidecar.scores,
            [PlayerScore {
                steam_id: 7,
                name: "Red".into(),
                team: "red".into(),
                score: 9,
            }]
        );
    }

    #[test]
    fn the_next_match_replaces_the_one_before() {
        let mut sidecar = Sidecar::default();
        sidecar.note_stats(&stats(
            "MATCH_REPORT",
            r#""MATCH_GUID":"first","ABORTED":true"#,
        ));

        assert!(sidecar.note_stats(&stats("MATCH_STARTED", r#""MATCH_GUID":"second""#)));

        assert_eq!(sidecar.match_guid.as_deref(), Some("second"));
        assert_eq!(sidecar.result, None);
    }

    #[rstest]
    #[case::warmup(stats("PLAYER_STATS", r#""MATCH_GUID":"other","WARMUP":true"#))]
    #[case::without_guid(stats("ROUND_OVER", r#""ROUND":1"#))]
    #[case::broken("{".into())]
    fn other_stats_change_nothing(#[case] message: String) {
        let mut sidecar = Sidecar::default();

        assert!(!sidecar.note_stats(&message));
        assert_eq!(sidecar, Sidecar::default());
    }

    #[rstest]
    #[case::other_json("{\"name\": \"notes\"}")]
    #[case::broken("{")]
    #[cfg_attr(
        miri,
        ignore = "reads and writes files, which Miri's isolation forbids"
    )]
    fn other_content_is_no_sidecar(#[case] content: &str) {
        let directory = tempfile::tempdir().expect("a directory");
        let recording = directory.path().join("20260101_100000_aerowalk.dm_sqx");
        fs::write(path_of(&recording), content).expect("written");

        assert!(read(&recording).is_err());
    }
}

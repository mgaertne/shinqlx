//! The recordings of the matches (`.dm_sqx`) as the plugins see them.

use core::str::FromStr;

const FIELD: char = '\t';
const ITEM: char = '\u{1f}';

/// What the recorder of the server is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DemoState {
    /// The server cannot record demos, because it was built without the feature or is not there.
    Unavailable,
    /// Recording is switched off with the cvar `qlx_demoRecord`.
    Disabled,
    /// The recorder waits for something to record.
    Waiting,
    /// A recording runs.
    Recording,
    /// The recording is paused because the disk is full.
    DiskFull,
}

impl DemoState {
    fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Disabled => "disabled",
            Self::Waiting => "waiting",
            Self::Recording => "recording",
            Self::DiskFull => "disk_full",
        }
    }
}

impl FromStr for DemoState {
    type Err = ();

    fn from_str(code: &str) -> Result<Self, ()> {
        match code {
            "unavailable" => Ok(Self::Unavailable),
            "disabled" => Ok(Self::Disabled),
            "waiting" => Ok(Self::Waiting),
            "recording" => Ok(Self::Recording),
            "disk_full" => Ok(Self::DiskFull),
            _ => Err(()),
        }
    }
}

/// A request to keep a recording.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DemoRequest {
    /// Why the recording was requested, without control characters.
    pub reason: String,
    /// Whether the review of the server asked, not a player or a plugin.
    pub automatic: bool,
}

impl DemoRequest {
    /// A request that a player or a plugin made.
    #[must_use]
    pub fn manual(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            automatic: false,
        }
    }

    /// A request that the review of the server made.
    #[must_use]
    pub fn automatic(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            automatic: true,
        }
    }
}

/// A recording of the matches.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordedDemo {
    /// The file name without `.dm_sqx`, which identifies the recording.
    pub name: String,
    /// The size of the file in bytes.
    pub size: u64,
    /// Whether a match was played during the recording, not only the warmup.
    pub match_played: bool,
    /// How many people were in the game, spectators included.
    pub players: usize,
    /// The requests to keep the recording.
    pub requests: Vec<DemoRequest>,
}

impl RecordedDemo {
    /// A recording without a match, without players and without requests.
    #[must_use]
    pub fn new(name: impl Into<String>, size: u64) -> Self {
        Self {
            name: name.into(),
            size,
            match_played: false,
            players: 0,
            requests: Vec::new(),
        }
    }

    /// The recording with the information whether a match was played.
    #[must_use]
    pub fn with_match_played(mut self, match_played: bool) -> Self {
        self.match_played = match_played;
        self
    }

    /// The recording with the number of people in the game.
    #[must_use]
    pub fn with_players(mut self, players: usize) -> Self {
        self.players = players;
        self
    }

    /// The recording with a request to keep it.
    #[must_use]
    pub fn with_request(mut self, request: DemoRequest) -> Self {
        self.requests.push(request);
        self
    }
}

/// The state of the recorder and the recording that runs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DemoStatus {
    /// What the recorder is doing.
    pub state: DemoState,
    /// The running recording, if there is one.
    pub current: Option<RecordedDemo>,
}

impl DemoStatus {
    /// The status of a server that cannot record demos.
    #[must_use]
    pub fn unavailable() -> Self {
        Self::new(DemoState::Unavailable, None)
    }

    /// The status with a state and the running recording.
    #[must_use]
    pub fn new(state: DemoState, current: Option<RecordedDemo>) -> Self {
        Self { state, current }
    }
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

pub(crate) fn encode_demo(demo: &RecordedDemo) -> String {
    let requests = demo
        .requests
        .iter()
        .map(|request| {
            let source = if request.automatic { 'a' } else { 'm' };
            format!("{source}{}", clean(&request.reason))
        })
        .collect::<Vec<_>>()
        .join(&ITEM.to_string());
    format!(
        "{}{FIELD}{}{FIELD}{}{FIELD}{}{FIELD}{requests}",
        clean(&demo.name),
        demo.size,
        u8::from(demo.match_played),
        demo.players
    )
}

pub(crate) fn decode_demo(line: &str) -> Option<RecordedDemo> {
    let mut fields = line.splitn(5, FIELD);
    let name = fields.next()?.to_owned();
    let size = fields.next()?.parse().ok()?;
    let match_played = fields.next()? == "1";
    let players = fields.next()?.parse().ok()?;
    let requests = fields
        .next()?
        .split(ITEM)
        .filter(|item| !item.is_empty())
        .map(|item| {
            let (source, reason) = item.split_at(1);
            DemoRequest {
                reason: reason.to_owned(),
                automatic: source == "a",
            }
        })
        .collect();
    Some(RecordedDemo {
        name,
        size,
        match_played,
        players,
        requests,
    })
}

pub(crate) fn encode_demos(demos: &[RecordedDemo]) -> String {
    demos.iter().map(encode_demo).collect::<Vec<_>>().join("\n")
}

pub(crate) fn decode_demos(text: &str) -> Vec<RecordedDemo> {
    text.lines().filter_map(decode_demo).collect()
}

pub(crate) fn encode_status(status: &DemoStatus) -> String {
    let current = status.current.as_ref().map(encode_demo).unwrap_or_default();
    format!("{}\n{current}", status.state.code())
}

pub(crate) fn decode_status(text: &str) -> Option<DemoStatus> {
    let (state, current) = text.split_once('\n')?;
    Some(DemoStatus {
        state: state.parse().ok()?,
        current: decode_demo(current),
    })
}

#[cfg(test)]
mod demos_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        DemoRequest, DemoState, DemoStatus, RecordedDemo, decode_demo, decode_demos, decode_status,
        encode_demo, encode_demos, encode_status,
    };

    fn sample() -> RecordedDemo {
        RecordedDemo::new("20260101_100000_aerowalk", 5_242_880)
            .with_match_played(true)
            .with_players(8)
            .with_request(DemoRequest::automatic("afk, 16 s"))
            .with_request(DemoRequest::manual("nice rail"))
    }

    #[test]
    fn a_recording_survives_the_text() {
        assert_eq!(decode_demo(&encode_demo(&sample())), Some(sample()));
    }

    #[test]
    fn a_recording_without_requests_survives_the_text() {
        let demo = RecordedDemo::new("a", 0);

        assert_eq!(decode_demo(&encode_demo(&demo)), Some(demo));
    }

    #[test]
    fn control_characters_in_a_reason_become_blanks() {
        let demo = RecordedDemo::new("a", 1)
            .with_request(DemoRequest::manual("one\ttwo\nthree\u{1f}four"));

        let decoded = decode_demo(&encode_demo(&demo)).expect("a recording");

        assert_eq!(
            decoded.requests,
            [DemoRequest::manual("one two three four")]
        );
    }

    #[rstest]
    #[case("")]
    #[case("name")]
    #[case("name\tmany\t1\t2\t")]
    #[case("name\t5\t1\tsome\t")]
    fn a_line_that_is_no_recording_is_left_out(#[case] line: &str) {
        assert_eq!(decode_demo(line), None);
        assert_eq!(decode_demos(line), Vec::new());
    }

    #[test]
    fn a_list_keeps_the_order() {
        let demos = vec![
            RecordedDemo::new("one", 1),
            sample(),
            RecordedDemo::new("three", 3),
        ];

        assert_eq!(decode_demos(&encode_demos(&demos)), demos);
        assert_eq!(decode_demos(&encode_demos(&[])), Vec::new());
    }

    #[rstest]
    #[case(DemoStatus::unavailable())]
    #[case(DemoStatus::new(DemoState::Disabled, None))]
    #[case(DemoStatus::new(DemoState::Waiting, None))]
    #[case(DemoStatus::new(DemoState::Recording, Some(sample())))]
    #[case(DemoStatus::new(DemoState::DiskFull, Some(sample())))]
    fn a_status_survives_the_text(#[case] status: DemoStatus) {
        assert_eq!(decode_status(&encode_status(&status)), Some(status));
    }

    #[test]
    fn a_status_with_an_unknown_state_is_left_out() {
        assert_eq!(decode_status("flying\n"), None);
        assert_eq!(decode_status("recording"), None);
    }
}

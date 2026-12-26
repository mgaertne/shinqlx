//! Tells what raw commands, configstrings and new games mean for the game.
//!
//! The engine only passes on commands and configstrings. A vote, a change of the team or the start
//! of a round is something the hub reads out of them for its Rust subscribers, with the same rules
//! that the Python handlers apply for the Python plugins.

use alloc::sync::Arc;
use core::sync::atomic::{AtomicI32, Ordering};

use log::{debug, warn};

use super::game_events::{Team, TeamChoice, VoteResult};

/// The configstring with the serverinfo cvars.
pub(crate) const CS_SERVERINFO: u32 = 0;
/// The configstring with the running vote, empty without one.
pub(crate) const CS_VOTE_STRING: u32 = 9;
/// The configstring with the votes for the running vote.
pub(crate) const CS_VOTE_YES: u32 = 10;
/// The configstring with the votes against the running vote.
pub(crate) const CS_VOTE_NO: u32 = 11;
/// The configstring with the state of the round.
pub(crate) const CS_ROUND_STATUS: u32 = 661;

const NO_CALLER: i32 = -1;

/// The changes of the state of the game that the server is known to make.
const KNOWN_STATE_CHANGES: [(&str, &str); 5] = [
    ("PRE_GAME", "IN_PROGRESS"),
    ("PRE_GAME", "COUNT_DOWN"),
    ("COUNT_DOWN", "IN_PROGRESS"),
    ("IN_PROGRESS", "PRE_GAME"),
    ("COUNT_DOWN", "PRE_GAME"),
];

/// What the derivation reads from the game.
pub(crate) trait GameState: Send + Sync {
    /// The team of the player, `None` if there is no such player.
    fn team(&self, client_id: i32) -> Option<Team>;

    /// The userinfo of the client as the server has it, `None` if there is no such client.
    fn user_info(&self, client_id: i32) -> Option<String>;

    /// The current value of the configstring, before the change that is on its way.
    fn configstring(&self, index: u32) -> Option<String>;

    /// The value of the cvar, `None` if there is no such cvar.
    fn cvar(&self, name: &str) -> Option<String>;
}

/// An event that the hub reads out of a command, a configstring or a new game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Derived {
    VoteCalled {
        client_id: i32,
        vote: String,
        args: String,
    },
    Vote {
        client_id: i32,
        yes: bool,
    },
    TeamSwitchAttempt {
        client_id: i32,
        current: Team,
        target: TeamChoice,
    },
    Userinfo {
        client_id: i32,
        /// What is new or differs.
        changed: Vec<(String, String)>,
        /// Everything the new userinfo says.
        all: Vec<(String, String)>,
    },
    VoteStarted {
        caller: Option<i32>,
        vote: String,
        args: String,
    },
    VoteEnded(VoteResult),
    GameCountdown,
    RoundCountdown {
        round: i32,
    },
    RoundStart {
        round: i32,
    },
    Map {
        mapname: String,
        factory: String,
    },
}

/// Reads the events out of what the game does, and remembers what it needs from one step for the
/// next.
pub(crate) struct Deriver {
    state: Option<Arc<dyn GameState>>,
    vote_caller: AtomicI32,
    /// The number of the round in Attack and Defend, which counts its turns in its own way.
    attack_defend_round: AtomicI32,
}

impl Default for Deriver {
    fn default() -> Self {
        Self {
            state: None,
            vote_caller: AtomicI32::new(NO_CALLER),
            attack_defend_round: AtomicI32::new(0),
        }
    }
}

impl Deriver {
    /// A deriver that reads from `state`. Without one, the derivation that needs the state stays
    /// quiet.
    pub(crate) fn new(state: Arc<dyn GameState>) -> Self {
        Self {
            state: Some(state),
            ..Self::default()
        }
    }

    /// What a command of a client means. `command` is the command after the plugins had their say.
    pub(crate) fn on_client_command(&self, client_id: i32, command: &str) -> Option<Derived> {
        let (verb, rest) = command.split_once(' ')?;
        let rest = rest.trim_start_matches(' ');
        if verb.eq_ignore_ascii_case("cv") || verb.eq_ignore_ascii_case("callvote") {
            self.vote_call(client_id, rest)
        } else if verb.eq_ignore_ascii_case("vote") {
            self.vote(client_id, rest)
        } else if verb.eq_ignore_ascii_case("team") {
            self.team_switch(client_id, rest)
        } else if verb == "userinfo" {
            self.userinfo(client_id, rest)
        } else {
            None
        }
    }

    /// What a command of the server means.
    pub(crate) fn on_server_command(&self, command: &str) -> Option<Derived> {
        let result = command
            .strip_prefix("print \"Vote ")?
            .strip_suffix(".\n\"")?;
        let passed = match result {
            "passed" => true,
            "failed" => false,
            _ => return None,
        };
        let state = self.state.as_ref()?;
        vote_result(|index| state.configstring(index), passed).map(Derived::VoteEnded)
    }

    /// What the change of a configstring means. The game has not stored `value` yet.
    pub(crate) fn on_configstring(&self, index: u32, value: &str) -> Option<Derived> {
        match index {
            CS_VOTE_STRING if !value.is_empty() => Some(self.vote_started(value)),
            CS_SERVERINFO => self.game_state_change(value),
            CS_ROUND_STATUS => self.round_status(value),
            _ => None,
        }
    }

    /// What a new game means. A restart of the map loads no map.
    pub(crate) fn on_new_game(&self, restart: bool) -> Option<Derived> {
        if restart {
            return None;
        }
        let state = self.state.as_ref()?;
        Some(Derived::Map {
            mapname: state.cvar("mapname").unwrap_or_default(),
            factory: state.cvar("g_factory").unwrap_or_default(),
        })
    }

    fn vote_running(&self) -> bool {
        self.state
            .as_ref()
            .and_then(|state| state.configstring(CS_VOTE_STRING))
            .is_some_and(|vote| !vote.is_empty())
    }

    fn vote_call(&self, client_id: i32, rest: &str) -> Option<Derived> {
        let (vote, args) = rest
            .trim_end()
            .split_once(' ')
            .unwrap_or((rest.trim_end(), ""));
        if vote.is_empty() || self.state.is_none() || self.vote_running() {
            return None;
        }
        self.vote_caller.store(client_id, Ordering::Release);
        let args = args.trim_start_matches(' ');
        let args = args.strip_prefix('"').unwrap_or(args);
        let args = args.strip_suffix('"').unwrap_or(args);
        Some(Derived::VoteCalled {
            client_id,
            vote: vote.to_owned(),
            args: args.to_owned(),
        })
    }

    fn vote(&self, client_id: i32, rest: &str) -> Option<Derived> {
        if !self.vote_running() {
            return None;
        }
        let yes = match rest.chars().next()? {
            'y' | 'Y' | '1' => true,
            'n' | 'N' | '2' => false,
            _ => return None,
        };
        Some(Derived::Vote { client_id, yes })
    }

    fn team_switch(&self, client_id: i32, rest: &str) -> Option<Derived> {
        let current = self.state.as_ref()?.team(client_id)?;
        let target = match rest.chars().next()?.to_ascii_lowercase() {
            'f' => TeamChoice::Team(Team::Free),
            'r' => TeamChoice::Team(Team::Red),
            'b' => TeamChoice::Team(Team::Blue),
            's' => TeamChoice::Team(Team::Spectator),
            'a' => TeamChoice::Any,
            _ => return None,
        };
        if target == TeamChoice::Team(current) {
            return None;
        }
        Some(Derived::TeamSwitchAttempt {
            client_id,
            current,
            target,
        })
    }

    fn userinfo(&self, client_id: i32, rest: &str) -> Option<Derived> {
        let new_info = rest.strip_prefix('"')?.strip_suffix('"')?;
        let old_info = self.state.as_ref()?.user_info(client_id)?;
        let old_pairs = parse_pairs(&old_info);
        let all = parse_pairs(new_info);
        let changed = all
            .iter()
            .filter(|(key, value)| {
                old_pairs
                    .iter()
                    .find(|(old_key, _)| old_key == key)
                    .is_none_or(|(_, old_value)| old_value != value)
            })
            .cloned()
            .collect::<Vec<_>>();
        (!changed.is_empty()).then_some(Derived::Userinfo {
            client_id,
            changed,
            all,
        })
    }

    fn vote_started(&self, vote_string: &str) -> Derived {
        let (vote, args) = split_vote(vote_string);
        let caller = self.vote_caller.swap(NO_CALLER, Ordering::AcqRel);
        Derived::VoteStarted {
            caller: (caller != NO_CALLER).then_some(caller),
            vote: vote.to_owned(),
            args: args.to_owned(),
        }
    }

    fn game_state_change(&self, new_serverinfo: &str) -> Option<Derived> {
        let old_serverinfo = self.state.as_ref()?.configstring(CS_SERVERINFO)?;
        if old_serverinfo.is_empty() {
            return None;
        }
        let old_state = value_of(&parse_pairs(&old_serverinfo), "g_gameState")?;
        let new_state = value_of(&parse_pairs(new_serverinfo), "g_gameState")?;
        let states = (old_state.as_str(), new_state.as_str());
        if states == ("PRE_GAME", "COUNT_DOWN") {
            self.attack_defend_round.store(1, Ordering::Release);
            return Some(Derived::GameCountdown);
        }
        if states.0 != states.1 && !KNOWN_STATE_CHANGES.contains(&states) {
            warn!(target: "shinqlx", "UNKNOWN GAME STATES: {old_state} - {new_state}");
        }
        None
    }

    fn round_status(&self, value: &str) -> Option<Derived> {
        let pairs = parse_pairs(value);
        let number = |key: &str| value_of(&pairs, key)?.parse::<i32>().ok();
        let has = |key: &str| pairs.iter().any(|(name, _)| name == key);

        let round = if has("turn") {
            if number("state")? == 0 {
                return None;
            }
            if has("round") {
                let round = number("round")? * 2 + 1 + number("turn")?;
                self.attack_defend_round.store(round, Ordering::Release);
                round
            } else {
                self.attack_defend_round.load(Ordering::Acquire)
            }
        } else if pairs.is_empty() {
            return None;
        } else {
            number("round")?
        };
        if round == 0 {
            return None;
        }
        Some(if has("time") {
            Derived::RoundCountdown { round }
        } else {
            Derived::RoundStart { round }
        })
    }
}

/// What a vote string like `map campgrounds ca` is about and its arguments. One quote around the
/// arguments is dropped.
fn split_vote(vote_string: &str) -> (&str, &str) {
    let (vote, args) = vote_string.split_once(' ').unwrap_or((vote_string, ""));
    let args = args.strip_prefix('"').unwrap_or(args);
    (vote, args.strip_suffix('"').unwrap_or(args))
}

/// The vote that just ended, read from the configstrings of the vote. `None` if there is no vote
/// string or it names no vote.
pub(crate) fn vote_result(
    configstring: impl Fn(u32) -> Option<String>,
    passed: bool,
) -> Option<VoteResult> {
    let vote_string = configstring(CS_VOTE_STRING).unwrap_or_default();
    if vote_string.is_empty() {
        debug!(target: "shinqlx", "vote_ended went off without configstring CS_VOTE_STRING.");
        return None;
    }
    let (vote, args) = split_vote(&vote_string);
    if vote.is_empty() {
        warn!(target: "shinqlx", "invalid vote called: {vote_string}");
        return None;
    }
    let votes = |index| {
        configstring(index)
            .and_then(|text| text.parse::<i32>().ok())
            .unwrap_or(0)
    };
    Some(VoteResult {
        vote: vote.to_owned(),
        args: args.to_owned(),
        yes_votes: votes(CS_VOTE_YES),
        no_votes: votes(CS_VOTE_NO),
        passed,
    })
}

/// The pairs of a string like `\key\value\key\value`. A key without a value is dropped.
pub(crate) fn parse_pairs(text: &str) -> Vec<(String, String)> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let parts = text
        .strip_prefix('\\')
        .unwrap_or(text)
        .split('\\')
        .collect::<Vec<_>>();
    parts
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[key, value]| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

fn value_of(pairs: &[(String, String)], key: &str) -> Option<String> {
    pairs
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.clone())
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::collections::BTreeMap;
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::GameState;
    use crate::domain::game_events::Team;

    #[derive(Debug, Default)]
    struct State {
        teams: BTreeMap<i32, Team>,
        user_infos: BTreeMap<i32, String>,
        configstrings: BTreeMap<u32, String>,
        cvars: BTreeMap<String, String>,
    }

    /// A game that only holds what the tests put in, so they need no engine. Clones share their
    /// state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryGameState {
        state: Arc<Mutex<State>>,
    }

    impl MemoryGameState {
        pub(crate) fn with_player(self, client_id: i32, team: Team, user_info: &str) -> Self {
            {
                let mut state = self.state.lock();
                state.teams.insert(client_id, team);
                state.user_infos.insert(client_id, user_info.to_owned());
            }
            self
        }

        pub(crate) fn with_configstring(self, index: u32, value: &str) -> Self {
            self.state
                .lock()
                .configstrings
                .insert(index, value.to_owned());
            self
        }

        pub(crate) fn with_cvar(self, name: &str, value: &str) -> Self {
            self.state
                .lock()
                .cvars
                .insert(name.to_owned(), value.to_owned());
            self
        }

        pub(crate) fn set_configstring(&self, index: u32, value: &str) {
            self.state
                .lock()
                .configstrings
                .insert(index, value.to_owned());
        }
    }

    impl GameState for MemoryGameState {
        fn team(&self, client_id: i32) -> Option<Team> {
            self.state.lock().teams.get(&client_id).copied()
        }

        fn user_info(&self, client_id: i32) -> Option<String> {
            self.state.lock().user_infos.get(&client_id).cloned()
        }

        fn configstring(&self, index: u32) -> Option<String> {
            self.state.lock().configstrings.get(&index).cloned()
        }

        fn cvar(&self, name: &str) -> Option<String> {
            self.state.lock().cvars.get(name).cloned()
        }
    }
}

#[cfg(test)]
mod derived_events_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::memory::MemoryGameState;
    use super::{
        CS_ROUND_STATUS, CS_SERVERINFO, CS_VOTE_NO, CS_VOTE_STRING, CS_VOTE_YES, Derived, Deriver,
        parse_pairs,
    };
    use crate::domain::game_events::{Team, TeamChoice, VoteResult};

    fn deriver(state: &MemoryGameState) -> Deriver {
        Deriver::new(Arc::new(state.clone()))
    }

    #[rstest]
    #[case("", &[])]
    #[case("   ", &[])]
    #[case(r"\a\1\b\2", &[("a", "1"), ("b", "2")])]
    #[case(r"a\1\b\2", &[("a", "1"), ("b", "2")])]
    #[case(r"\a\1\b", &[("a", "1")])]
    #[case(r"\a\\b\2", &[("a", ""), ("b", "2")])]
    fn pairs_are_read_like_the_python_plugins_read_them(
        #[case] text: &str,
        #[case] expected: &[(&str, &str)],
    ) {
        let expected = expected
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect::<Vec<_>>();

        assert_eq!(parse_pairs(text), expected);
    }

    #[rstest]
    #[case("callvote map campgrounds", "map", "campgrounds")]
    #[case("cv map campgrounds ca", "map", "campgrounds ca")]
    #[case("CALLVOTE  kick  \"some player\"", "kick", "some player")]
    #[case("callvote shuffle", "shuffle", "")]
    fn a_vote_call_names_the_vote_and_its_arguments(
        #[case] command: &str,
        #[case] vote: &str,
        #[case] args: &str,
    ) {
        let state = MemoryGameState::default();

        let derived = deriver(&state).on_client_command(4, command);

        assert_eq!(
            derived,
            Some(Derived::VoteCalled {
                client_id: 4,
                vote: vote.to_owned(),
                args: args.to_owned()
            })
        );
    }

    #[test]
    fn a_vote_call_while_a_vote_runs_is_no_event() {
        let state = MemoryGameState::default().with_configstring(CS_VOTE_STRING, "map ca");

        assert_eq!(
            deriver(&state).on_client_command(4, "callvote shuffle"),
            None
        );
    }

    #[test]
    fn without_a_game_the_state_dependent_commands_stay_quiet() {
        let deriver = Deriver::default();

        assert_eq!(deriver.on_client_command(4, "callvote shuffle"), None);
        assert_eq!(deriver.on_client_command(4, "vote y"), None);
        assert_eq!(deriver.on_client_command(4, "team red"), None);
        assert_eq!(deriver.on_client_command(4, r#"userinfo "\a\1""#), None);
        assert_eq!(deriver.on_new_game(false), None);
    }

    #[rstest]
    #[case("vote y", Some(true))]
    #[case("vote Y", Some(true))]
    #[case("vote 1", Some(true))]
    #[case("vote n", Some(false))]
    #[case("vote N", Some(false))]
    #[case("vote 2", Some(false))]
    #[case("vote x", None)]
    #[case("vote", None)]
    fn a_vote_needs_a_running_vote_and_a_known_answer(
        #[case] command: &str,
        #[case] yes: Option<bool>,
    ) {
        let state = MemoryGameState::default().with_configstring(CS_VOTE_STRING, "map ca");

        let derived = deriver(&state).on_client_command(2, command);

        assert_eq!(derived, yes.map(|yes| Derived::Vote { client_id: 2, yes }));
    }

    #[test]
    fn a_vote_without_a_running_vote_is_no_event() {
        let state = MemoryGameState::default().with_configstring(CS_VOTE_STRING, "");

        assert_eq!(deriver(&state).on_client_command(2, "vote y"), None);
    }

    #[rstest]
    #[case("team red", Some(TeamChoice::Team(Team::Red)))]
    #[case("team Blue", Some(TeamChoice::Team(Team::Blue)))]
    #[case("team s", Some(TeamChoice::Team(Team::Spectator)))]
    #[case("team f", Some(TeamChoice::Team(Team::Free)))]
    #[case("team any", Some(TeamChoice::Any))]
    #[case("team x", None)]
    fn a_team_command_names_the_team_that_is_asked_for(
        #[case] command: &str,
        #[case] target: Option<TeamChoice>,
    ) {
        let state = MemoryGameState::default().with_player(1, Team::Spectator, "");
        let target = target.filter(|target| *target != TeamChoice::Team(Team::Spectator));

        let derived = deriver(&state).on_client_command(1, command);

        assert_eq!(
            derived,
            target.map(|target| Derived::TeamSwitchAttempt {
                client_id: 1,
                current: Team::Spectator,
                target
            })
        );
    }

    #[test]
    fn staying_in_the_team_is_no_switch() {
        let state = MemoryGameState::default().with_player(1, Team::Red, "");

        assert_eq!(deriver(&state).on_client_command(1, "team red"), None);
        assert_eq!(deriver(&state).on_client_command(9, "team blue"), None);
    }

    #[test]
    fn a_userinfo_command_names_what_changed() {
        let state = MemoryGameState::default().with_player(3, Team::Red, r"\name\Anna\rate\25000");

        let derived =
            deriver(&state).on_client_command(3, r#"userinfo "\name\Anna\rate\8000\color\4""#);

        assert_eq!(
            derived,
            Some(Derived::Userinfo {
                client_id: 3,
                changed: vec![
                    ("rate".to_owned(), "8000".to_owned()),
                    ("color".to_owned(), "4".to_owned()),
                ],
                all: vec![
                    ("name".to_owned(), "Anna".to_owned()),
                    ("rate".to_owned(), "8000".to_owned()),
                    ("color".to_owned(), "4".to_owned()),
                ],
            })
        );
    }

    #[test]
    fn the_same_userinfo_is_no_event() {
        let state = MemoryGameState::default().with_player(3, Team::Red, r"\name\Anna");

        assert_eq!(
            deriver(&state).on_client_command(3, r#"userinfo "\name\Anna""#),
            None
        );
    }

    #[rstest]
    #[case("print \"Vote passed.\n\"", Some(true))]
    #[case("print \"Vote failed.\n\"", Some(false))]
    #[case("print \"Vote cancelled.\n\"", None)]
    #[case("print \"Vote passed.\"", None)]
    #[case("cp \"Vote passed.\n\"", None)]
    fn the_end_of_a_vote_is_read_from_the_server_command(
        #[case] command: &str,
        #[case] passed: Option<bool>,
    ) {
        let state = MemoryGameState::default()
            .with_configstring(CS_VOTE_STRING, "map campgrounds ca")
            .with_configstring(CS_VOTE_YES, "7")
            .with_configstring(CS_VOTE_NO, "2");

        assert_eq!(
            deriver(&state).on_server_command(command),
            passed.map(|passed| Derived::VoteEnded(VoteResult {
                vote: "map".to_owned(),
                args: "campgrounds ca".to_owned(),
                yes_votes: 7,
                no_votes: 2,
                passed
            }))
        );
    }

    #[test]
    fn a_finished_vote_without_counts_has_none() {
        let state = MemoryGameState::default().with_configstring(CS_VOTE_STRING, "shuffle");

        assert_eq!(
            deriver(&state).on_server_command("print \"Vote failed.\n\""),
            Some(Derived::VoteEnded(VoteResult {
                vote: "shuffle".to_owned(),
                args: String::new(),
                yes_votes: 0,
                no_votes: 0,
                passed: false
            }))
        );
    }

    #[test]
    fn the_quotes_around_the_arguments_of_a_finished_vote_are_dropped() {
        let state = MemoryGameState::default()
            .with_configstring(CS_VOTE_STRING, "map \"campgrounds ca\"")
            .with_configstring(CS_VOTE_YES, "x");

        let derived = deriver(&state).on_server_command("print \"Vote passed.\n\"");

        assert_eq!(
            derived,
            Some(Derived::VoteEnded(VoteResult {
                vote: "map".to_owned(),
                args: "campgrounds ca".to_owned(),
                yes_votes: 0,
                no_votes: 0,
                passed: true
            }))
        );
    }

    #[rstest]
    #[case("")]
    #[case(" map")]
    fn no_vote_ends_without_a_vote_that_is_named(#[case] vote_string: &str) {
        let state = MemoryGameState::default().with_configstring(CS_VOTE_STRING, vote_string);

        assert_eq!(
            deriver(&state).on_server_command("print \"Vote passed.\n\""),
            None
        );
    }

    #[test]
    fn without_a_game_no_vote_ends() {
        assert_eq!(
            Deriver::default().on_server_command("print \"Vote passed.\n\""),
            None
        );
    }

    #[test]
    fn a_vote_starts_with_the_caller_the_hub_saw() {
        let state = MemoryGameState::default();
        let deriver = deriver(&state);
        deriver.on_client_command(5, "callvote map campgrounds ca");

        let started = deriver.on_configstring(CS_VOTE_STRING, "map campgrounds ca");
        let next = deriver.on_configstring(CS_VOTE_STRING, "shuffle");

        assert_eq!(
            started,
            Some(Derived::VoteStarted {
                caller: Some(5),
                vote: "map".to_owned(),
                args: "campgrounds ca".to_owned()
            })
        );
        assert_eq!(
            next,
            Some(Derived::VoteStarted {
                caller: None,
                vote: "shuffle".to_owned(),
                args: String::new()
            })
        );
    }

    #[test]
    fn an_empty_vote_string_starts_no_vote() {
        assert_eq!(Deriver::default().on_configstring(CS_VOTE_STRING, ""), None);
    }

    #[rstest]
    #[case(r"\g_gameState\PRE_GAME", r"\g_gameState\COUNT_DOWN", true)]
    #[case(r"\g_gameState\COUNT_DOWN", r"\g_gameState\IN_PROGRESS", false)]
    #[case(r"\g_gameState\PRE_GAME", r"\g_gameState\PRE_GAME", false)]
    #[case("", r"\g_gameState\COUNT_DOWN", false)]
    #[case(r"\g_gameState\PRE_GAME", r"\other\1", false)]
    fn the_countdown_is_read_from_the_change_of_the_game_state(
        #[case] old: &str,
        #[case] new: &str,
        #[case] countdown: bool,
    ) {
        let state = MemoryGameState::default().with_configstring(CS_SERVERINFO, old);

        let derived = deriver(&state).on_configstring(CS_SERVERINFO, new);

        assert_eq!(derived, countdown.then_some(Derived::GameCountdown));
    }

    #[rstest]
    #[case(r"\round\3\time\5", Some(Derived::RoundCountdown { round: 3 }))]
    #[case(r"\round\3", Some(Derived::RoundStart { round: 3 }))]
    #[case(r"\round\0", None)]
    #[case(r"\round\x", None)]
    #[case("", None)]
    #[case(r"\time\5", None)]
    fn a_round_is_read_from_the_round_status(
        #[case] value: &str,
        #[case] expected: Option<Derived>,
    ) {
        let state = MemoryGameState::default();

        assert_eq!(
            deriver(&state).on_configstring(CS_ROUND_STATUS, value),
            expected
        );
    }

    #[test]
    fn attack_and_defend_counts_its_turns_as_rounds() {
        let state =
            MemoryGameState::default().with_configstring(CS_SERVERINFO, r"\g_gameState\PRE_GAME");
        let deriver = deriver(&state);
        deriver.on_configstring(CS_SERVERINFO, r"\g_gameState\COUNT_DOWN");

        let first = deriver.on_configstring(CS_ROUND_STATUS, r"\turn\0\state\1\time\3");
        let second = deriver.on_configstring(CS_ROUND_STATUS, r"\round\2\turn\1\state\1");
        let idle = deriver.on_configstring(CS_ROUND_STATUS, r"\turn\0\state\0");

        assert_eq!(first, Some(Derived::RoundCountdown { round: 1 }));
        assert_eq!(second, Some(Derived::RoundStart { round: 6 }));
        assert_eq!(idle, None);
    }

    #[test]
    fn other_configstrings_mean_nothing() {
        assert_eq!(Deriver::default().on_configstring(3, "value"), None);
    }

    #[test]
    fn a_new_map_names_the_map_and_its_factory() {
        let state = MemoryGameState::default()
            .with_cvar("mapname", "campgrounds")
            .with_cvar("g_factory", "ca");
        let deriver = deriver(&state);

        assert_eq!(
            deriver.on_new_game(false),
            Some(Derived::Map {
                mapname: "campgrounds".to_owned(),
                factory: "ca".to_owned()
            })
        );
        assert_eq!(deriver.on_new_game(true), None);
    }

    #[test]
    fn a_missing_cvar_leaves_the_name_empty() {
        let state = MemoryGameState::default();

        assert_eq!(
            deriver(&state).on_new_game(false),
            Some(Derived::Map {
                mapname: String::new(),
                factory: String::new()
            })
        );
    }
}

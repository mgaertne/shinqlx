//! Port for the events the game raises and the plugins react to.

use alloc::borrow::Cow;

#[cfg(feature = "demo-recording")]
use crate::demo_capture::catalog::RecordingInfo;
use crate::domain::player_death::PlayerDeath;
use crate::domain::stats_events::{GameEnd, GameStart, RoundEnd, TeamSwitch};

/// Who a chat message is meant for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChatScope {
    /// Everybody on the server.
    Everybody,
    /// The team of the player.
    Team,
}

/// The team a player plays in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Team {
    Free,
    Red,
    Blue,
    Spectator,
}

impl Team {
    /// The team of the number the game uses, `None` for a number that names no team.
    pub(crate) fn from_code(code: i32) -> Option<Self> {
        match code {
            0 => Some(Self::Free),
            1 => Some(Self::Red),
            2 => Some(Self::Blue),
            3 => Some(Self::Spectator),
            _ => None,
        }
    }

    /// The number the game gives the team.
    pub(crate) fn code(self) -> i32 {
        match self {
            Self::Free => 0,
            Self::Red => 1,
            Self::Blue => 2,
            Self::Spectator => 3,
        }
    }
}

/// The team a player asks for with the `team` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TeamChoice {
    /// A team the player named.
    Team(Team),
    /// The player leaves the choice to the server.
    Any,
}

/// A vote that is over: what it was about, how the players voted and whether it passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VoteResult {
    /// What the vote is about, for example `map`.
    pub(crate) vote: String,
    /// The arguments of the vote, empty if it has none.
    pub(crate) args: String,
    pub(crate) yes_votes: i32,
    pub(crate) no_votes: i32,
    pub(crate) passed: bool,
}

/// What a subscriber makes of a change of the userinfo of a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UserinfoDecision {
    /// The change goes on as it is.
    Keep,
    /// The change is dropped.
    Drop,
    /// The change goes on with these values instead; a key that the userinfo does not have yet is
    /// added.
    Update(Vec<(String, String)>),
}

/// Tells the plugins what happens in the game.
///
/// Events that the plugins may veto or change return what the game is to do with the original:
/// `None` stops the original, `Some` is what goes on instead. Every method has a default that
/// ignores the event and lets it go on, so a subscriber implements the events it cares about.
#[allow(
    unused_variables,
    reason = "the defaults ignore the events, the names document the arguments"
)]
pub(crate) trait GameEvents: Send + Sync {
    /// A command was typed in the console by an administrator.
    fn rcon(&self, command: &str) {}

    /// A client sent a command to the server.
    fn client_command<'a>(&self, client_id: i32, command: &'a str) -> Option<Cow<'a, str>> {
        Some(Cow::Borrowed(command))
    }

    /// The server is about to send a command to a client, or to all of them without client id.
    fn server_command<'a>(&self, client_id: Option<i32>, command: &'a str) -> Option<Cow<'a, str>> {
        Some(Cow::Borrowed(command))
    }

    /// A client finished loading the map.
    fn client_loaded(&self, client_id: i32) {}

    /// The game is about to change a configstring.
    fn set_configstring<'a>(&self, index: u32, value: &'a str) -> Option<Cow<'a, str>> {
        Some(Cow::Borrowed(value))
    }

    /// A client left the server.
    fn client_disconnect(&self, client_id: i32, reason: &str) {}

    /// The server is about to print the text on its console.
    fn console_print<'a>(&self, text: &'a str) -> Option<Cow<'a, str>> {
        Some(Cow::Borrowed(text))
    }

    /// A game starts, `restart` tells a restart of the running map from a new map.
    fn new_game(&self, restart: bool) {}

    /// A server frame starts.
    fn frame(&self) {}

    /// A client wants to connect; `Some` is the reason to reject the connection.
    fn client_connect(&self, client_id: i32, is_bot: bool) -> Option<String> {
        None
    }

    /// A client spawned.
    fn client_spawn(&self, client_id: i32) {}

    /// A client used a kamikaze.
    fn kamikaze_use(&self, client_id: i32) {}

    /// A client fired a weapon.
    fn weapon_fired(&self, client_id: i32, weapon: i32) {}

    /// A client got closer to an objective.
    fn objective(&self, client_id: i32, kind: &str, count: i32) {}

    /// A client earned a medal, `total` is how many of them the client has now.
    fn medal(&self, client_id: i32, medal: &str, total: i32) {}

    /// The status of a flag changed.
    fn flag_status(&self, team: i32, status: i32, carrier_id: Option<i32>) {}

    /// A cvar changed its value.
    fn cvar_changed(&self, name: &str, old_value: &str, new_value: &str) {}

    /// A client picked an item up.
    fn item_pickup(&self, client_id: i32, entity_id: i32, classname: &str) {}

    /// A client touches an item; `false` keeps the client from picking it up.
    fn item_touch(&self, client_id: i32, entity_id: i32, classname: &str) -> bool {
        true
    }

    /// A kamikaze explodes.
    fn kamikaze_explode(&self, client_id: i32, is_used_on_demand: bool) {}

    /// The server is told to change the map with `map` or `devmap`, before the engine looks for it;
    /// `false` keeps the engine from changing it.
    fn map_change_attempt(&self, mapname: &str, factory: Option<&str>) -> bool {
        true
    }

    /// A scan of the maps has finished and its catalog can be read.
    fn catalog_ready(&self) {}

    /// The file of a recording is written.
    #[cfg(feature = "demo-recording")]
    fn demo_finished(&self, recording: &RecordingInfo) {}

    /// A command of a player is about to run, whoever owns it. `name` is the first name of the
    /// command, `message` what the player typed. The subscribers only watch; the invoker of the
    /// commands decides whether it runs.
    fn command(&self, caller_id: i32, name: &str, message: &str) {}

    /// A client was damaged, the attacker is unknown for damage from the world.
    fn damage(
        &self,
        target_client_id: i32,
        attacker_client_id: Option<i32>,
        damage: i32,
        dflags: i32,
        means_of_death: i32,
    ) {
    }

    /// A player died, as the stats of the game report it. The stats arrive in the frame after the
    /// death.
    fn player_death(&self, death: &PlayerDeath) {}

    /// A player said something. The hub derives this from the client commands `say` and
    /// `say_team` for the Rust subscribers; `false` drops the message.
    fn chat(&self, client_id: i32, scope: ChatScope, message: &str) -> bool {
        true
    }

    /// A player calls a vote. The hub derives this from the client commands `callvote` and `cv`
    /// while no vote is running, for the Rust subscribers; `false` drops the call.
    fn vote_called(&self, client_id: i32, vote: &str, args: &str) -> bool {
        true
    }

    /// A player votes in a running vote, `yes` tells for or against. The hub derives this from the
    /// client command `vote`; `false` drops the vote.
    fn vote(&self, client_id: i32, yes: bool) -> bool {
        true
    }

    /// A player wants to change the team. The hub derives this from the client command `team` when
    /// the player asks for another team than the current one; `false` keeps the player in it.
    fn team_switch_attempt(&self, client_id: i32, current: Team, target: TeamChoice) -> bool {
        true
    }

    /// The userinfo of a player changes, `changed` holds the values that are new or differ. The hub
    /// derives this from the client command `userinfo`; the subscriber may drop the change or
    /// change the values.
    fn userinfo(&self, client_id: i32, changed: &[(String, String)]) -> UserinfoDecision {
        UserinfoDecision::Keep
    }

    /// A vote started, `caller` is the player who called it if the hub saw the call.
    fn vote_started(&self, caller: Option<i32>, vote: &str, args: &str) {}

    /// The running vote ended. The hub reads the result from the configstrings of the vote when the
    /// server tells the players, and stays quiet if there is no vote to read.
    fn vote_ended(&self, result: &VoteResult) {}

    /// The countdown before the game starts.
    fn game_countdown(&self) {}

    /// The countdown before a round starts, `round` counts the rounds of the game from one.
    fn round_countdown(&self, round: i32) {}

    /// A round starts, `round` counts the rounds of the game from one.
    fn round_start(&self, round: i32) {}

    /// A new map is loaded, with the factory that the server runs on it.
    fn map(&self, mapname: &str, factory: &str) {}

    /// A stats message of the game, as the frame hands it on. The hub reads it and tells the
    /// subscribers about the death, the match and the teams in it.
    fn stats_message(&self, message: &str) {}

    /// A stats message of the game with its type, for example `PLAYER_MEDAL`, and the whole
    /// message as JSON text. The hub derives this from [`GameEvents::stats_message`] for the Rust
    /// subscribers.
    fn stats(&self, kind: &str, message: &str) {}

    /// A match starts.
    fn game_start(&self, start: &GameStart) {}

    /// A round is over.
    fn round_end(&self, round: &RoundEnd) {}

    /// A match is over.
    fn game_end(&self, end: &GameEnd) {}

    /// A player went to another team, as the stats of the game report it.
    fn team_switch(&self, switch: &TeamSwitch) {}
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::borrow::Cow;
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{GameEvents, Team, TeamChoice, UserinfoDecision, VoteResult};
    #[cfg(feature = "demo-recording")]
    use crate::demo_capture::catalog::RecordingInfo;
    use crate::domain::player_death::PlayerDeath;
    use crate::domain::stats_events::{GameEnd, GameStart, RoundEnd, TeamSwitch};

    /// An event a `MemoryGameEvents` was told about.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) enum GameEvent {
        Rcon(String),
        ClientCommand {
            client_id: i32,
            command: String,
        },
        ServerCommand {
            client_id: Option<i32>,
            command: String,
        },
        ClientLoaded(i32),
        SetConfigstring {
            index: u32,
            value: String,
        },
        ClientDisconnect {
            client_id: i32,
            reason: String,
        },
        ConsolePrint(String),
        NewGame {
            restart: bool,
        },
        Frame,
        ClientConnect {
            client_id: i32,
            is_bot: bool,
        },
        ClientSpawn(i32),
        KamikazeUse(i32),
        WeaponFired {
            client_id: i32,
            weapon: i32,
        },
        Objective {
            client_id: i32,
            kind: String,
            count: i32,
        },
        Medal {
            client_id: i32,
            medal: String,
            total: i32,
        },
        FlagStatus {
            team: i32,
            status: i32,
            carrier_id: Option<i32>,
        },
        CvarChanged {
            name: String,
            old_value: String,
            new_value: String,
        },
        ItemPickup {
            client_id: i32,
            entity_id: i32,
            classname: String,
        },
        ItemTouch {
            client_id: i32,
            entity_id: i32,
            classname: String,
        },
        KamikazeExplode {
            client_id: i32,
            is_used_on_demand: bool,
        },
        MapChangeAttempt {
            mapname: String,
            factory: Option<String>,
        },
        CatalogReady,
        #[cfg(feature = "demo-recording")]
        DemoFinished(String),
        Command {
            caller_id: i32,
            name: String,
            message: String,
        },
        Damage {
            target_client_id: i32,
            attacker_client_id: Option<i32>,
            damage: i32,
            dflags: i32,
            means_of_death: i32,
        },
        PlayerDeath {
            victim: String,
            killer: Option<String>,
            cause: String,
        },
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
            changed: Vec<(String, String)>,
        },
        VoteStarted {
            caller: Option<i32>,
            vote: String,
            args: String,
        },
        VoteEnded(VoteResult),
        GameCountdown,
        RoundCountdown(i32),
        RoundStart(i32),
        Map {
            mapname: String,
            factory: String,
        },
        StatsMessage(String),
        Stats {
            kind: String,
            message: String,
        },
        GameStart(GameStart),
        RoundEnd(RoundEnd),
        GameEnd(GameEnd),
        TeamSwitch(TeamSwitch),
    }

    /// What the plugins do with an event they may veto or change.
    #[derive(Debug, Default, Clone, PartialEq, Eq)]
    enum Answer {
        #[default]
        PassThrough,
        Replace(Option<String>),
    }

    impl Answer {
        fn apply<'a>(&self, original: &'a str) -> Option<Cow<'a, str>> {
            match self {
                Self::PassThrough => Some(Cow::Borrowed(original)),
                Self::Replace(replacement) => replacement.clone().map(Cow::Owned),
            }
        }
    }

    #[derive(Debug)]
    struct State {
        events: Vec<GameEvent>,
        client_command: Answer,
        server_command: Answer,
        set_configstring: Answer,
        console_print: Answer,
        connection_refusal: Option<String>,
        item_touch_allowed: bool,
        map_change_allowed: bool,
        derived_allowed: bool,
    }

    impl Default for State {
        fn default() -> Self {
            Self {
                events: Vec::new(),
                client_command: Answer::default(),
                server_command: Answer::default(),
                set_configstring: Answer::default(),
                console_print: Answer::default(),
                connection_refusal: None,
                item_touch_allowed: true,
                map_change_allowed: true,
                derived_allowed: true,
            }
        }
    }

    /// Game events that are only remembered, so tests need no Python. Without further setup the
    /// plugins let everything pass.
    ///
    /// Clones share their state: keep one clone for the assertions and hand the other to
    /// `replace_game_events`.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryGameEvents {
        state: Arc<Mutex<State>>,
    }

    impl MemoryGameEvents {
        /// The plugins swallow every client command.
        pub(crate) fn swallowing_client_commands(self) -> Self {
            self.state.lock().client_command = Answer::Replace(None);
            self
        }

        /// The plugins replace every client command by `command`.
        pub(crate) fn rewriting_client_commands(self, command: &str) -> Self {
            self.state.lock().client_command = Answer::Replace(Some(command.to_owned()));
            self
        }

        /// The plugins swallow every server command.
        pub(crate) fn swallowing_server_commands(self) -> Self {
            self.state.lock().server_command = Answer::Replace(None);
            self
        }

        /// The plugins replace every server command by `command`.
        pub(crate) fn rewriting_server_commands(self, command: &str) -> Self {
            self.state.lock().server_command = Answer::Replace(Some(command.to_owned()));
            self
        }

        /// The plugins swallow every configstring change.
        pub(crate) fn swallowing_configstrings(self) -> Self {
            self.state.lock().set_configstring = Answer::Replace(None);
            self
        }

        /// The plugins replace the value of every configstring change by `value`.
        pub(crate) fn rewriting_configstrings(self, value: &str) -> Self {
            self.state.lock().set_configstring = Answer::Replace(Some(value.to_owned()));
            self
        }

        /// The plugins swallow everything the console is to print.
        pub(crate) fn swallowing_console_prints(self) -> Self {
            self.state.lock().console_print = Answer::Replace(None);
            self
        }

        /// The plugins change everything the console is to print into `text`.
        pub(crate) fn replacing_console_prints(self, text: &str) -> Self {
            self.state.lock().console_print = Answer::Replace(Some(text.to_owned()));
            self
        }

        /// The plugins refuse every connection with `reason`.
        pub(crate) fn refusing_connections(self, reason: &str) -> Self {
            self.state.lock().connection_refusal = Some(reason.to_owned());
            self
        }

        /// The plugins keep every client from picking items up.
        pub(crate) fn refusing_item_touches(self) -> Self {
            self.state.lock().item_touch_allowed = false;
            self
        }

        /// The plugins keep the server from changing the map.
        pub(crate) fn refusing_map_changes(self) -> Self {
            self.state.lock().map_change_allowed = false;
            self
        }

        /// The plugins veto every vote call, vote, team switch and userinfo change.
        pub(crate) fn vetoing_derived_events(self) -> Self {
            self.state.lock().derived_allowed = false;
            self
        }

        /// The events in the order they were raised.
        pub(crate) fn events(&self) -> Vec<GameEvent> {
            self.state.lock().events.clone()
        }

        fn record(&self, event: GameEvent) {
            self.state.lock().events.push(event);
        }
    }

    impl GameEvents for MemoryGameEvents {
        fn rcon(&self, command: &str) {
            self.record(GameEvent::Rcon(command.to_owned()));
        }

        fn client_command<'a>(&self, client_id: i32, command: &'a str) -> Option<Cow<'a, str>> {
            self.record(GameEvent::ClientCommand {
                client_id,
                command: command.to_owned(),
            });
            self.state.lock().client_command.apply(command)
        }

        fn server_command<'a>(
            &self,
            client_id: Option<i32>,
            command: &'a str,
        ) -> Option<Cow<'a, str>> {
            self.record(GameEvent::ServerCommand {
                client_id,
                command: command.to_owned(),
            });
            self.state.lock().server_command.apply(command)
        }

        fn client_loaded(&self, client_id: i32) {
            self.record(GameEvent::ClientLoaded(client_id));
        }

        fn set_configstring<'a>(&self, index: u32, value: &'a str) -> Option<Cow<'a, str>> {
            self.record(GameEvent::SetConfigstring {
                index,
                value: value.to_owned(),
            });
            self.state.lock().set_configstring.apply(value)
        }

        fn client_disconnect(&self, client_id: i32, reason: &str) {
            self.record(GameEvent::ClientDisconnect {
                client_id,
                reason: reason.to_owned(),
            });
        }

        fn console_print<'a>(&self, text: &'a str) -> Option<Cow<'a, str>> {
            self.record(GameEvent::ConsolePrint(text.to_owned()));
            self.state.lock().console_print.apply(text)
        }

        fn new_game(&self, restart: bool) {
            self.record(GameEvent::NewGame { restart });
        }

        fn frame(&self) {
            self.record(GameEvent::Frame);
        }

        fn client_connect(&self, client_id: i32, is_bot: bool) -> Option<String> {
            self.record(GameEvent::ClientConnect { client_id, is_bot });
            self.state.lock().connection_refusal.clone()
        }

        fn client_spawn(&self, client_id: i32) {
            self.record(GameEvent::ClientSpawn(client_id));
        }

        fn kamikaze_use(&self, client_id: i32) {
            self.record(GameEvent::KamikazeUse(client_id));
        }

        fn weapon_fired(&self, client_id: i32, weapon: i32) {
            self.record(GameEvent::WeaponFired { client_id, weapon });
        }

        fn objective(&self, client_id: i32, kind: &str, count: i32) {
            self.record(GameEvent::Objective {
                client_id,
                kind: kind.to_owned(),
                count,
            });
        }

        fn medal(&self, client_id: i32, medal: &str, total: i32) {
            self.record(GameEvent::Medal {
                client_id,
                medal: medal.to_owned(),
                total,
            });
        }

        fn flag_status(&self, team: i32, status: i32, carrier_id: Option<i32>) {
            self.record(GameEvent::FlagStatus {
                team,
                status,
                carrier_id,
            });
        }

        fn cvar_changed(&self, name: &str, old_value: &str, new_value: &str) {
            self.record(GameEvent::CvarChanged {
                name: name.to_owned(),
                old_value: old_value.to_owned(),
                new_value: new_value.to_owned(),
            });
        }

        fn item_pickup(&self, client_id: i32, entity_id: i32, classname: &str) {
            self.record(GameEvent::ItemPickup {
                client_id,
                entity_id,
                classname: classname.to_owned(),
            });
        }

        fn item_touch(&self, client_id: i32, entity_id: i32, classname: &str) -> bool {
            self.record(GameEvent::ItemTouch {
                client_id,
                entity_id,
                classname: classname.to_owned(),
            });
            self.state.lock().item_touch_allowed
        }

        fn kamikaze_explode(&self, client_id: i32, is_used_on_demand: bool) {
            self.record(GameEvent::KamikazeExplode {
                client_id,
                is_used_on_demand,
            });
        }

        fn map_change_attempt(&self, mapname: &str, factory: Option<&str>) -> bool {
            self.record(GameEvent::MapChangeAttempt {
                mapname: mapname.to_owned(),
                factory: factory.map(str::to_owned),
            });
            self.state.lock().map_change_allowed
        }

        fn catalog_ready(&self) {
            self.record(GameEvent::CatalogReady);
        }

        #[cfg(feature = "demo-recording")]
        fn demo_finished(&self, recording: &RecordingInfo) {
            self.record(GameEvent::DemoFinished(recording.name.clone()));
        }

        fn command(&self, caller_id: i32, name: &str, message: &str) {
            self.record(GameEvent::Command {
                caller_id,
                name: name.to_owned(),
                message: message.to_owned(),
            });
        }

        fn damage(
            &self,
            target_client_id: i32,
            attacker_client_id: Option<i32>,
            damage: i32,
            dflags: i32,
            means_of_death: i32,
        ) {
            self.record(GameEvent::Damage {
                target_client_id,
                attacker_client_id,
                damage,
                dflags,
                means_of_death,
            });
        }

        fn player_death(&self, death: &PlayerDeath) {
            self.record(GameEvent::PlayerDeath {
                victim: death.victim.name.clone(),
                killer: death.killer.as_ref().map(|killer| killer.name.clone()),
                cause: death.cause.clone(),
            });
        }

        fn vote_called(&self, client_id: i32, vote: &str, args: &str) -> bool {
            self.record(GameEvent::VoteCalled {
                client_id,
                vote: vote.to_owned(),
                args: args.to_owned(),
            });
            self.state.lock().derived_allowed
        }

        fn vote(&self, client_id: i32, yes: bool) -> bool {
            self.record(GameEvent::Vote { client_id, yes });
            self.state.lock().derived_allowed
        }

        fn team_switch_attempt(&self, client_id: i32, current: Team, target: TeamChoice) -> bool {
            self.record(GameEvent::TeamSwitchAttempt {
                client_id,
                current,
                target,
            });
            self.state.lock().derived_allowed
        }

        fn userinfo(&self, client_id: i32, changed: &[(String, String)]) -> UserinfoDecision {
            self.record(GameEvent::Userinfo {
                client_id,
                changed: changed.to_vec(),
            });
            if self.state.lock().derived_allowed {
                UserinfoDecision::Keep
            } else {
                UserinfoDecision::Drop
            }
        }

        fn vote_started(&self, caller: Option<i32>, vote: &str, args: &str) {
            self.record(GameEvent::VoteStarted {
                caller,
                vote: vote.to_owned(),
                args: args.to_owned(),
            });
        }

        fn vote_ended(&self, result: &VoteResult) {
            self.record(GameEvent::VoteEnded(result.clone()));
        }

        fn game_countdown(&self) {
            self.record(GameEvent::GameCountdown);
        }

        fn round_countdown(&self, round: i32) {
            self.record(GameEvent::RoundCountdown(round));
        }

        fn round_start(&self, round: i32) {
            self.record(GameEvent::RoundStart(round));
        }

        fn map(&self, mapname: &str, factory: &str) {
            self.record(GameEvent::Map {
                mapname: mapname.to_owned(),
                factory: factory.to_owned(),
            });
        }

        fn stats_message(&self, message: &str) {
            self.record(GameEvent::StatsMessage(message.to_owned()));
        }

        fn stats(&self, kind: &str, message: &str) {
            self.record(GameEvent::Stats {
                kind: kind.to_owned(),
                message: message.to_owned(),
            });
        }

        fn game_start(&self, start: &GameStart) {
            self.record(GameEvent::GameStart(start.clone()));
        }

        fn round_end(&self, round: &RoundEnd) {
            self.record(GameEvent::RoundEnd(round.clone()));
        }

        fn game_end(&self, end: &GameEnd) {
            self.record(GameEvent::GameEnd(end.clone()));
        }

        fn team_switch(&self, switch: &TeamSwitch) {
            self.record(GameEvent::TeamSwitch(switch.clone()));
        }
    }
}

#[cfg(test)]
mod memory_game_events_tests {
    use alloc::borrow::Cow;

    use pretty_assertions::assert_eq;

    use super::memory::{GameEvent, MemoryGameEvents};
    use super::{GameEvents, Team};

    #[test]
    fn a_team_number_names_its_team_and_an_unknown_number_names_none() {
        let teams = (0..=3).map(Team::from_code).collect::<Vec<_>>();

        assert_eq!(
            teams,
            [
                Some(Team::Free),
                Some(Team::Red),
                Some(Team::Blue),
                Some(Team::Spectator)
            ]
        );
        assert_eq!(Team::from_code(4), None);
        assert_eq!(Team::from_code(-1), None);
    }

    #[test]
    fn events_are_remembered_in_order() {
        let events = MemoryGameEvents::default();

        events.new_game(true);
        events.client_loaded(3);
        events.frame();

        assert_eq!(
            events.events(),
            [
                GameEvent::NewGame { restart: true },
                GameEvent::ClientLoaded(3),
                GameEvent::Frame
            ]
        );
    }

    #[test]
    fn the_plugins_let_everything_pass_by_default() {
        let events = MemoryGameEvents::default();

        assert_eq!(
            events.client_command(2, "say hi"),
            Some(Cow::Borrowed("say hi"))
        );
        assert_eq!(events.client_connect(2, false), None);
        assert!(events.item_touch(2, 7, "item_armor_body"));
        assert!(events.map_change_attempt("thunderstruck", None));
    }

    #[test]
    fn map_changes_are_remembered_and_can_be_refused() {
        let events = MemoryGameEvents::default().refusing_map_changes();

        assert!(!events.map_change_attempt("campgrounds", Some("ca")));
        assert_eq!(
            events.events(),
            [GameEvent::MapChangeAttempt {
                mapname: "campgrounds".into(),
                factory: Some("ca".into()),
            }]
        );
    }

    #[test]
    fn a_finished_scan_is_remembered() {
        let events = MemoryGameEvents::default();

        events.catalog_ready();

        assert_eq!(events.events(), [GameEvent::CatalogReady]);
    }

    #[test]
    fn commands_can_be_swallowed_or_rewritten() {
        let swallowing = MemoryGameEvents::default().swallowing_server_commands();
        let swallowing_client = MemoryGameEvents::default().swallowing_client_commands();
        let rewriting = MemoryGameEvents::default().rewriting_client_commands("say bye");

        assert_eq!(swallowing.server_command(None, "cp hi"), None);
        assert_eq!(swallowing_client.client_command(2, "say hi"), None);
        assert_eq!(
            rewriting.client_command(2, "say hi"),
            Some(Cow::Owned("say bye".to_owned()))
        );
    }

    #[cfg(feature = "demo-recording")]
    #[test]
    fn finished_recordings_are_remembered_by_name() {
        use ql_sqx::sidecar::Sidecar;

        use crate::demo_capture::catalog::RecordingInfo;

        let events = MemoryGameEvents::default();

        events.demo_finished(&RecordingInfo {
            name: "finished".into(),
            path: "/nowhere/finished.dm_sqx".into(),
            size: 1,
            sidecar: Sidecar::default(),
        });

        assert_eq!(
            events.events(),
            [GameEvent::DemoFinished("finished".into())]
        );
    }

    #[test]
    fn connections_and_item_touches_can_be_refused() {
        let events = MemoryGameEvents::default()
            .refusing_connections("banned")
            .refusing_item_touches();

        assert_eq!(events.client_connect(2, false), Some("banned".to_owned()));
        assert!(!events.item_touch(2, 7, "item_armor_body"));
    }
}

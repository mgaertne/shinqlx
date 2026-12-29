//! The events that follow the game more closely than chat and deaths: the lifecycle of a player,
//! items, objectives, cvars and the texts that pass between the server and its clients.

use crate::types::{ClientId, Team, TeamChoice};

/// What a plugin decides about something that is about to happen.
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{ClientId, Plugin, Verdict, VoteCalledEvent};
///
/// struct NoKickVotes;
///
/// impl Plugin for NoKickVotes {
///     fn vote_called(&self, _host: &dyn shinqlx_plugin_api::Host, event: &VoteCalledEvent<'_>) -> Verdict {
///         if event.vote == "kick" { Verdict::Block } else { Verdict::Allow }
///     }
/// }
///
/// let host = MemoryHost::default();
/// let caller = ClientId::new(1);
/// assert_eq!(
///     NoKickVotes.vote_called(&host, &VoteCalledEvent::new(caller, "kick", "Ada")),
///     Verdict::Block
/// );
/// assert_eq!(
///     NoKickVotes.vote_called(&host, &VoteCalledEvent::new(caller, "map", "campgrounds")),
///     Verdict::Allow
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum Verdict {
    /// It goes on.
    #[default]
    Allow,
    /// It is stopped.
    Block,
}

/// What a plugin decides about a text that the server is about to handle.
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{ClientId, Host, Plugin, TextVerdict, UserinfoEvent};
///
/// struct SlowRate;
///
/// impl Plugin for SlowRate {
///     fn userinfo(&self, _host: &dyn Host, event: &UserinfoEvent<'_>) -> TextVerdict {
///         match event.pairs().find(|(key, _)| *key == "rate") {
///             Some((_, "25000")) => TextVerdict::Replace(r"\rate\16000".to_owned()),
///             _ => TextVerdict::Pass,
///         }
///     }
/// }
///
/// let host = MemoryHost::default();
/// let event = UserinfoEvent::new(ClientId::new(1), r"\rate\25000");
/// assert_eq!(
///     SlowRate.userinfo(&host, &event),
///     TextVerdict::Replace(r"\rate\16000".to_owned())
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum TextVerdict {
    /// The text goes on as it is.
    #[default]
    Pass,
    /// The text is dropped.
    Swallow,
    /// This text goes on instead.
    Replace(String),
}

/// An event that only names a player: the client loaded the map, spawned or used a kamikaze.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClientEvent {
    /// The player.
    pub client_id: ClientId,
}

impl ClientEvent {
    /// The event for a player.
    #[must_use]
    pub fn new(client_id: ClientId) -> Self {
        Self { client_id }
    }
}

/// A kamikaze exploded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct KamikazeExplodeEvent {
    /// The player whose kamikaze it was.
    pub client_id: ClientId,
    /// Whether the player set it off, and it did not go off by itself.
    pub on_demand: bool,
}

impl KamikazeExplodeEvent {
    /// The event for an exploding kamikaze.
    #[must_use]
    pub fn new(client_id: ClientId, on_demand: bool) -> Self {
        Self {
            client_id,
            on_demand,
        }
    }
}

/// A player fired a weapon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct WeaponFiredEvent {
    /// The player.
    pub client_id: ClientId,
    /// The number of the weapon, as the game numbers them (`1` is the gauntlet).
    pub weapon: i32,
}

impl WeaponFiredEvent {
    /// The event for a shot.
    #[must_use]
    pub fn new(client_id: ClientId, weapon: i32) -> Self {
        Self { client_id, weapon }
    }
}

/// A player got closer to an objective of the game mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ObjectiveEvent<'a> {
    /// The player.
    pub client_id: ClientId,
    /// What the player did, in the words of the game, for example a flag capture.
    pub kind: &'a str,
    /// How often the player did it in this game, including now.
    pub count: i32,
}

impl<'a> ObjectiveEvent<'a> {
    /// The event for a step toward an objective.
    #[must_use]
    pub fn new(client_id: ClientId, kind: &'a str, count: i32) -> Self {
        Self {
            client_id,
            kind,
            count,
        }
    }
}

/// A player earned a medal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MedalEvent<'a> {
    /// The player.
    pub client_id: ClientId,
    /// The medal, in the words of the game, for example `EXCELLENT`.
    pub medal: &'a str,
    /// How many of that medal the player has now.
    pub total: i32,
}

impl<'a> MedalEvent<'a> {
    /// The event for a medal.
    #[must_use]
    pub fn new(client_id: ClientId, medal: &'a str, total: i32) -> Self {
        Self {
            client_id,
            medal,
            total,
        }
    }
}

/// The status of a flag changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct FlagStatusEvent {
    /// The team the flag belongs to.
    pub team: Team,
    /// The status of the flag, as the game numbers it: at its base, carried, dropped.
    pub status: i32,
    /// The player who carries the flag, if somebody does.
    pub carrier: Option<ClientId>,
}

impl FlagStatusEvent {
    /// The event for a flag.
    #[must_use]
    pub fn new(team: Team, status: i32, carrier: Option<ClientId>) -> Self {
        Self {
            team,
            status,
            carrier,
        }
    }
}

/// A cvar changed its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CvarChangedEvent<'a> {
    /// The name of the cvar.
    pub name: &'a str,
    /// The value it had.
    pub old_value: &'a str,
    /// The value it has now.
    pub new_value: &'a str,
}

impl<'a> CvarChangedEvent<'a> {
    /// The event for a cvar that changed.
    #[must_use]
    pub fn new(name: &'a str, old_value: &'a str, new_value: &'a str) -> Self {
        Self {
            name,
            old_value,
            new_value,
        }
    }
}

/// A player picks an item up or touches one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ItemEvent<'a> {
    /// The player.
    pub client_id: ClientId,
    /// The entity of the item.
    pub entity_id: i32,
    /// The class of the item, for example `item_armor_body`.
    pub classname: &'a str,
}

impl<'a> ItemEvent<'a> {
    /// The event for an item.
    #[must_use]
    pub fn new(client_id: ClientId, entity_id: i32, classname: &'a str) -> Self {
        Self {
            client_id,
            entity_id,
            classname,
        }
    }
}

/// The server is told to change the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MapChangeEvent<'a> {
    /// The map that is asked for, as it was typed.
    pub map: &'a str,
    /// The factory that comes with it, if the command names one.
    pub factory: Option<&'a str>,
}

impl<'a> MapChangeEvent<'a> {
    /// The event for a change of the map.
    #[must_use]
    pub fn new(map: &'a str, factory: Option<&'a str>) -> Self {
        Self { map, factory }
    }
}

/// A client sent a command to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClientCommandEvent<'a> {
    /// The client.
    pub client_id: ClientId,
    /// The command with its arguments, for example `say hello`.
    pub command: &'a str,
}

impl<'a> ClientCommandEvent<'a> {
    /// The event for a command of a client.
    #[must_use]
    pub fn new(client_id: ClientId, command: &'a str) -> Self {
        Self { client_id, command }
    }
}

/// The server is about to send a command to a client, or to everybody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ServerCommandEvent<'a> {
    /// The client that gets it, `None` if every client does.
    pub client_id: Option<ClientId>,
    /// The command with its arguments.
    pub command: &'a str,
}

impl<'a> ServerCommandEvent<'a> {
    /// The event for a command of the server.
    #[must_use]
    pub fn new(client_id: Option<ClientId>, command: &'a str) -> Self {
        Self { client_id, command }
    }
}

/// The server is about to print a text on its console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConsolePrintEvent<'a> {
    /// The text.
    pub text: &'a str,
}

impl<'a> ConsolePrintEvent<'a> {
    /// The event for a text on the console.
    #[must_use]
    pub fn new(text: &'a str) -> Self {
        Self { text }
    }
}

/// The game is about to change a configstring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConfigstringEvent<'a> {
    /// The index of the configstring.
    pub index: u32,
    /// The value it is about to get.
    pub value: &'a str,
}

impl<'a> ConfigstringEvent<'a> {
    /// The event for a configstring.
    #[must_use]
    pub fn new(index: u32, value: &'a str) -> Self {
        Self { index, value }
    }
}

/// An administrator typed a command in the console of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct RconEvent<'a> {
    /// The command with its arguments.
    pub command: &'a str,
}

impl<'a> RconEvent<'a> {
    /// The event for a console command.
    #[must_use]
    pub fn new(command: &'a str) -> Self {
        Self { command }
    }
}

/// A player calls a vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct VoteCalledEvent<'a> {
    /// The player who calls the vote.
    pub caller: ClientId,
    /// What the vote is about, for example `map` or `kick`.
    pub vote: &'a str,
    /// The arguments of the vote, empty if it has none.
    pub args: &'a str,
}

impl<'a> VoteCalledEvent<'a> {
    /// The event for a call of a vote.
    #[must_use]
    pub fn new(caller: ClientId, vote: &'a str, args: &'a str) -> Self {
        Self { caller, vote, args }
    }
}

/// A player votes in the running vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct VoteEvent {
    /// The player.
    pub client_id: ClientId,
    /// Whether the player votes for the vote and not against it.
    pub yes: bool,
}

impl VoteEvent {
    /// The event for a vote of a player.
    #[must_use]
    pub fn new(client_id: ClientId, yes: bool) -> Self {
        Self { client_id, yes }
    }
}

/// A player wants to change the team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TeamSwitchAttemptEvent {
    /// The player.
    pub client_id: ClientId,
    /// The team the player plays in now.
    pub current: Team,
    /// The team the player asks for.
    pub target: TeamChoice,
}

impl TeamSwitchAttemptEvent {
    /// The event for a player who wants to change the team.
    #[must_use]
    pub fn new(client_id: ClientId, current: Team, target: TeamChoice) -> Self {
        Self {
            client_id,
            current,
            target,
        }
    }
}

/// The userinfo of a player changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct UserinfoEvent<'a> {
    /// The player.
    pub client_id: ClientId,
    /// The values that are new or differ, in the form of the userinfo: `\name\Anna\rate\25000`.
    pub changed: &'a str,
}

impl<'a> UserinfoEvent<'a> {
    /// The event for a change of the userinfo.
    #[must_use]
    pub fn new(client_id: ClientId, changed: &'a str) -> Self {
        Self { client_id, changed }
    }

    /// The changed values as pairs of key and value. A key without a value is left out.
    ///
    /// ```
    /// use shinqlx_plugin_api::{ClientId, UserinfoEvent};
    ///
    /// let event = UserinfoEvent::new(ClientId::new(1), r"\name\Anna\rate\25000");
    ///
    /// assert_eq!(
    ///     event.pairs().collect::<Vec<_>>(),
    ///     [("name", "Anna"), ("rate", "25000")]
    /// );
    /// ```
    pub fn pairs(&self) -> impl Iterator<Item = (&'a str, &'a str)> + use<'a> {
        let mut parts = self
            .changed
            .strip_prefix('\\')
            .unwrap_or(self.changed)
            .split('\\');
        core::iter::from_fn(move || {
            let key = parts.next().filter(|key| !key.is_empty())?;
            parts.next().map(|value| (key, value))
        })
    }
}

/// A vote started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct VoteStartedEvent<'a> {
    /// The player who called the vote, if the server saw the call.
    pub caller: Option<ClientId>,
    /// What the vote is about.
    pub vote: &'a str,
    /// The arguments of the vote, empty if it has none.
    pub args: &'a str,
}

impl<'a> VoteStartedEvent<'a> {
    /// The event for a vote that started.
    #[must_use]
    pub fn new(caller: Option<ClientId>, vote: &'a str, args: &'a str) -> Self {
        Self { caller, vote, args }
    }
}

/// The running vote ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct VoteEndedEvent<'a> {
    /// What the vote was about.
    pub vote: &'a str,
    /// The arguments of the vote, empty if it has none.
    pub args: &'a str,
    /// How many players voted for it.
    pub yes_votes: i32,
    /// How many players voted against it.
    pub no_votes: i32,
    /// Whether the vote passed.
    pub passed: bool,
}

impl<'a> VoteEndedEvent<'a> {
    /// The event for the end of a vote.
    #[must_use]
    pub fn new(vote: &'a str, args: &'a str, yes_votes: i32, no_votes: i32, passed: bool) -> Self {
        Self {
            vote,
            args,
            yes_votes,
            no_votes,
            passed,
        }
    }
}

/// A round of the game is about to start or starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct RoundEvent {
    /// The number of the round in the game, counted from one.
    pub round: i32,
}

impl RoundEvent {
    /// The event for a round.
    #[must_use]
    pub fn new(round: i32) -> Self {
        Self { round }
    }
}

/// A new map is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MapEvent<'a> {
    /// The name of the map.
    pub map: &'a str,
    /// The factory the server runs on it, empty if the cvar is not set.
    pub factory: &'a str,
}

impl<'a> MapEvent<'a> {
    /// The event for a map that was loaded.
    #[must_use]
    pub fn new(map: &'a str, factory: &'a str) -> Self {
        Self { map, factory }
    }
}

/// A match starts, as the stats of the game report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct GameStartEvent<'a> {
    /// The name of the map.
    pub map: &'a str,
    /// The factory of the game.
    pub factory: &'a str,
    /// The data of the stats message as JSON text, with everything else the game tells about the
    /// match, for example `MATCH_GUID`, `GAME_TYPE` and `PLAYERS`.
    pub json: &'a str,
}

impl<'a> GameStartEvent<'a> {
    /// The event for the start of a match.
    #[must_use]
    pub fn new(map: &'a str, factory: &'a str, json: &'a str) -> Self {
        Self { map, factory, json }
    }
}

/// A round is over, as the stats of the game report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct RoundEndEvent<'a> {
    /// The number of the round.
    pub round: i32,
    /// The team that won the round, `None` if no team won it.
    pub team_won: Option<Team>,
    /// The data of the stats message as JSON text, for example `TIME` and `MATCH_GUID`.
    pub json: &'a str,
}

impl<'a> RoundEndEvent<'a> {
    /// The event for the end of a round.
    #[must_use]
    pub fn new(round: i32, team_won: Option<Team>, json: &'a str) -> Self {
        Self {
            round,
            team_won,
            json,
        }
    }
}

/// A match is over, as the stats of the game report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct GameEndEvent<'a> {
    /// Whether the match was aborted.
    pub aborted: bool,
    /// The name of the map.
    pub map: &'a str,
    /// The message of the game about why the match ended.
    pub exit_message: &'a str,
    /// The data of the stats message as JSON text, with the scores (`TSCORE0` for red and `TSCORE1`
    /// for blue in team modes) and everything else the game tells about the match.
    pub json: &'a str,
}

impl<'a> GameEndEvent<'a> {
    /// The event for the end of a match.
    #[must_use]
    pub fn new(aborted: bool, map: &'a str, exit_message: &'a str, json: &'a str) -> Self {
        Self {
            aborted,
            map,
            exit_message,
            json,
        }
    }
}

/// A player went to another team, as the stats of the game report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct TeamSwitchEvent {
    /// The player.
    pub client_id: ClientId,
    /// The team the player left.
    pub old_team: Team,
    /// The team the player joined.
    pub new_team: Team,
}

impl TeamSwitchEvent {
    /// The event for a player who went to another team.
    #[must_use]
    pub fn new(client_id: ClientId, old_team: Team, new_team: Team) -> Self {
        Self {
            client_id,
            old_team,
            new_team,
        }
    }
}

/// A stats message of the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct StatsEvent<'a> {
    /// The type of the message, for example `PLAYER_MEDAL`.
    pub kind: &'a str,
    /// The whole message as JSON text, with its `TYPE` and its `DATA`.
    pub json: &'a str,
}

impl<'a> StatsEvent<'a> {
    /// The event for a stats message.
    #[must_use]
    pub fn new(kind: &'a str, json: &'a str) -> Self {
        Self { kind, json }
    }
}

/// A recording of the match is finished and described, which the server does only if it is built
/// with the feature `demo-recording`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct DemoFinishedEvent<'a> {
    /// The file name of the recording without its extension, which identifies it.
    pub name: &'a str,
    /// The path of the recording on the server.
    pub path: &'a str,
    /// Whether a match was played, not only the warmup.
    pub match_played: bool,
    /// The recording as JSON text: its `name`, `path` and `size` in bytes and the `sidecar`, which
    /// holds the map, the factory, the times, the players, the result, the scores and the findings
    /// of the review.
    pub json: &'a str,
}

impl<'a> DemoFinishedEvent<'a> {
    /// The event for a finished recording.
    #[must_use]
    pub fn new(name: &'a str, path: &'a str, match_played: bool, json: &'a str) -> Self {
        Self {
            name,
            path,
            match_played,
            json,
        }
    }
}

/// A command of a player is about to run: one that a plugin registered here, or one of a Python
/// plugin. A plugin only sees it; the command is stopped by the plugin that owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct CommandEvent<'a> {
    /// The player that typed the command.
    pub caller: ClientId,
    /// The first name of the command, as the plugin that owns it names it.
    pub name: &'a str,
    /// What the player typed, with the name of the command and its arguments.
    pub message: &'a str,
}

impl<'a> CommandEvent<'a> {
    /// The event for a command of a player.
    #[must_use]
    pub fn new(caller: ClientId, name: &'a str, message: &'a str) -> Self {
        Self {
            caller,
            name,
            message,
        }
    }
}

#[cfg(test)]
mod events_tests {
    use pretty_assertions::assert_eq;

    use super::{
        ClientCommandEvent, ClientEvent, CommandEvent, ConfigstringEvent, ConsolePrintEvent,
        CvarChangedEvent, FlagStatusEvent, ItemEvent, KamikazeExplodeEvent, MapChangeEvent,
        MedalEvent, ObjectiveEvent, RconEvent, ServerCommandEvent, TextVerdict, Verdict,
        WeaponFiredEvent,
    };
    use crate::types::{ClientId, Team};

    #[test]
    fn the_events_keep_what_they_are_given() {
        let id = ClientId::new(4);

        assert_eq!(ClientEvent::new(id).client_id, id);
        let kamikaze = KamikazeExplodeEvent::new(id, true);
        assert_eq!((kamikaze.client_id, kamikaze.on_demand), (id, true));
        let shot = WeaponFiredEvent::new(id, 7);
        assert_eq!((shot.client_id, shot.weapon), (id, 7));
        let command = CommandEvent::new(id, "kills", "!kills now");
        assert_eq!(
            (command.caller, command.name, command.message),
            (id, "kills", "!kills now")
        );
        let objective = ObjectiveEvent::new(id, "CAPTURE", 3);
        assert_eq!((objective.kind, objective.count), ("CAPTURE", 3));
        let medal = MedalEvent::new(id, "EXCELLENT", 2);
        assert_eq!((medal.medal, medal.total), ("EXCELLENT", 2));
        let flag = FlagStatusEvent::new(Team::Red, 1, Some(id));
        assert_eq!(
            (flag.team, flag.status, flag.carrier),
            (Team::Red, 1, Some(id))
        );
        let cvar = CvarChangedEvent::new("g_gravity", "800", "400");
        assert_eq!(
            (cvar.name, cvar.old_value, cvar.new_value),
            ("g_gravity", "800", "400")
        );
        let item = ItemEvent::new(id, 90, "item_armor_body");
        assert_eq!(
            (item.client_id, item.entity_id, item.classname),
            (id, 90, "item_armor_body")
        );
        let map = MapChangeEvent::new("campgrounds", Some("ca"));
        assert_eq!((map.map, map.factory), ("campgrounds", Some("ca")));
        let client_command = ClientCommandEvent::new(id, "team red");
        assert_eq!(
            (client_command.client_id, client_command.command),
            (id, "team red")
        );
        let server_command = ServerCommandEvent::new(None, "print \"hi\"");
        assert_eq!(
            (server_command.client_id, server_command.command),
            (None, "print \"hi\"")
        );
        assert_eq!(ConsolePrintEvent::new("text").text, "text");
        let configstring = ConfigstringEvent::new(3, "value");
        assert_eq!((configstring.index, configstring.value), (3, "value"));
        assert_eq!(RconEvent::new("status").command, "status");
    }

    #[test]
    fn what_is_not_decided_goes_on() {
        assert_eq!(Verdict::default(), Verdict::Allow);
        assert_eq!(TextVerdict::default(), TextVerdict::Pass);
    }
}

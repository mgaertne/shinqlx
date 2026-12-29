//! The events a plugin reacts to, and the plugin itself.

use crate::events::{
    ClientCommandEvent, ClientEvent, CommandEvent, ConfigstringEvent, ConsolePrintEvent,
    CvarChangedEvent, DemoFinishedEvent, FlagStatusEvent, GameEndEvent, GameStartEvent, ItemEvent,
    KamikazeExplodeEvent, MapChangeEvent, MapEvent, MedalEvent, ObjectiveEvent, RconEvent,
    RoundEndEvent, RoundEvent, ServerCommandEvent, StatsEvent, TeamSwitchAttemptEvent,
    TeamSwitchEvent, TextVerdict, UserinfoEvent, Verdict, VoteCalledEvent, VoteEndedEvent,
    VoteEvent, VoteStartedEvent, WeaponFiredEvent,
};
use crate::host::Host;
use crate::types::{ChatScope, ClientId, MeansOfDeath};

/// A player said something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ChatEvent<'a> {
    /// The player that spoke.
    pub client_id: ClientId,
    /// Who the message is meant for.
    pub scope: ChatScope,
    /// What the player said.
    pub message: &'a str,
}

impl<'a> ChatEvent<'a> {
    /// The event for a message of the player.
    #[must_use]
    pub fn new(client_id: ClientId, scope: ChatScope, message: &'a str) -> Self {
        Self {
            client_id,
            scope,
            message,
        }
    }
}

/// Who is behind a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ClientKind {
    /// A player.
    #[default]
    Human,
    /// A bot of the server.
    Bot,
}

/// A client wants to connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConnectEvent {
    /// The slot the client would get.
    pub client_id: ClientId,
    /// Whether the client is a player or a bot.
    pub kind: ClientKind,
}

impl ConnectEvent {
    /// The event for a client that wants to connect.
    #[must_use]
    pub fn new(client_id: ClientId, kind: ClientKind) -> Self {
        Self { client_id, kind }
    }
}

/// A client left the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct DisconnectEvent<'a> {
    /// The slot the client had.
    pub client_id: ClientId,
    /// Why the client left.
    pub reason: &'a str,
}

impl<'a> DisconnectEvent<'a> {
    /// The event for a client that left.
    #[must_use]
    pub fn new(client_id: ClientId, reason: &'a str) -> Self {
        Self { client_id, reason }
    }
}

/// How a game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum GameStart {
    /// A new map is loaded.
    #[default]
    NewMap,
    /// The running map starts again.
    Restart,
}

/// A game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewGameEvent {
    /// Whether the running map restarts or a new map is loaded.
    pub start: GameStart,
}

impl NewGameEvent {
    /// The event for a new game.
    #[must_use]
    pub fn new(start: GameStart) -> Self {
        Self { start }
    }
}

/// A player was hurt. The hit has happened already, so a plugin sees it and cannot change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct DamageEvent {
    /// The player who was hurt.
    pub target: ClientId,
    /// The player who did it, `None` for damage from the world, for example lava.
    pub attacker: Option<ClientId>,
    /// The damage that was inflicted, before armor took its share.
    pub amount: i32,
    /// The `DAMAGE_*` flags of the game.
    pub flags: i32,
    /// What did the damage.
    pub cause: MeansOfDeath,
}

impl DamageEvent {
    /// The event for a hit on a player.
    #[must_use]
    pub fn new(
        target: ClientId,
        attacker: Option<ClientId>,
        amount: i32,
        flags: i32,
        cause: MeansOfDeath,
    ) -> Self {
        Self {
            target,
            attacker,
            amount,
            flags,
            cause,
        }
    }
}

/// How a player died.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DeathKind {
    /// Another player killed them.
    Kill,
    /// A player of their own team killed them.
    TeamKill,
    /// They killed themselves.
    Suicide,
    /// The world killed them, for example lava or a fall.
    World,
}

/// A player died.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct DeathEvent<'a> {
    /// The player who died.
    pub victim: ClientId,
    /// The player who killed them. `None` for deaths by the world, and if the killer has left the
    /// server in the meantime.
    pub killer: Option<ClientId>,
    /// What killed them, as the stats of the game name it, for example `ROCKET` or `LAVA`.
    pub cause: &'a str,
    /// How they died.
    pub kind: DeathKind,
}

impl<'a> DeathEvent<'a> {
    /// The event for the death of a player.
    #[must_use]
    pub fn new(
        victim: ClientId,
        killer: Option<ClientId>,
        cause: &'a str,
        kind: DeathKind,
    ) -> Self {
        Self {
            victim,
            killer,
            cause,
            kind,
        }
    }
}

/// What a plugin decides about a chat message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ChatVerdict {
    /// The message goes on.
    #[default]
    Allow,
    /// The message is dropped.
    Block,
}

/// What a plugin decides about a client that wants to connect.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
#[non_exhaustive]
pub enum ConnectVerdict {
    /// The client may connect.
    #[default]
    Allow,
    /// The client is turned away, with the reason it is shown.
    Reject(String),
}

/// A plugin that is written in Rust.
///
/// Every method but [`name`](Plugin::name) has a default that does nothing, so a plugin implements
/// the events it cares about. The methods take `&self` because the server may call them from more
/// than one place; a plugin that keeps state guards it with a mutex or an atomic.
///
/// A plugin that turns bots away:
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{ClientId, ClientKind, ConnectEvent, ConnectVerdict, Host, Plugin};
///
/// struct NoBots;
///
/// impl Plugin for NoBots {
///     fn name(&self) -> &str {
///         "no_bots"
///     }
///
///     fn client_connect(&self, _host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
///         match event.kind {
///             ClientKind::Bot => ConnectVerdict::Reject("no bots on this server".to_owned()),
///             _ => ConnectVerdict::Allow,
///         }
///     }
/// }
///
/// let host = MemoryHost::default();
/// let bot = ConnectEvent::new(ClientId::new(3), ClientKind::Bot);
/// let human = ConnectEvent::new(ClientId::new(4), ClientKind::Human);
///
/// assert_eq!(
///     NoBots.client_connect(&host, &bot),
///     ConnectVerdict::Reject("no bots on this server".to_owned())
/// );
/// assert_eq!(NoBots.client_connect(&host, &human), ConnectVerdict::Allow);
/// ```
pub trait Plugin: Send + Sync {
    /// The name of the plugin, as it shows in the logs. Without an own definition it is the name of the
    /// type, without its path.
    fn name(&self) -> &str {
        let name = core::any::type_name::<Self>();
        name.rsplit("::").next().unwrap_or(name)
    }

    /// The plugin is loaded and the server is ready. A plugin registers its commands here.
    fn init(&self, host: &dyn Host) {
        let _ = host;
    }

    /// A player said something.
    fn chat(&self, host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
        let _ = (host, event);
        ChatVerdict::Allow
    }

    /// A client wants to connect.
    fn client_connect(&self, host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
        let _ = (host, event);
        ConnectVerdict::Allow
    }

    /// A client left the server.
    fn client_disconnect(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
        let _ = (host, event);
    }

    /// A game starts.
    fn new_game(&self, host: &dyn Host, event: &NewGameEvent) {
        let _ = (host, event);
    }

    /// A player was hurt. The server raises this for every hit, so keep the method short.
    fn damage(&self, host: &dyn Host, event: &DamageEvent) {
        let _ = (host, event);
    }

    /// A player died. Follows from the stats of the game, a frame after the death.
    fn death(&self, host: &dyn Host, event: &DeathEvent<'_>) {
        let _ = (host, event);
    }

    /// A player killed another player; follows `death` for the deaths that have a killer.
    fn kill(&self, host: &dyn Host, event: &DeathEvent<'_>) {
        let _ = (host, event);
    }

    /// A server frame starts, about 125 times a second. Keep the method very short.
    fn frame(&self, host: &dyn Host) {
        let _ = host;
    }

    /// A player finished loading the map.
    fn client_loaded(&self, host: &dyn Host, event: &ClientEvent) {
        let _ = (host, event);
    }

    /// A player spawned.
    fn client_spawn(&self, host: &dyn Host, event: &ClientEvent) {
        let _ = (host, event);
    }

    /// A player used a kamikaze.
    fn kamikaze_use(&self, host: &dyn Host, event: &ClientEvent) {
        let _ = (host, event);
    }

    /// A kamikaze exploded.
    fn kamikaze_explode(&self, host: &dyn Host, event: &KamikazeExplodeEvent) {
        let _ = (host, event);
    }

    /// A player fired a weapon. Keep the method short, because players fire a lot.
    fn weapon_fired(&self, host: &dyn Host, event: &WeaponFiredEvent) {
        let _ = (host, event);
    }

    /// A player got closer to an objective of the game mode.
    fn objective(&self, host: &dyn Host, event: &ObjectiveEvent<'_>) {
        let _ = (host, event);
    }

    /// A player earned a medal.
    fn medal(&self, host: &dyn Host, event: &MedalEvent<'_>) {
        let _ = (host, event);
    }

    /// The status of a flag changed.
    fn flag_status(&self, host: &dyn Host, event: &FlagStatusEvent) {
        let _ = (host, event);
    }

    /// A cvar changed its value.
    fn cvar_changed(&self, host: &dyn Host, event: &CvarChangedEvent<'_>) {
        let _ = (host, event);
    }

    /// A player picked an item up.
    fn item_pickup(&self, host: &dyn Host, event: &ItemEvent<'_>) {
        let _ = (host, event);
    }

    /// A player touches an item; [`Verdict::Block`] keeps the player from picking it up.
    fn item_touch(&self, host: &dyn Host, event: &ItemEvent<'_>) -> Verdict {
        let _ = (host, event);
        Verdict::Allow
    }

    /// The server is told to change the map, before the engine looks for it;
    /// [`Verdict::Block`] keeps the engine from changing it.
    fn map_change_attempt(&self, host: &dyn Host, event: &MapChangeEvent<'_>) -> Verdict {
        let _ = (host, event);
        Verdict::Allow
    }

    /// A scan of the maps finished and its catalog can be read.
    fn catalog_ready(&self, host: &dyn Host) {
        let _ = host;
    }

    /// A client sent a command to the server. The text can be dropped or replaced.
    fn client_command(&self, host: &dyn Host, event: &ClientCommandEvent<'_>) -> TextVerdict {
        let _ = (host, event);
        TextVerdict::Pass
    }

    /// The server is about to send a command to a client, or to everybody. The text can be dropped
    /// or replaced.
    fn server_command(&self, host: &dyn Host, event: &ServerCommandEvent<'_>) -> TextVerdict {
        let _ = (host, event);
        TextVerdict::Pass
    }

    /// The server is about to print a text on its console. The text can be dropped or replaced.
    /// Keep the method short, because the server prints a lot.
    fn console_print(&self, host: &dyn Host, event: &ConsolePrintEvent<'_>) -> TextVerdict {
        let _ = (host, event);
        TextVerdict::Pass
    }

    /// The game is about to change a configstring. The value can be dropped or replaced.
    fn set_configstring(&self, host: &dyn Host, event: &ConfigstringEvent<'_>) -> TextVerdict {
        let _ = (host, event);
        TextVerdict::Pass
    }

    /// An administrator typed a command in the console of the server.
    fn rcon(&self, host: &dyn Host, event: &RconEvent<'_>) {
        let _ = (host, event);
    }

    /// A player calls a vote; [`Verdict::Block`] drops the call. Only calls that the server
    /// accepts as a start of a vote come here, that is when no vote is running.
    fn vote_called(&self, host: &dyn Host, event: &VoteCalledEvent<'_>) -> Verdict {
        let _ = (host, event);
        Verdict::Allow
    }

    /// A player votes in the running vote; [`Verdict::Block`] drops the vote.
    fn vote(&self, host: &dyn Host, event: &VoteEvent) -> Verdict {
        let _ = (host, event);
        Verdict::Allow
    }

    /// A player asks for another team than the current one; [`Verdict::Block`] keeps the player
    /// where they are.
    fn team_switch_attempt(&self, host: &dyn Host, event: &TeamSwitchAttemptEvent) -> Verdict {
        let _ = (host, event);
        Verdict::Allow
    }

    /// The userinfo of a player changes; [`TextVerdict::Swallow`] drops the change and
    /// [`TextVerdict::Replace`] carries the changed values instead, in the form of the userinfo:
    /// `\name\Anna\rate\25000`. A key that the userinfo does not have yet is added.
    fn userinfo(&self, host: &dyn Host, event: &UserinfoEvent<'_>) -> TextVerdict {
        let _ = (host, event);
        TextVerdict::Pass
    }

    /// A vote started.
    fn vote_started(&self, host: &dyn Host, event: &VoteStartedEvent<'_>) {
        let _ = (host, event);
    }

    /// The running vote ended.
    fn vote_ended(&self, host: &dyn Host, event: &VoteEndedEvent<'_>) {
        let _ = (host, event);
    }

    /// The countdown before the game starts.
    fn game_countdown(&self, host: &dyn Host) {
        let _ = host;
    }

    /// The countdown before a round starts.
    fn round_countdown(&self, host: &dyn Host, event: &RoundEvent) {
        let _ = (host, event);
    }

    /// A round starts.
    fn round_start(&self, host: &dyn Host, event: &RoundEvent) {
        let _ = (host, event);
    }

    /// A new map is loaded. A restart of the map does not come here, it comes as a
    /// [`NewGameEvent`] with [`GameStart::Restart`].
    fn map(&self, host: &dyn Host, event: &MapEvent<'_>) {
        let _ = (host, event);
    }

    /// A match starts, as the stats of the game report it. They arrive in the frame after the
    /// start.
    fn game_start(&self, host: &dyn Host, event: &GameStartEvent<'_>) {
        let _ = (host, event);
    }

    /// A round is over, as the stats of the game report it.
    fn round_end(&self, host: &dyn Host, event: &RoundEndEvent<'_>) {
        let _ = (host, event);
    }

    /// A match that started is over, as the stats of the game report it.
    fn game_end(&self, host: &dyn Host, event: &GameEndEvent<'_>) {
        let _ = (host, event);
    }

    /// A player went to another team, as the stats of the game report it. The player is already
    /// in the new team; to keep a player out of a team, use [`Plugin::team_switch_attempt`].
    fn team_switch(&self, host: &dyn Host, event: &TeamSwitchEvent) {
        let _ = (host, event);
    }

    /// A stats message of the game, one of the types that the game reports, such as
    /// `PLAYER_MEDAL` or `PLAYER_STATS`. The server sends many of them at the end of a match, so
    /// keep the method short.
    fn stats(&self, host: &dyn Host, event: &StatsEvent<'_>) {
        let _ = (host, event);
    }

    /// A recording of the match is finished and described. Only a server built with the feature
    /// `demo-recording` records, and only one that records tells this.
    fn demo_finished(&self, host: &dyn Host, event: &DemoFinishedEvent<'_>) {
        let _ = (host, event);
    }

    /// A command of a player is about to run, whoever owns the command. The plugin only watches; the
    /// command runs or stops by the rules of its owner.
    fn command(&self, host: &dyn Host, event: &CommandEvent<'_>) {
        let _ = (host, event);
    }
}

#[cfg(test)]
mod plugin_tests {
    use pretty_assertions::assert_eq;

    use super::{
        ChatEvent, ChatVerdict, ClientKind, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent,
        DeathKind, DisconnectEvent, GameStart, NewGameEvent, Plugin,
    };
    use crate::events::{
        ClientCommandEvent, ClientEvent, CommandEvent, ConfigstringEvent, ConsolePrintEvent,
        CvarChangedEvent, DemoFinishedEvent, FlagStatusEvent, GameEndEvent, GameStartEvent,
        ItemEvent, KamikazeExplodeEvent, MapChangeEvent, MapEvent, MedalEvent, ObjectiveEvent,
        RconEvent, RoundEndEvent, RoundEvent, ServerCommandEvent, StatsEvent,
        TeamSwitchAttemptEvent, TeamSwitchEvent, TextVerdict, UserinfoEvent, Verdict,
        VoteCalledEvent, VoteEndedEvent, VoteEvent, VoteStartedEvent, WeaponFiredEvent,
    };
    use crate::testing::MemoryHost;
    use crate::types::{ChatScope, ClientId, MeansOfDeath, Team, TeamChoice};

    struct Quiet;

    impl Plugin for Quiet {
        fn name(&self) -> &str {
            "quiet"
        }
    }

    struct Unnamed;

    impl Plugin for Unnamed {}

    #[test]
    fn a_plugin_without_a_name_is_named_after_its_type() {
        assert_eq!(Unnamed.name(), "Unnamed");
        assert_eq!(Quiet.name(), "quiet");
    }

    #[test]
    fn a_plugin_that_implements_nothing_lets_everything_go_on() {
        let host = MemoryHost::default();
        let id = ClientId::new(1);

        Quiet.init(&host);
        Quiet.client_disconnect(&host, &DisconnectEvent::new(id, "bye"));
        Quiet.new_game(&host, &NewGameEvent::new(GameStart::Restart));
        let damage = DamageEvent::new(id, None, 10, 0, MeansOfDeath::Lava);
        Quiet.damage(&host, &damage);
        let death = DeathEvent::new(id, Some(id), "ROCKET", DeathKind::Kill);
        Quiet.death(&host, &death);
        Quiet.kill(&host, &death);

        assert_eq!(Quiet.name(), "quiet");
        assert_eq!(
            Quiet.chat(&host, &ChatEvent::new(id, ChatScope::Team, "hi")),
            ChatVerdict::Allow
        );
        assert_eq!(
            Quiet.client_connect(&host, &ConnectEvent::new(id, ClientKind::Human)),
            ConnectVerdict::Allow
        );
    }

    #[test]
    fn a_plugin_that_implements_nothing_lets_the_game_events_go_on() {
        let host = MemoryHost::default();
        let id = ClientId::new(1);
        let client = ClientEvent::new(id);
        let item = ItemEvent::new(id, 3, "item_health");

        Quiet.frame(&host);
        Quiet.client_loaded(&host, &client);
        Quiet.client_spawn(&host, &client);
        Quiet.kamikaze_use(&host, &client);
        Quiet.kamikaze_explode(&host, &KamikazeExplodeEvent::new(id, false));
        Quiet.weapon_fired(&host, &WeaponFiredEvent::new(id, 5));
        Quiet.objective(&host, &ObjectiveEvent::new(id, "CAPTURE", 1));
        Quiet.medal(&host, &MedalEvent::new(id, "EXCELLENT", 1));
        Quiet.flag_status(&host, &FlagStatusEvent::new(Team::Red, 0, None));
        Quiet.cvar_changed(&host, &CvarChangedEvent::new("g_gravity", "800", "400"));
        Quiet.item_pickup(&host, &item);
        Quiet.catalog_ready(&host);
        Quiet.rcon(&host, &RconEvent::new("status"));

        assert_eq!(Quiet.item_touch(&host, &item), Verdict::Allow);
        assert_eq!(
            Quiet.map_change_attempt(&host, &MapChangeEvent::new("campgrounds", None)),
            Verdict::Allow
        );
        assert_eq!(
            Quiet.client_command(&host, &ClientCommandEvent::new(id, "team red")),
            TextVerdict::Pass
        );
        assert_eq!(
            Quiet.server_command(&host, &ServerCommandEvent::new(None, "cp \"hi\"")),
            TextVerdict::Pass
        );
        assert_eq!(
            Quiet.console_print(&host, &ConsolePrintEvent::new("text")),
            TextVerdict::Pass
        );
        assert_eq!(
            Quiet.set_configstring(&host, &ConfigstringEvent::new(3, "value")),
            TextVerdict::Pass
        );
    }

    #[test]
    fn a_plugin_that_implements_nothing_lets_the_derived_events_go_on() {
        let host = MemoryHost::default();
        let id = ClientId::new(1);
        let round = RoundEvent::new(2);

        Quiet.vote_started(&host, &VoteStartedEvent::new(Some(id), "map", "ca"));
        Quiet.vote_ended(
            &host,
            &VoteEndedEvent::new("map", "campgrounds", 3, 1, true),
        );
        Quiet.game_countdown(&host);
        Quiet.round_countdown(&host, &round);
        Quiet.round_start(&host, &round);
        Quiet.map(&host, &MapEvent::new("campgrounds", "ca"));

        assert_eq!(
            Quiet.vote_called(&host, &VoteCalledEvent::new(id, "map", "ca")),
            Verdict::Allow
        );
        assert_eq!(Quiet.vote(&host, &VoteEvent::new(id, true)), Verdict::Allow);
        assert_eq!(
            Quiet.team_switch_attempt(
                &host,
                &TeamSwitchAttemptEvent::new(id, Team::Free, TeamChoice::Any)
            ),
            Verdict::Allow
        );
        assert_eq!(
            Quiet.userinfo(&host, &UserinfoEvent::new(id, "\\name\\Anna")),
            TextVerdict::Pass
        );
    }

    #[test]
    fn a_plugin_that_implements_nothing_lets_the_stats_events_go_on() {
        let host = MemoryHost::default();
        let id = ClientId::new(1);

        Quiet.game_start(&host, &GameStartEvent::new("campgrounds", "ca", "{}"));
        Quiet.round_end(&host, &RoundEndEvent::new(2, Some(Team::Red), "{}"));
        Quiet.game_end(
            &host,
            &GameEndEvent::new(false, "campgrounds", "done", "{}"),
        );
        Quiet.team_switch(
            &host,
            &TeamSwitchEvent::new(id, Team::Spectator, Team::Blue),
        );
        Quiet.stats(&host, &StatsEvent::new("PLAYER_MEDAL", "{}"));
        Quiet.command(&host, &CommandEvent::new(id, "kills", "!kills"));
        Quiet.demo_finished(
            &host,
            &DemoFinishedEvent::new("ca-1", "/demos/ca-1.sqx", true, "{}"),
        );
    }

    #[test]
    fn the_stats_events_keep_what_they_are_given() {
        let id = ClientId::new(2);

        let start = GameStartEvent::new("campgrounds", "ca", r#"{"MAP":"campgrounds"}"#);
        let round = RoundEndEvent::new(4, None, "{}");
        let end = GameEndEvent::new(true, "campgrounds", "done", "{}");
        let switch = TeamSwitchEvent::new(id, Team::Red, Team::Free);
        let stats = StatsEvent::new("PLAYER_DEATH", "{}");
        let demo = DemoFinishedEvent::new("ca-1", "/demos/ca-1.sqx", false, "{}");

        assert_eq!(
            (demo.name, demo.path, demo.match_played, demo.json),
            ("ca-1", "/demos/ca-1.sqx", false, "{}")
        );
        assert_eq!(
            (start.map, start.factory, start.json),
            ("campgrounds", "ca", r#"{"MAP":"campgrounds"}"#)
        );
        assert_eq!((round.round, round.team_won, round.json), (4, None, "{}"));
        assert_eq!(
            (end.aborted, end.map, end.exit_message, end.json),
            (true, "campgrounds", "done", "{}")
        );
        assert_eq!(
            (switch.client_id, switch.old_team, switch.new_team),
            (id, Team::Red, Team::Free)
        );
        assert_eq!((stats.kind, stats.json), ("PLAYER_DEATH", "{}"));
    }

    #[test]
    fn the_derived_events_keep_what_they_are_given() {
        let id = ClientId::new(2);

        let called = VoteCalledEvent::new(id, "kick", "Anna");
        let vote = VoteEvent::new(id, false);
        let attempt = TeamSwitchAttemptEvent::new(id, Team::Red, TeamChoice::Team(Team::Blue));
        let started = VoteStartedEvent::new(None, "shuffle", "");
        let map = MapEvent::new("campgrounds", "ca");

        assert_eq!(
            (called.caller, called.vote, called.args),
            (id, "kick", "Anna")
        );
        assert_eq!((vote.client_id, vote.yes), (id, false));
        assert_eq!(
            (attempt.client_id, attempt.current, attempt.target),
            (id, Team::Red, TeamChoice::Team(Team::Blue))
        );
        assert_eq!(
            (started.caller, started.vote, started.args),
            (None, "shuffle", "")
        );
        assert_eq!((map.map, map.factory), ("campgrounds", "ca"));
        assert_eq!(RoundEvent::new(3).round, 3);
        assert!(VoteEndedEvent::new("map", "campgrounds", 3, 1, true).passed);
    }

    #[test]
    fn the_userinfo_event_reads_the_changed_values_as_pairs() {
        let id = ClientId::new(2);

        let event = UserinfoEvent::new(id, "\\name\\Anna\\rate\\25000\\odd");
        let empty = UserinfoEvent::new(id, "");

        assert_eq!(event.client_id, id);
        assert_eq!(
            event.pairs().collect::<Vec<_>>(),
            [("name", "Anna"), ("rate", "25000")]
        );
        assert_eq!(empty.pairs().count(), 0);
    }

    #[test]
    fn the_events_keep_what_they_are_given() {
        let id = ClientId::new(2);

        let chat = ChatEvent::new(id, ChatScope::Everybody, "hello");
        let connect = ConnectEvent::new(id, ClientKind::Bot);
        let disconnect = DisconnectEvent::new(id, "timeout");
        let game = NewGameEvent::new(GameStart::NewMap);

        assert_eq!(
            (chat.client_id, chat.scope, chat.message),
            (id, ChatScope::Everybody, "hello")
        );
        assert_eq!((connect.client_id, connect.kind), (id, ClientKind::Bot));
        assert_eq!((disconnect.client_id, disconnect.reason), (id, "timeout"));
        assert_eq!(game.start, GameStart::NewMap);
        assert_eq!(ClientKind::default(), ClientKind::Human);
        assert_eq!(GameStart::default(), GameStart::NewMap);
    }

    #[test]
    fn the_damage_and_death_events_keep_what_they_are_given() {
        let target = ClientId::new(2);
        let attacker = ClientId::new(5);

        let damage = DamageEvent::new(target, Some(attacker), 40, 4, MeansOfDeath::RocketSplash);
        let death = DeathEvent::new(target, Some(attacker), "ROCKET", DeathKind::TeamKill);

        assert_eq!(
            (
                damage.target,
                damage.attacker,
                damage.amount,
                damage.flags,
                damage.cause
            ),
            (target, Some(attacker), 40, 4, MeansOfDeath::RocketSplash)
        );
        assert_eq!(
            (death.victim, death.killer, death.cause, death.kind),
            (target, Some(attacker), "ROCKET", DeathKind::TeamKill)
        );
        assert_eq!(MeansOfDeath::default(), MeansOfDeath::Unknown);
    }
}

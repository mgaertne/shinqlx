//! Commands that players type in the chat or the console and that a plugin answers.

use core::error::Error;
use core::fmt;

use crate::arguments::{Arguments, Failure};
use crate::host::Host;
use crate::targets::{
    RecentDepartures, Resolution, resolve_reporting, resolve_with_departures_reporting,
};
use crate::types::ClientId;

/// Where a command was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Channel {
    /// The chat of everybody.
    Chat,
    /// The team chat of the red team.
    RedTeamChat,
    /// The team chat of the blue team.
    BlueTeamChat,
    /// The team chat of the free team.
    FreeChat,
    /// The team chat of the spectators.
    SpectatorChat,
    /// A private message to one player.
    Tell,
    /// The console of the server, such as rcon.
    Console,
    /// A command that a client sent to the server.
    ClientCommand,
}

/// The order in which commands are tried, the highest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[non_exhaustive]
pub enum Priority {
    /// Tried first.
    Highest,
    /// Tried before the normal ones.
    High,
    /// The default.
    #[default]
    Normal,
    /// Tried after the normal ones.
    Low,
    /// Tried last.
    Lowest,
}

/// What a command is called, where it runs and who may run it.
///
/// The command that a plugin registers answers in the channel the player used:
///
/// ```
/// use std::sync::Arc;
///
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{Channel, ClientId, CommandContext, CommandOutcome, CommandSpec, Host};
///
/// let host = MemoryHost::default();
/// let spec = CommandSpec::new(["echo", "say_back"])
///     .with_permission(0)
///     .with_usage("echo <text>");
/// let handler = |context: &CommandContext<'_>| {
///     context.reply(&context.words()[1..].join(" "));
///     CommandOutcome::Done
/// };
/// host.register_command(spec, Arc::new(handler)).expect("the name is free");
///
/// let run = host
///     .run_command(ClientId::new(1), Channel::Chat, "!echo hello world")
///     .expect("the command is registered");
/// assert_eq!(run.replies, ["hello world"]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CommandSpec {
    /// The name of the command and its aliases.
    pub names: Vec<String>,
    /// The permission level a player needs, `0` for everybody. The server can change it with the
    /// cvar `qlx_perm_<name>`.
    pub permission: i32,
    /// The channels the command runs in, empty for all of them.
    pub channels: Vec<Channel>,
    /// The channels the command does not run in.
    pub exclude_channels: Vec<Channel>,
    /// Whether a client command goes on to the game after the command ran.
    pub client_cmd_pass: bool,
    /// The permission level a player needs to run the command as a client command. The server can
    /// change it with the cvar `qlx_ccmd_perm_<name>`.
    pub client_cmd_perm: i32,
    /// Whether the name needs the command prefix, `!` unless the server changed it.
    pub prefix: bool,
    /// The usage that is shown when the command answers with [`CommandOutcome::Usage`].
    pub usage: String,
    /// When the command is tried in relation to the others.
    pub priority: Priority,
}

impl CommandSpec {
    /// A command for everybody in every channel, with the command prefix and normal priority.
    #[must_use]
    pub fn new(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
            permission: 0,
            channels: Vec::new(),
            exclude_channels: Vec::new(),
            client_cmd_pass: false,
            client_cmd_perm: 5,
            prefix: true,
            usage: String::new(),
            priority: Priority::Normal,
        }
    }

    /// Sets the permission level a player needs.
    #[must_use]
    pub fn with_permission(mut self, level: i32) -> Self {
        self.permission = level;
        self
    }

    /// Restricts the command to these channels.
    #[must_use]
    pub fn with_channels(mut self, channels: impl IntoIterator<Item = Channel>) -> Self {
        self.channels = channels.into_iter().collect();
        self
    }

    /// Keeps the command out of these channels.
    #[must_use]
    pub fn with_excluded_channels(mut self, channels: impl IntoIterator<Item = Channel>) -> Self {
        self.exclude_channels = channels.into_iter().collect();
        self
    }

    /// Lets a client command go on to the game after the command ran.
    #[must_use]
    pub fn with_client_cmd_pass(mut self, pass: bool) -> Self {
        self.client_cmd_pass = pass;
        self
    }

    /// Sets the permission level a player needs to run the command as a client command.
    #[must_use]
    pub fn with_client_cmd_permission(mut self, level: i32) -> Self {
        self.client_cmd_perm = level;
        self
    }

    /// Sets whether the name needs the command prefix.
    #[must_use]
    pub fn with_prefix(mut self, prefix: bool) -> Self {
        self.prefix = prefix;
        self
    }

    /// Sets the usage that is shown when the command answers with [`CommandOutcome::Usage`].
    #[must_use]
    pub fn with_usage(mut self, usage: impl Into<String>) -> Self {
        self.usage = usage.into();
        self
    }

    /// Sets when the command is tried in relation to the others.
    #[must_use]
    pub fn with_priority(mut self, priority: Priority) -> Self {
        self.priority = priority;
        self
    }
}

/// What a command tells the server when it is done.
///
/// ```
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::{Channel, ClientId, CommandContext, CommandOutcome, CommandSpec, Host};
/// use std::sync::Arc;
///
/// let caller = ClientId::new(1);
/// let host = MemoryHost::default().with_command_prefix("!");
/// let handler = |context: &CommandContext<'_>| {
///     if context.words().len() < 2 {
///         return CommandOutcome::Usage;
///     }
///     context.reply("Done.");
///     CommandOutcome::Done
/// };
/// host.register_command(CommandSpec::new(["demo"]), Arc::new(handler))
///     .expect("the host takes the command");
///
/// let run = host.run_command(caller, Channel::Chat, "!demo now").expect("the command matched");
/// assert_eq!((run.outcome, run.replies), (CommandOutcome::Done, vec!["Done.".to_owned()]));
/// let run = host.run_command(caller, Channel::Chat, "!demo").expect("the command matched");
/// assert_eq!(run.outcome, CommandOutcome::Usage);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CommandOutcome {
    /// The command is done and the others go on.
    Done,
    /// No other command runs after this one, and the event goes on the way the commands decided:
    /// the plugins hear it and the game gets it, unless a command said otherwise.
    Stop,
    /// No other command runs after this one, and the event does not go on: the plugins do not hear
    /// it and the game does not get it.
    StopAll,
    /// The event is not handed on to the game.
    StopEvent,
    /// The command was called wrongly, so the usage is shown.
    Usage,
}

/// What a command handler gets to know about the call.
pub struct CommandContext<'a> {
    caller: ClientId,
    channel: Channel,
    words: Vec<&'a str>,
    host: &'a dyn Host,
    reply: &'a dyn Fn(&str),
    keep: Option<&'a dyn Fn() -> Option<ReplyId>>,
}

impl<'a> CommandContext<'a> {
    /// The context of a call; the server builds it, tests build it by hand.
    #[must_use]
    pub fn new(
        caller: ClientId,
        channel: Channel,
        words: Vec<&'a str>,
        host: &'a dyn Host,
        reply: &'a dyn Fn(&str),
    ) -> Self {
        Self {
            caller,
            channel,
            words,
            host,
            reply,
            keep: None,
        }
    }

    /// Lets the command keep the channel with `keep`, which the server provides.
    #[must_use]
    pub fn with_keeper(mut self, keep: &'a dyn Fn() -> Option<ReplyId>) -> Self {
        self.keep = Some(keep);
        self
    }

    /// Keeps the channel the command was typed in, so that the plugin can answer in it later with
    /// [`Host::reply_to`]. The host keeps it until the plugin gives it up with
    /// [`Host::drop_reply`]; `None` if the host cannot keep channels.
    #[must_use]
    pub fn keep_reply(&self) -> Option<ReplyId> {
        self.keep.and_then(|keep| keep())
    }

    /// The client that ran the command.
    #[must_use]
    pub fn caller(&self) -> ClientId {
        self.caller
    }

    /// Where the command was typed.
    #[must_use]
    pub fn channel(&self) -> Channel {
        self.channel
    }

    /// The words of the message, the name of the command first.
    #[must_use]
    pub fn words(&self) -> &[&'a str] {
        &self.words
    }

    /// The words after the name of the command, to be read as the values the command needs.
    #[must_use]
    pub const fn args(&self) -> Arguments<'_, 'a> {
        Arguments::new(self)
    }

    /// The host, to read the server or to act on it.
    #[must_use]
    pub fn host(&self) -> &'a dyn Host {
        self.host
    }

    /// Answers in the channel the command was typed in.
    pub fn reply(&self, message: &str) {
        (self.reply)(message);
    }

    /// Answers the caller only, and keeps the answer out of the chat. A caller on the console has no
    /// client to tell, so the answer goes to the console, as with [`CommandContext::reply`]; for
    /// everybody else the host tells the caller.
    ///
    /// The console is not sent to the players, but it stands in the log of the server, it reaches the
    /// clients of the remote console and the plugins that watch [`Plugin::console_print`], so leave
    /// out of such an answer what must not be read there.
    ///
    /// [`Plugin::console_print`]: crate::Plugin::console_print
    pub fn tell_caller(&self, message: &str) {
        if self.channel == Channel::Console {
            self.reply(message);
        } else {
            let _ = self.host.tell(self.caller, message);
        }
    }

    /// [`resolve`](crate::resolve) for the caller of this command: the report that nobody or too
    /// many players matched goes through [`CommandContext::tell_caller`], so it reaches the console, too.
    #[must_use]
    pub fn resolve(&self, text: &str) -> Resolution {
        resolve_reporting(self.host, text, &|message| self.tell_caller(message))
    }

    /// [`resolve_with_departures`](crate::resolve_with_departures) for the caller of this command,
    /// with the report as in [`CommandContext::resolve`].
    #[must_use]
    pub fn resolve_with_departures(&self, text: &str, departures: &RecentDepartures) -> Resolution {
        resolve_with_departures_reporting(self.host, text, departures, &|message| {
            self.tell_caller(message);
        })
    }
}

impl fmt::Debug for CommandContext<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandContext")
            .field("caller", &self.caller)
            .field("channel", &self.channel)
            .field("words", &self.words)
            .finish_non_exhaustive()
    }
}

/// The code of a command.
pub trait CommandHandler: Send + Sync {
    /// Runs the command.
    fn run(&self, context: &CommandContext<'_>) -> CommandOutcome;
}

/// What the closure of a command may return: the [`CommandOutcome`] itself, or a [`Result`] of it.
///
/// A `Result` that failed is not handled by every command on its own. The error is a [`Failure`], or
/// a [`HostError`](crate::HostError), which becomes one: a missing word shows the usage, anything else tells the caller
/// what went wrong, privately, and the command ends with [`CommandOutcome::StopAll`].
///
/// ```
/// use std::sync::Arc;
///
/// use shinqlx_plugin_api::testing::MemoryHost;
/// use shinqlx_plugin_api::database::Strings;
/// use shinqlx_plugin_api::{
///     Channel, ClientId, CommandContext, CommandOutcome, CommandSpec, Host, HostError, PlayerInfo,
///     Team,
/// };
///
/// let ada = ClientId::new(1);
/// let host = MemoryHost::default()
///     .with_command_prefix("!")
///     .with_player(PlayerInfo::new(ada, "Ada", 1, Team::Red))
///     .with_database_down();
/// let handler = |context: &CommandContext<'_>| -> Result<CommandOutcome, HostError> {
///     context.host().get("somewhere")?;
///     Ok(CommandOutcome::Done)
/// };
/// host.register_command(CommandSpec::new(["demo"]), Arc::new(handler))
///     .expect("the host takes the command");
///
/// let run = host.run_command(ada, Channel::Chat, "!demo").expect("the command matched");
///
/// assert_eq!(run.outcome, CommandOutcome::StopAll);
/// assert_eq!(host.tells_to(ada), ["The database did not answer."]);
/// ```
pub trait IntoCommandOutcome {
    /// The outcome of the command, after the caller was told about a failure.
    fn into_outcome(self, context: &CommandContext<'_>) -> CommandOutcome;
}

impl IntoCommandOutcome for CommandOutcome {
    fn into_outcome(self, _context: &CommandContext<'_>) -> CommandOutcome {
        self
    }
}

impl<E: Into<Failure>> IntoCommandOutcome for Result<CommandOutcome, E> {
    fn into_outcome(self, context: &CommandContext<'_>) -> CommandOutcome {
        self.unwrap_or_else(|error| match error.into() {
            Failure::Usage => CommandOutcome::Usage,
            Failure::Reported => CommandOutcome::StopAll,
            Failure::Invalid(message) => {
                context.tell_caller(&message);
                CommandOutcome::StopAll
            }
            Failure::Host(error) => {
                context.tell_caller(&sentence(&error.to_string()));
                CommandOutcome::StopAll
            }
        })
    }
}

fn sentence(text: &str) -> String {
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    let mut sentence: String = first.to_uppercase().chain(characters).collect();
    if !sentence.ends_with(['.', '!', '?']) {
        sentence.push('.');
    }
    sentence
}

impl<F, R> CommandHandler for F
where
    F: Fn(&CommandContext<'_>) -> R + Send + Sync,
    R: IntoCommandOutcome,
{
    fn run(&self, context: &CommandContext<'_>) -> CommandOutcome {
        self(context).into_outcome(context)
    }
}

/// Names a registered command so that it can be removed again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandId(u64);

impl CommandId {
    /// The id with this number.
    #[must_use]
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    /// The number of the id.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Names the channel of a command that the host keeps, so that a plugin can answer later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReplyId(u64);

impl ReplyId {
    /// The id with this number.
    #[must_use]
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    /// The number of the id.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Why a command could not be registered.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum CommandError {
    /// The command has no name.
    NoName,
    /// A command with this name and this handler is registered already.
    AlreadyRegistered(String),
    /// The server could not register the command, for example because it is not ready.
    Failed,
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed => f.write_str("the server could not register the command"),
            Self::NoName => f.write_str("a command needs at least one name"),
            Self::AlreadyRegistered(name) => {
                write!(f, "the command '{name}' is registered already")
            }
        }
    }
}

impl Error for CommandError {}

#[cfg(test)]
mod command_tests {
    use alloc::sync::Arc;
    use core::cell::RefCell;

    use pretty_assertions::assert_eq;

    use super::{
        Channel, CommandContext, CommandError, CommandHandler, CommandId, CommandOutcome,
        CommandSpec, Failure, IntoCommandOutcome, Priority, sentence,
    };
    use crate::targets::{RecentDepartures, Resolution};
    use crate::testing::MemoryHost;
    use crate::types::{ClientId, PlayerInfo, Team};

    #[test]
    fn an_error_becomes_a_sentence() {
        assert_eq!(
            sentence("the database did not answer"),
            "The database did not answer."
        );
        assert_eq!(sentence("Already a sentence!"), "Already a sentence!");
        assert_eq!(sentence("é"), "É.");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn a_failed_command_tells_the_caller_and_stops_everything() {
        let ada = ClientId::new(2);
        let host = MemoryHost::default().with_player(PlayerInfo::new(ada, "Ada", 1, Team::Red));
        let replies = RefCell::new(Vec::new());
        let reply = |text: &str| replies.borrow_mut().push(text.to_owned());
        let context = CommandContext::new(ada, Channel::Chat, vec!["!demo"], &host, &reply);

        let outcome =
            Err::<CommandOutcome, _>(Failure::invalid("No luck today.")).into_outcome(&context);

        assert_eq!(outcome, CommandOutcome::StopAll);
        assert_eq!(host.tells_to(ada), ["No luck today."]);
        assert!(replies.borrow().is_empty());
    }

    #[test]
    fn a_command_that_worked_keeps_its_outcome() {
        let ada = ClientId::new(2);
        let host = MemoryHost::default().with_player(PlayerInfo::new(ada, "Ada", 1, Team::Red));
        let reply = |_: &str| {};
        let context = CommandContext::new(ada, Channel::Chat, vec!["!demo"], &host, &reply);

        let kept = Ok::<_, Failure>(CommandOutcome::Usage).into_outcome(&context);

        assert_eq!(kept, CommandOutcome::Usage);
        assert_eq!(
            CommandOutcome::Done.into_outcome(&context),
            CommandOutcome::Done
        );
        assert!(host.tells().is_empty());
    }

    #[test]
    fn a_new_command_is_for_everybody_in_every_channel() {
        let spec = CommandSpec::new(["slap", "hit"]);

        assert_eq!(spec.names, ["slap", "hit"]);
        assert_eq!(spec.permission, 0);
        assert!(spec.channels.is_empty());
        assert!(spec.exclude_channels.is_empty());
        assert!(!spec.client_cmd_pass);
        assert_eq!(spec.client_cmd_perm, 5);
        assert!(spec.prefix);
        assert_eq!(spec.usage, "");
        assert_eq!(spec.priority, Priority::Normal);
    }

    #[test]
    fn the_builder_methods_set_the_fields() {
        let spec = CommandSpec::new(["slap"])
            .with_permission(2)
            .with_channels([Channel::Chat, Channel::Console])
            .with_excluded_channels([Channel::Tell])
            .with_client_cmd_pass(true)
            .with_client_cmd_permission(3)
            .with_prefix(false)
            .with_usage("<player>")
            .with_priority(Priority::Low);

        assert_eq!(spec.permission, 2);
        assert_eq!(spec.channels, [Channel::Chat, Channel::Console]);
        assert_eq!(spec.exclude_channels, [Channel::Tell]);
        assert!(spec.client_cmd_pass);
        assert_eq!(spec.client_cmd_perm, 3);
        assert!(!spec.prefix);
        assert_eq!(spec.usage, "<player>");
        assert_eq!(spec.priority, Priority::Low);
    }

    fn answers_of(
        host: &MemoryHost,
        caller: ClientId,
        channel: Channel,
        act: impl Fn(&CommandContext<'_>),
    ) -> Vec<String> {
        let answers = RefCell::new(Vec::new());
        let reply = |message: &str| answers.borrow_mut().push(message.to_owned());
        let context = CommandContext::new(caller, channel, vec!["!kick", "nobody"], host, &reply);
        act(&context);
        answers.into_inner()
    }

    #[test]
    fn the_caller_is_told_in_private_and_the_console_gets_the_answer_in_its_channel() {
        let caller = ClientId::new(2);
        let host = MemoryHost::default().with_player(PlayerInfo::new(caller, "Ada", 7, Team::Red));

        let in_chat = answers_of(&host, caller, Channel::Chat, |context| {
            context.tell_caller("done");
        });
        assert_eq!(in_chat, Vec::<String>::new());
        assert_eq!(host.tells(), [(caller, "done".to_owned())]);

        let on_console = answers_of(&host, ClientId::new(-1), Channel::Console, |context| {
            context.tell_caller("done");
        });
        assert_eq!(on_console, ["done"]);
        assert_eq!(host.tells().len(), 1);
    }

    #[test]
    fn a_name_that_nobody_has_is_reported_where_the_caller_listens() {
        let caller = ClientId::new(2);
        let host = MemoryHost::default().with_player(PlayerInfo::new(caller, "Ada", 7, Team::Red));

        let in_chat = answers_of(&host, caller, Channel::Chat, |context| {
            assert_eq!(context.resolve("nobody"), Resolution::Reported);
        });
        assert_eq!(in_chat, Vec::<String>::new());
        assert_eq!(
            host.tells(),
            [(
                caller,
                "Sorry, but no players matched your tokens: nobody.".to_owned()
            )]
        );

        let on_console = answers_of(&host, ClientId::new(-1), Channel::Console, |context| {
            assert_eq!(context.resolve("nobody"), Resolution::Reported);
        });
        assert_eq!(
            on_console,
            ["Sorry, but no players matched your tokens: nobody."]
        );
        assert_eq!(host.tells().len(), 1);
    }

    #[test]
    fn a_name_that_several_players_have_lists_them_for_the_console() {
        let host = MemoryHost::default()
            .with_player(PlayerInfo::new(ClientId::new(1), "Ada", 7, Team::Red))
            .with_player(PlayerInfo::new(ClientId::new(2), "Adam", 8, Team::Blue));

        let on_console = answers_of(&host, ClientId::new(-1), Channel::Console, |context| {
            assert_eq!(context.resolve("ada"), Resolution::Reported);
        });

        assert_eq!(on_console.len(), 2);
        assert!(on_console[0].starts_with("A total of ^6"));
        assert!(on_console[1].contains("Ada") && on_console[1].contains("Adam"));
        assert!(host.tells().is_empty());
    }

    #[test]
    fn a_player_who_left_is_found_through_the_context_and_nobody_is_reported() {
        let host = MemoryHost::default();
        let departures = RecentDepartures::default();

        let on_console = answers_of(&host, ClientId::new(-1), Channel::Console, |context| {
            assert_eq!(
                context.resolve_with_departures("nobody", &departures),
                Resolution::Reported
            );
        });

        assert_eq!(
            on_console,
            ["Sorry, but no players matched your tokens: nobody."]
        );
    }

    #[test]
    fn a_closure_is_a_command_handler() {
        let host = MemoryHost::default();
        let answers = RefCell::new(Vec::new());
        let reply = |message: &str| answers.borrow_mut().push(message.to_owned());
        let handler: Arc<dyn CommandHandler> = Arc::new(|context: &CommandContext<'_>| {
            context.reply(&format!("{} words", context.words().len()));
            CommandOutcome::Stop
        });

        let context = CommandContext::new(
            ClientId::new(4),
            Channel::Chat,
            vec!["!slap", "3"],
            &host,
            &reply,
        );

        assert_eq!(handler.run(&context), CommandOutcome::Stop);
        assert_eq!(answers.into_inner(), ["2 words"]);
    }

    #[test]
    fn the_context_tells_who_ran_the_command_and_where() {
        let host = MemoryHost::default();
        let reply = |_: &str| ();

        let context = CommandContext::new(
            ClientId::new(4),
            Channel::Tell,
            vec!["!slap"],
            &host,
            &reply,
        );

        assert_eq!(context.caller(), ClientId::new(4));
        assert_eq!(context.channel(), Channel::Tell);
        assert_eq!(context.words(), ["!slap"]);
        assert!(format!("{context:?}").starts_with("CommandContext { caller: ClientId(4)"));
    }

    #[test]
    fn a_command_id_is_its_number() {
        assert_eq!(CommandId::new(9).get(), 9);
    }

    #[test]
    fn the_errors_say_what_is_wrong() {
        assert_eq!(
            CommandError::NoName.to_string(),
            "a command needs at least one name"
        );
        assert_eq!(
            CommandError::AlreadyRegistered("slap".to_owned()).to_string(),
            "the command 'slap' is registered already"
        );
    }
}

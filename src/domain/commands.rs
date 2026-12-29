//! Port for the commands that plugins register and players run in chat, as client commands and in the
//! console.
//!
//! The registry knows nothing about Python: a command is a [`CommandSpec`] with a [`CommandHandler`].
//! The Python command invoker runs the commands of this registry next to its own ones and applies the
//! same rules for the name, the channel and the permission.

use alloc::sync::Arc;
use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};

use parking_lot::RwLock;

use super::cvar::CvarStore;
use super::kept_replies::LaterReply;
use super::permission_levels::PermissionLevels;
use super::priority::Priority;

/// Where a command was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ChannelKind {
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

impl ChannelKind {
    /// The kind of the channel with the name that the Python channels carry, `None` for other names.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "chat" => Some(Self::Chat),
            "red_team_chat" => Some(Self::RedTeamChat),
            "blue_team_chat" => Some(Self::BlueTeamChat),
            "free_chat" => Some(Self::FreeChat),
            "spectator_chat" => Some(Self::SpectatorChat),
            "tell" => Some(Self::Tell),
            "console" => Some(Self::Console),
            "client_command" => Some(Self::ClientCommand),
            _ => None,
        }
    }
}

/// What a command is called, where it runs and who may run it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommandSpec {
    /// The name of the command and its aliases.
    pub(crate) names: Vec<String>,
    /// The permission level that a player needs, 0 for everybody.
    pub(crate) permission: i32,
    /// The channels in which the command runs, empty for all of them.
    pub(crate) channels: Vec<ChannelKind>,
    /// The channels in which the command does not run.
    pub(crate) exclude_channels: Vec<ChannelKind>,
    /// Whether a client command goes on to the game after this command ran.
    pub(crate) client_cmd_pass: bool,
    /// The permission level that a player needs for the command as a client command.
    pub(crate) client_cmd_perm: i32,
    /// Whether the name has to start with the command prefix `qlx_commandPrefix`.
    pub(crate) prefix: bool,
    /// The arguments of the command as shown when it is called wrongly.
    pub(crate) usage: String,
    /// The position among the commands, `Normal` by default.
    pub(crate) priority: Priority,
}

impl CommandSpec {
    /// A command for everybody in every channel, with the command prefix and normal priority.
    #[cfg(test)]
    pub(crate) fn new(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
            permission: 0,
            channels: vec![],
            exclude_channels: vec![],
            client_cmd_pass: false,
            client_cmd_perm: 5,
            prefix: true,
            usage: String::new(),
            priority: Priority::Normal,
        }
    }

    /// Whether the first word that was typed names this command; `command_prefix` is the value of
    /// `qlx_commandPrefix`.
    pub(crate) fn matches_name(&self, typed: &str, command_prefix: Option<&str>) -> bool {
        let compared = if self.prefix {
            command_prefix.and_then(|prefix| typed.strip_prefix(prefix))
        } else {
            Some(typed)
        };

        compared.is_some_and(|name| {
            let name = name.to_lowercase();
            self.names.contains(&name)
        })
    }

    /// Whether the command runs in the channel.
    pub(crate) fn allows_channel(&self, channel: ChannelKind) -> bool {
        !self.exclude_channels.contains(&channel)
            && (self.channels.is_empty() || self.channels.contains(&channel))
    }

    /// The permission level that a player needs; `configured` is the level that the server set with
    /// `qlx_perm_<name>` or, for client commands, `qlx_ccmd_perm_<name>`.
    pub(crate) fn required_permission(
        &self,
        is_client_command: bool,
        configured: Option<i32>,
    ) -> i32 {
        configured.unwrap_or(if is_client_command {
            self.client_cmd_perm
        } else {
            self.permission
        })
    }
}

/// What a command tells the invoker to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandOutcome {
    /// The command is done and the others go on.
    Done,
    /// No other command runs after this one, and the event goes on the way the commands decided.
    Stop,
    /// No other command runs after this one, and the event does not go on: the plugins do not hear
    /// it and the game does not get it.
    StopAll,
    /// The event is not handed on to the game.
    StopEvent,
    /// The command was called wrongly, so the usage is shown.
    Usage,
}

/// The player who ran a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caller {
    /// The client id of the player, in the console a number that is not a client.
    pub(crate) client_id: i32,
    /// The SteamID64 of the player.
    pub(crate) steam_id: i64,
}

/// What a command needs to know about the call and a way to answer to it.
pub(crate) struct CommandContext<'a> {
    /// The player who ran the command.
    pub(crate) caller: Caller,
    /// The channel in which the command was typed.
    pub(crate) channel: ChannelKind,
    /// The words that were typed, the name of the command first.
    pub(crate) words: Vec<&'a str>,
    reply: &'a dyn Fn(&str),
    keep: Option<&'a dyn Fn() -> LaterReply>,
}

impl<'a> CommandContext<'a> {
    /// A call of a command with the function that sends the answer to the channel.
    pub(crate) fn new(
        caller: Caller,
        channel: ChannelKind,
        words: Vec<&'a str>,
        reply: &'a dyn Fn(&str),
    ) -> Self {
        Self {
            caller,
            channel,
            words,
            reply,
            keep: None,
        }
    }

    /// Lets the command keep the channel with `keep`, if the caller of the command can.
    pub(crate) fn with_keeper(mut self, keep: Option<&'a dyn Fn() -> LaterReply>) -> Self {
        self.keep = keep;
        self
    }

    /// Keeps the channel to answer in it after the command is done.
    pub(crate) fn keep_reply(&self) -> Option<LaterReply> {
        self.keep.map(|keep| keep())
    }

    /// Answers in the channel in which the command was typed.
    pub(crate) fn reply(&self, message: &str) {
        (self.reply)(message);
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
pub(crate) trait CommandHandler: Send + Sync {
    /// Runs the command for one call.
    fn run(&self, context: &CommandContext<'_>) -> CommandOutcome;
}

impl<F> CommandHandler for F
where
    F: Fn(&CommandContext<'_>) -> CommandOutcome + Send + Sync,
{
    fn run(&self, context: &CommandContext<'_>) -> CommandOutcome {
        self(context)
    }
}

/// What identifies a registered command, to remove it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CommandId(u64);

impl CommandId {
    /// The id for the number that an adapter handed out before.
    pub(crate) const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    /// The number of the id, for adapters that hand it out.
    pub(crate) const fn get(self) -> u64 {
        self.0
    }
}

/// A registered command.
#[derive(Clone)]
pub(crate) struct CommandEntry {
    /// The id under which the command was registered.
    pub(crate) id: CommandId,
    /// The name, the channels and the permission of the command.
    pub(crate) spec: CommandSpec,
    /// The code of the command.
    pub(crate) handler: Arc<dyn CommandHandler>,
}

impl fmt::Debug for CommandEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandEntry")
            .field("id", &self.id)
            .field("spec", &self.spec)
            .finish_non_exhaustive()
    }
}

/// A command could not be registered.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub(crate) enum CommandError {
    /// The command has no name.
    NoName,
    /// A command with the same name and handler is registered already.
    AlreadyRegistered(String),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoName => f.write_str("a command needs at least one name"),
            Self::AlreadyRegistered(name) => {
                write!(f, "the command '{name}' is registered already")
            }
        }
    }
}

impl core::error::Error for CommandError {}

/// The commands that are registered without Python.
pub(crate) trait Commands: Send + Sync {
    /// Registers a command.
    ///
    /// # Errors
    ///
    /// Fails if the command has no name or if the same names are registered with the same handler.
    fn register(
        &self,
        spec: CommandSpec,
        handler: Arc<dyn CommandHandler>,
    ) -> Result<CommandId, CommandError>;

    /// Removes a command, whether it was registered.
    fn unregister(&self, id: CommandId) -> bool;

    /// The commands of one priority in the order in which they were registered.
    fn with_priority(&self, priority: Priority) -> Vec<CommandEntry>;

    /// All commands, the highest priority first.
    fn all(&self) -> Vec<CommandEntry>;
}

/// The commands in memory, in the order of their registration.
#[derive(Debug, Default)]
pub(crate) struct CommandRegistry {
    next_id: AtomicU64,
    entries: RwLock<Vec<CommandEntry>>,
}

impl Commands for CommandRegistry {
    fn register(
        &self,
        spec: CommandSpec,
        handler: Arc<dyn CommandHandler>,
    ) -> Result<CommandId, CommandError> {
        let Some(first_name) = spec.names.first() else {
            return Err(CommandError::NoName);
        };

        let mut entries = self.entries.write();
        let handler_address = Arc::as_ptr(&handler).cast::<()>();
        if entries.iter().any(|entry| {
            entry.spec.names == spec.names
                && Arc::as_ptr(&entry.handler).cast::<()>() == handler_address
        }) {
            return Err(CommandError::AlreadyRegistered(first_name.clone()));
        }

        let id = CommandId(self.next_id.fetch_add(1, Ordering::Relaxed));
        entries.push(CommandEntry { id, spec, handler });
        Ok(id)
    }

    fn unregister(&self, id: CommandId) -> bool {
        let mut entries = self.entries.write();
        let before = entries.len();
        entries.retain(|entry| entry.id != id);
        entries.len() != before
    }

    fn with_priority(&self, priority: Priority) -> Vec<CommandEntry> {
        self.entries
            .read()
            .iter()
            .filter(|entry| entry.spec.priority == priority)
            .cloned()
            .collect()
    }

    fn all(&self) -> Vec<CommandEntry> {
        Priority::ALL
            .into_iter()
            .flat_map(|priority| self.with_priority(priority))
            .collect()
    }
}

/// What the commands of one call may use: the registry, the cvars and the permission levels.
#[derive(Clone, Copy)]
pub(crate) struct CommandEnvironment<'a> {
    /// The registered commands.
    pub(crate) commands: &'a dyn Commands,
    /// The cvars that set the command prefix and the permission levels.
    pub(crate) cvars: &'a dyn CvarStore,
    /// The permission levels of the players.
    pub(crate) levels: &'a dyn PermissionLevels,
}

/// What was typed, by whom and where.
pub(crate) struct CommandCall<'a> {
    /// The player who typed it.
    pub(crate) caller: Caller,
    /// The channel in which it was typed.
    pub(crate) channel: ChannelKind,
    /// The whole message, the name of the command first.
    pub(crate) message: &'a str,
    /// Sends an answer to the channel.
    pub(crate) reply: &'a dyn Fn(&str),
    /// Keeps the channel, if the caller of the commands can.
    pub(crate) keep: Option<&'a dyn Fn() -> LaterReply>,
}

impl CommandEnvironment<'_> {
    fn is_allowed(&self, spec: &CommandSpec, caller: Caller, is_client_command: bool) -> bool {
        if self.levels.is_owner(caller.steam_id) {
            return true;
        }

        let name = spec.names.first().map_or("invalid", String::as_str);
        let cvar_name = if is_client_command {
            format!("qlx_ccmd_perm_{name}")
        } else {
            format!("qlx_perm_{name}")
        };
        let configured = self
            .cvars
            .get(&cvar_name)
            .ok()
            .flatten()
            .and_then(|value| value.parse::<i32>().ok());

        let required = spec.required_permission(is_client_command, configured);
        required == 0 || self.levels.level(caller.steam_id) >= required
    }

    /// Runs the commands of one priority for a call, in the order in which they were registered.
    ///
    /// `announce` tells the plugins that a command is about to run, and returns `false` if one of
    /// them stopped it. `pass_through` says whether a client command goes on to the game: a client
    /// command sets it to what the command wants, and a command can change it afterwards.
    ///
    /// Returns what the invoker answers to the caller if the commands decide that no other command
    /// runs, and `None` to go on with the next priority.
    pub(crate) fn run_priority(
        &self,
        priority: Priority,
        call: &CommandCall<'_>,
        pass_through: &mut bool,
        announce: &dyn Fn(&CommandEntry) -> bool,
    ) -> Option<bool> {
        let typed = call.message.split_whitespace().next()?;
        let command_prefix = self.cvars.get("qlx_commandPrefix").ok().flatten();
        let is_client_command = call.channel == ChannelKind::ClientCommand;

        for entry in self.commands.with_priority(priority) {
            if !entry.spec.matches_name(typed, command_prefix.as_deref())
                || !entry.spec.allows_channel(call.channel)
                || !self.is_allowed(&entry.spec, call.caller, is_client_command)
            {
                continue;
            }

            if is_client_command {
                *pass_through = entry.spec.client_cmd_pass;
            }

            if !announce(&entry) {
                return Some(true);
            }

            let context = CommandContext::new(
                call.caller,
                call.channel,
                call.message.split_whitespace().collect(),
                call.reply,
            )
            .with_keeper(call.keep);
            match entry.handler.run(&context) {
                CommandOutcome::Done => (),
                CommandOutcome::Stop => return Some(*pass_through),
                CommandOutcome::StopAll => return Some(false),
                CommandOutcome::StopEvent => *pass_through = false,
                CommandOutcome::Usage if !entry.spec.usage.is_empty() => {
                    (call.reply)(&format!(
                        "^7Usage: ^6{} {}",
                        typed.to_lowercase(),
                        entry.spec.usage
                    ));
                }
                CommandOutcome::Usage => (),
            }
        }

        None
    }
}

#[cfg(test)]
mod command_spec_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{ChannelKind, CommandSpec, Priority};

    #[rstest]
    #[case("chat", Some(ChannelKind::Chat))]
    #[case("red_team_chat", Some(ChannelKind::RedTeamChat))]
    #[case("blue_team_chat", Some(ChannelKind::BlueTeamChat))]
    #[case("free_chat", Some(ChannelKind::FreeChat))]
    #[case("spectator_chat", Some(ChannelKind::SpectatorChat))]
    #[case("tell", Some(ChannelKind::Tell))]
    #[case("console", Some(ChannelKind::Console))]
    #[case("client_command", Some(ChannelKind::ClientCommand))]
    #[case("unknown", None)]
    fn the_names_of_the_python_channels_map_to_their_kind(
        #[case] name: &str,
        #[case] kind: Option<ChannelKind>,
    ) {
        assert_eq!(ChannelKind::from_name(name), kind);
    }

    #[test]
    fn a_new_command_is_for_everybody_with_the_prefix() {
        let spec = CommandSpec::new(["slap"]);

        assert_eq!(spec.names, vec!["slap".to_owned()]);
        assert_eq!(spec.permission, 0);
        assert!(spec.prefix);
        assert_eq!(spec.priority, Priority::Normal);
    }

    #[rstest]
    #[case("!slap", Some("!"), true)]
    #[case("!SLAP", Some("!"), true)]
    #[case("!kill", Some("!"), true)]
    #[case("slap", Some("!"), false)]
    #[case("!slap", None, false)]
    #[case("!other", Some("!"), false)]
    fn a_prefixed_command_needs_the_command_prefix(
        #[case] typed: &str,
        #[case] command_prefix: Option<&str>,
        #[case] expected: bool,
    ) {
        let spec = CommandSpec::new(["slap", "kill"]);

        assert_eq!(spec.matches_name(typed, command_prefix), expected);
    }

    #[rstest]
    #[case("slap", Some("!"), true)]
    #[case("!slap", Some("!"), false)]
    #[case("slap", None, true)]
    fn a_command_without_prefix_matches_the_bare_name(
        #[case] typed: &str,
        #[case] command_prefix: Option<&str>,
        #[case] expected: bool,
    ) {
        let mut spec = CommandSpec::new(["slap"]);
        spec.prefix = false;

        assert_eq!(spec.matches_name(typed, command_prefix), expected);
    }

    #[rstest]
    #[case(&[], &[], ChannelKind::Chat, true)]
    #[case(&[ChannelKind::Chat], &[], ChannelKind::Chat, true)]
    #[case(&[ChannelKind::Chat], &[], ChannelKind::Tell, false)]
    #[case(&[], &[ChannelKind::Tell], ChannelKind::Tell, false)]
    #[case(&[], &[ChannelKind::Tell], ChannelKind::Chat, true)]
    #[case(&[ChannelKind::Chat], &[ChannelKind::Chat], ChannelKind::Chat, false)]
    fn the_channels_decide_where_a_command_runs(
        #[case] channels: &[ChannelKind],
        #[case] exclude_channels: &[ChannelKind],
        #[case] channel: ChannelKind,
        #[case] expected: bool,
    ) {
        let mut spec = CommandSpec::new(["slap"]);
        spec.channels = channels.to_vec();
        spec.exclude_channels = exclude_channels.to_vec();

        assert_eq!(spec.allows_channel(channel), expected);
    }

    #[rstest]
    #[case(false, None, 2)]
    #[case(true, None, 4)]
    #[case(false, Some(1), 1)]
    #[case(true, Some(0), 0)]
    fn the_server_can_change_the_required_permission(
        #[case] is_client_command: bool,
        #[case] configured: Option<i32>,
        #[case] expected: i32,
    ) {
        let mut spec = CommandSpec::new(["slap"]);
        spec.permission = 2;
        spec.client_cmd_perm = 4;

        assert_eq!(
            spec.required_permission(is_client_command, configured),
            expected
        );
    }
}

#[cfg(test)]
mod command_registry_tests {
    use alloc::sync::Arc;

    use pretty_assertions::assert_eq;

    use super::{
        Caller, ChannelKind, CommandContext, CommandError, CommandHandler, CommandOutcome,
        CommandRegistry, CommandSpec, Commands, Priority,
    };

    fn done() -> Arc<dyn CommandHandler> {
        Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done)
    }

    fn names_in(entries: &[super::CommandEntry]) -> Vec<String> {
        entries
            .iter()
            .map(|entry| entry.spec.names[0].clone())
            .collect()
    }

    #[test]
    fn commands_come_back_in_the_order_of_their_registration() {
        let registry = CommandRegistry::default();
        registry
            .register(CommandSpec::new(["first"]), done())
            .expect("this should not happen");
        registry
            .register(CommandSpec::new(["second"]), done())
            .expect("this should not happen");

        assert_eq!(
            names_in(&registry.with_priority(Priority::Normal)),
            vec!["first".to_owned(), "second".to_owned()]
        );
    }

    #[test]
    fn all_commands_are_listed_by_priority_first() {
        let registry = CommandRegistry::default();
        let mut low = CommandSpec::new(["low"]);
        low.priority = Priority::Low;
        let mut highest = CommandSpec::new(["highest"]);
        highest.priority = Priority::Highest;
        registry
            .register(low, done())
            .expect("this should not happen");
        registry
            .register(CommandSpec::new(["normal"]), done())
            .expect("this should not happen");
        registry
            .register(highest, done())
            .expect("this should not happen");

        assert_eq!(
            names_in(&registry.all()),
            vec!["highest".to_owned(), "normal".to_owned(), "low".to_owned()]
        );
        assert_eq!(registry.with_priority(Priority::High).len(), 0);
    }

    #[test]
    fn a_command_without_a_name_is_refused() {
        let registry = CommandRegistry::default();

        let result = registry.register(CommandSpec::new(Vec::<String>::new()), done());

        assert_eq!(result, Err(CommandError::NoName));
    }

    #[test]
    fn the_same_names_with_the_same_handler_are_refused() {
        let registry = CommandRegistry::default();
        let handler = done();
        registry
            .register(CommandSpec::new(["slap"]), Arc::clone(&handler))
            .expect("this should not happen");

        let result = registry.register(CommandSpec::new(["slap"]), handler);

        assert_eq!(
            result,
            Err(CommandError::AlreadyRegistered("slap".to_owned()))
        );
    }

    #[test]
    fn the_same_names_with_another_handler_are_fine() {
        let registry = CommandRegistry::default();
        registry
            .register(CommandSpec::new(["slap"]), done())
            .expect("this should not happen");

        let result = registry.register(CommandSpec::new(["slap"]), done());

        assert!(result.is_ok());
    }

    #[test]
    fn a_removed_command_is_gone_and_can_be_registered_again() {
        let registry = CommandRegistry::default();
        let handler = done();
        let id = registry
            .register(CommandSpec::new(["slap"]), Arc::clone(&handler))
            .expect("this should not happen");

        assert!(registry.unregister(id));
        assert!(!registry.unregister(id));
        assert!(registry.all().is_empty());
        assert!(
            registry
                .register(CommandSpec::new(["slap"]), handler)
                .is_ok()
        );
    }

    #[test]
    fn a_handler_gets_the_call_and_answers_in_the_channel() {
        let registry = CommandRegistry::default();
        registry
            .register(
                CommandSpec::new(["echo"]),
                Arc::new(|context: &CommandContext<'_>| {
                    context.reply(&context.words[1..].join(" "));
                    CommandOutcome::StopEvent
                }),
            )
            .expect("this should not happen");
        let answers = parking_lot::Mutex::new(Vec::new());
        let reply = |message: &str| answers.lock().push(message.to_owned());
        let context = CommandContext::new(
            Caller {
                client_id: 3,
                steam_id: 4,
            },
            ChannelKind::Chat,
            vec!["!echo", "hello", "world"],
            &reply,
        );

        let outcome = registry.all()[0].handler.run(&context);

        assert_eq!(outcome, CommandOutcome::StopEvent);
        assert_eq!(*answers.lock(), vec!["hello world".to_owned()]);
        assert!(format!("{context:?}").contains("hello"));
    }

    #[test]
    fn an_entry_shows_its_id_and_spec_but_not_its_handler() {
        let registry = CommandRegistry::default();
        registry
            .register(
                CommandSpec::new(["slap"]),
                Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done),
            )
            .expect("this should not happen");

        let shown = format!("{:?}", registry.all()[0]);

        assert!(shown.starts_with("CommandEntry { id: CommandId("));
        assert!(shown.contains("names: [\"slap\"]"));
        assert!(!shown.contains("handler"));
    }

    #[test]
    fn errors_say_what_is_wrong() {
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

#[cfg(test)]
mod command_run_tests {
    use alloc::sync::Arc;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::{
        Caller, ChannelKind, CommandCall, CommandContext, CommandEntry, CommandEnvironment,
        CommandOutcome, CommandRegistry, CommandSpec, Commands, Priority,
    };
    use crate::domain::cvar::memory::MemoryCvars;
    use crate::domain::permission_levels::memory::MemoryPermissionLevels;

    const PLAYER: Caller = Caller {
        client_id: 3,
        steam_id: 1000,
    };

    struct Run {
        outcome: Option<bool>,
        pass_through: bool,
        answers: Vec<String>,
        ran: usize,
    }

    fn run(
        spec: CommandSpec,
        outcome: CommandOutcome,
        cvars: MemoryCvars,
        levels: MemoryPermissionLevels,
        channel: ChannelKind,
        message: &str,
        announce: bool,
    ) -> Run {
        let registry = CommandRegistry::default();
        let ran = Arc::new(Mutex::new(0));
        let counted = Arc::clone(&ran);
        registry
            .register(
                spec,
                Arc::new(move |_: &CommandContext<'_>| {
                    *counted.lock() += 1;
                    outcome
                }),
            )
            .expect("this should not happen");
        let environment = CommandEnvironment {
            commands: &registry,
            cvars: &cvars,
            levels: &levels,
        };
        let answers = Mutex::new(Vec::new());
        let reply = |message: &str| answers.lock().push(message.to_owned());
        let call = CommandCall {
            caller: PLAYER,
            channel,
            message,
            reply: &reply,
            keep: None,
        };
        let mut pass_through = true;

        let outcome = environment.run_priority(
            Priority::Normal,
            &call,
            &mut pass_through,
            &|_: &CommandEntry| announce,
        );

        let ran = *ran.lock();
        Run {
            outcome,
            pass_through,
            answers: answers.into_inner(),
            ran,
        }
    }

    fn prefixed() -> MemoryCvars {
        MemoryCvars::default().with("qlx_commandPrefix", "!")
    }

    fn simple(outcome: CommandOutcome, message: &str) -> Run {
        run(
            CommandSpec::new(["slap"]),
            outcome,
            prefixed(),
            MemoryPermissionLevels::default(),
            ChannelKind::Chat,
            message,
            true,
        )
    }

    #[test]
    fn a_command_that_is_done_lets_the_others_go_on() {
        let result = simple(CommandOutcome::Done, "!slap 3");

        assert_eq!(result.ran, 1);
        assert_eq!(result.outcome, None);
        assert!(result.pass_through);
    }

    #[rstest]
    #[case("!other 3")]
    #[case("slap 3")]
    #[case("")]
    fn another_name_does_not_run_the_command(#[case] message: &str) {
        let result = simple(CommandOutcome::Done, message);

        assert_eq!(result.ran, 0);
        assert_eq!(result.outcome, None);
    }

    #[rstest]
    #[case(CommandOutcome::Stop, Some(true))]
    #[case(CommandOutcome::StopAll, Some(false))]
    fn a_command_can_stop_all_the_others(
        #[case] outcome: CommandOutcome,
        #[case] answer: Option<bool>,
    ) {
        let result = simple(outcome, "!slap");

        assert_eq!(result.outcome, answer);
    }

    #[test]
    fn a_stop_leaves_the_decision_about_the_game_to_the_command() {
        let mut spec = CommandSpec::new(["slap"]);
        spec.client_cmd_pass = false;
        spec.client_cmd_perm = 0;

        let result = run(
            spec,
            CommandOutcome::Stop,
            prefixed(),
            MemoryPermissionLevels::default(),
            ChannelKind::ClientCommand,
            "!slap",
            true,
        );

        assert_eq!(result.outcome, Some(false));
    }

    #[test]
    fn a_command_can_keep_the_event_from_the_game() {
        let result = simple(CommandOutcome::StopEvent, "!slap");

        assert_eq!(result.outcome, None);
        assert!(!result.pass_through);
    }

    #[test]
    fn the_usage_is_shown_in_the_channel() {
        let mut spec = CommandSpec::new(["slap"]);
        spec.usage = "<player> [damage]".to_owned();

        let result = run(
            spec,
            CommandOutcome::Usage,
            prefixed(),
            MemoryPermissionLevels::default(),
            ChannelKind::Chat,
            "!SLAP",
            true,
        );

        assert_eq!(
            result.answers,
            vec!["^7Usage: ^6!slap <player> [damage]".to_owned()]
        );
    }

    #[test]
    fn a_command_without_usage_says_nothing_when_it_asks_for_it() {
        let result = simple(CommandOutcome::Usage, "!slap");

        assert_eq!(result.ran, 1);
        assert!(result.answers.is_empty());
    }

    #[test]
    fn the_plugins_can_stop_a_command_before_it_runs() {
        let result = run(
            CommandSpec::new(["slap"]),
            CommandOutcome::Done,
            prefixed(),
            MemoryPermissionLevels::default(),
            ChannelKind::Chat,
            "!slap",
            false,
        );

        assert_eq!(result.ran, 0);
        assert_eq!(result.outcome, Some(true));
    }

    #[test]
    fn another_channel_does_not_run_the_command() {
        let mut spec = CommandSpec::new(["slap"]);
        spec.exclude_channels = vec![ChannelKind::Tell];

        let result = run(
            spec,
            CommandOutcome::Done,
            prefixed(),
            MemoryPermissionLevels::default(),
            ChannelKind::Tell,
            "!slap",
            true,
        );

        assert_eq!(result.ran, 0);
    }

    #[rstest]
    #[case(2, 1, false)]
    #[case(2, 2, true)]
    #[case(2, 5, true)]
    #[case(0, 0, true)]
    fn the_player_needs_the_permission_level_of_the_command(
        #[case] required: i32,
        #[case] level: i32,
        #[case] runs: bool,
    ) {
        let mut spec = CommandSpec::new(["slap"]);
        spec.permission = required;

        let result = run(
            spec,
            CommandOutcome::Done,
            prefixed(),
            MemoryPermissionLevels::default().with_level(PLAYER.steam_id, level),
            ChannelKind::Chat,
            "!slap",
            true,
        );

        assert_eq!(result.ran, usize::from(runs));
    }

    #[test]
    fn the_owner_may_run_every_command() {
        let mut spec = CommandSpec::new(["slap"]);
        spec.permission = 5;

        let result = run(
            spec,
            CommandOutcome::Done,
            prefixed(),
            MemoryPermissionLevels::default().with_owner(PLAYER.steam_id),
            ChannelKind::Chat,
            "!slap",
            true,
        );

        assert_eq!(result.ran, 1);
    }

    #[test]
    fn the_server_can_change_the_permission_of_a_command() {
        let mut spec = CommandSpec::new(["cmd_name"]);
        spec.permission = 5;

        let result = run(
            spec,
            CommandOutcome::Done,
            prefixed().with("qlx_perm_cmd_name", "1"),
            MemoryPermissionLevels::default().with_level(PLAYER.steam_id, 1),
            ChannelKind::Chat,
            "!cmd_name",
            true,
        );

        assert_eq!(result.ran, 1);
    }

    #[test]
    fn a_client_command_uses_its_own_permission_and_pass_through() {
        let mut spec = CommandSpec::new(["cmd_name"]);
        spec.client_cmd_perm = 3;
        spec.client_cmd_pass = true;
        let cvars = prefixed().with("qlx_ccmd_perm_cmd_name", "1");

        let result = run(
            spec,
            CommandOutcome::Done,
            cvars,
            MemoryPermissionLevels::default().with_level(PLAYER.steam_id, 1),
            ChannelKind::ClientCommand,
            "!cmd_name",
            true,
        );

        assert_eq!(result.ran, 1);
        assert!(result.pass_through);
    }

    #[test]
    fn a_client_command_that_does_not_pass_stays_with_the_server() {
        let mut spec = CommandSpec::new(["slap"]);
        spec.client_cmd_perm = 0;

        let result = run(
            spec,
            CommandOutcome::Done,
            prefixed(),
            MemoryPermissionLevels::default(),
            ChannelKind::ClientCommand,
            "!slap",
            true,
        );

        assert!(!result.pass_through);
    }
}

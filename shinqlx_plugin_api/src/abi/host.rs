//! The side of the server: it turns a [`Host`] into a [`HostTable`] and the table of a library into
//! a [`Plugin`].

use alloc::sync::Arc;
use core::error::Error;
use core::ffi::c_void;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, Ordering};
use core::{fmt, slice};
use std::panic;

use super::{
    ABI_VERSION, COMMAND_NO_NAME, COMMAND_REGISTERED, CallRecord, ChatRecord, ConnectRecord,
    DamageRecord, DeathRecord, DisconnectRecord, HandlerRecord, HostTable, NONE, PANICKED,
    PlayerRecord, PlayerSink, PluginTable, SpecRecord, Text, TextSink, UNAVAILABLE,
    VERSION_MISMATCH, cause_code, channel_code, channel_from_code, death_kind_code, kind_code,
    level, outcome_from_code, priority_from_code, scope_code, start_code, team_code,
};
use crate::command::{CommandContext, CommandError, CommandHandler, CommandOutcome, CommandSpec};
use crate::host::Host;
use crate::plugin::{
    ChatEvent, ChatVerdict, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent, DisconnectEvent,
    NewGameEvent, Plugin,
};
use crate::types::{ClientId, PlayerInfo};

/// Where the log lines of a library go: the level as [`level`] numbers it, and the line.
pub type LogFn = fn(i32, &str);

struct HostSlot {
    host: Arc<dyn Host>,
    log: LogFn,
}

/// The table that lets a library use the host. It lives as long as the process, because a library
/// is never unloaded.
#[must_use]
pub fn host_table(host: Arc<dyn Host>, log: LogFn) -> &'static HostTable {
    let slot: &'static HostSlot = Box::leak(Box::new(HostSlot { host, log }));
    Box::leak(Box::new(HostTable {
        abi_version: ABI_VERSION,
        context: core::ptr::from_ref(slot).cast(),
        log: log_line,
        cvar,
        set_cvar,
        execute,
        print,
        broadcast,
        player,
        players,
        register_command,
        unregister_command,
    }))
}

fn guarded(context: *const c_void, run: impl FnOnce(&HostSlot) -> i32) -> i32 {
    // SAFETY: `context` is the slot that `host_table` made, which is never freed.
    let Some(slot) = (unsafe { context.cast::<HostSlot>().as_ref() }) else {
        return UNAVAILABLE;
    };
    panic::catch_unwind(AssertUnwindSafe(|| run(slot))).unwrap_or(PANICKED)
}

fn status<E>(result: Result<(), E>) -> i32 {
    if result.is_ok() { 0 } else { UNAVAILABLE }
}

extern "C" fn log_line(context: *const c_void, level: i32, text: Text) {
    let _ = guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        (slot.log)(level, unsafe { text.as_str() });
        0
    });
}

extern "C" fn cvar(context: *const c_void, name: Text, out: TextSink) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the name is valid for this call.
        match slot.host.cvar(unsafe { name.as_str() }) {
            Ok(Some(value)) => {
                out.push(&value);
                0
            }
            Ok(None) => NONE,
            Err(_) => UNAVAILABLE,
        }
    })
}

extern "C" fn set_cvar(context: *const c_void, name: Text, value: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the texts are valid for this call.
        status(
            slot.host
                .set_cvar(unsafe { name.as_str() }, unsafe { value.as_str() }),
        )
    })
}

extern "C" fn execute(context: *const c_void, command: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        status(slot.host.execute(unsafe { command.as_str() }))
    })
}

extern "C" fn print(context: *const c_void, text: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        status(slot.host.print(unsafe { text.as_str() }))
    })
}

extern "C" fn broadcast(context: *const c_void, command: Text) -> i32 {
    guarded(context, |slot| {
        // SAFETY: the text is valid for this call.
        status(slot.host.broadcast(unsafe { command.as_str() }))
    })
}

fn player_record(info: &PlayerInfo) -> PlayerRecord {
    PlayerRecord {
        client_id: info.client_id.get(),
        steam_id: info.steam_id,
        team: team_code(info.team),
        name: Text::new(&info.name),
    }
}

extern "C" fn player(context: *const c_void, client_id: i32, out: PlayerSink) -> i32 {
    guarded(context, |slot| {
        slot.host
            .player(ClientId::new(client_id))
            .map_or(NONE, |info| {
                out.push(&player_record(&info));
                0
            })
    })
}

extern "C" fn players(context: *const c_void, out: PlayerSink) -> i32 {
    guarded(context, |slot| {
        for info in slot.host.players() {
            out.push(&player_record(&info));
        }
        0
    })
}

fn spec_of(record: &SpecRecord) -> CommandSpec {
    let names = if record.names.is_null() {
        &[]
    } else {
        // SAFETY: the library passes `name_count` texts that are valid for this call.
        unsafe { slice::from_raw_parts(record.names, record.name_count) }
    };
    let channels = |pointer: *const i32, count: usize| {
        if pointer.is_null() {
            Vec::new()
        } else {
            // SAFETY: the library passes `count` numbers that are valid for this call.
            unsafe { slice::from_raw_parts(pointer, count) }
                .iter()
                .filter_map(|code| channel_from_code(*code))
                .collect()
        }
    };
    CommandSpec::new(
        // SAFETY: each name is valid for this call.
        names.iter().map(|name| unsafe { name.as_str() }),
    )
    .with_permission(record.permission)
    .with_channels(channels(record.channels, record.channel_count))
    .with_excluded_channels(channels(
        record.exclude_channels,
        record.exclude_channel_count,
    ))
    .with_client_cmd_pass(record.client_cmd_pass)
    .with_client_cmd_permission(record.client_cmd_perm)
    .with_prefix(record.prefix)
    // SAFETY: the usage is valid for this call.
    .with_usage(unsafe { record.usage.as_str() })
    .with_priority(priority_from_code(record.priority))
}

extern "C" fn register_command(
    context: *const c_void,
    spec: *const SpecRecord,
    handler: HandlerRecord,
    out_id: *mut u64,
    taken: TextSink,
) -> i32 {
    let handler = Arc::new(RemoteHandler::new(handler, context));
    guarded(context, |slot| {
        // SAFETY: the library passes a record that is valid for this call.
        let Some(spec) = (unsafe { spec.as_ref() }) else {
            return PANICKED;
        };
        match slot.host.register_command(spec_of(spec), handler) {
            Ok(id) => {
                // SAFETY: the library passes a place for the id that is valid for this call.
                unsafe { out_id.write(id.get()) };
                0
            }
            Err(CommandError::NoName) => COMMAND_NO_NAME,
            Err(CommandError::AlreadyRegistered(name)) => {
                taken.push(&name);
                COMMAND_REGISTERED
            }
            Err(_) => UNAVAILABLE,
        }
    })
}

extern "C" fn unregister_command(context: *const c_void, id: u64) -> i32 {
    guarded(context, |slot| {
        if slot
            .host
            .unregister_command(crate::command::CommandId::new(id))
        {
            0
        } else {
            NONE
        }
    })
}

/// A command of a library, as the host runs it.
struct RemoteHandler {
    record: HandlerRecord,
    context: *const c_void,
    stopped: AtomicBool,
}

// SAFETY: the library promises that the handler may be run from any thread, as it does with
// `CommandHandler: Send + Sync`. The context is the slot of the host, which is never freed.
unsafe impl Send for RemoteHandler {}
// SAFETY: see above.
unsafe impl Sync for RemoteHandler {}

impl RemoteHandler {
    fn new(record: HandlerRecord, context: *const c_void) -> Self {
        Self {
            record,
            context,
            stopped: AtomicBool::new(false),
        }
    }

    fn log(&self, level: i32, text: &str) {
        log_line(self.context, level, Text::new(text));
    }
}

extern "C" fn reply(context: *const c_void, text: Text) {
    // SAFETY: `context` points to the reply that `RemoteHandler::run` keeps alive during the call.
    let reply = unsafe { &*context.cast::<&dyn Fn(&str)>() };
    // SAFETY: the text is valid for this call.
    let _ = panic::catch_unwind(AssertUnwindSafe(|| reply(unsafe { text.as_str() })));
}

impl CommandHandler for RemoteHandler {
    fn run(&self, context: &CommandContext<'_>) -> CommandOutcome {
        if self.stopped.load(Ordering::Acquire) {
            return CommandOutcome::Done;
        }
        let words = context
            .words()
            .iter()
            .map(|word| Text::new(word))
            .collect::<Vec<_>>();
        let answer = |message: &str| context.reply(message);
        let answer: &dyn Fn(&str) = &answer;
        let call = CallRecord {
            caller: context.caller().get(),
            channel: channel_code(context.channel()),
            words: words.as_ptr(),
            word_count: words.len(),
            reply_context: (&raw const answer).cast(),
            reply,
        };

        let code = (self.record.run)(self.record.data, &raw const call);

        outcome_from_code(code).unwrap_or_else(|| {
            self.stopped.store(true, Ordering::Release);
            self.log(
                level::ERROR,
                "A command of a plugin in a library panicked. It does not run again.",
            );
            CommandOutcome::Done
        })
    }
}

impl Drop for RemoteHandler {
    fn drop(&mut self) {
        (self.record.release)(self.record.data);
    }
}

/// Why a library could not be connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[must_use]
pub enum ConnectError {
    /// The library was built for another version of the interface.
    VersionMismatch,
    /// The entry point failed with this code, for example because the plugin panicked.
    Failed(i32),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VersionMismatch => write!(
                f,
                "the library was built for another version of the interface than {ABI_VERSION}"
            ),
            Self::Failed(code) => write!(f, "the entry point of the library failed with {code}"),
        }
    }
}

impl Error for ConnectError {}

/// The signature of the entry point that [`export_plugin!`](crate::export_plugin) makes.
pub type EntryFn = unsafe extern "C" fn(*const HostTable, *mut PluginTable) -> i32;

/// A plugin that lives in a library, as the host sees it.
///
/// A plugin that panics gets no more events and answers like one that does nothing.
pub struct RemotePlugin {
    table: PluginTable,
    name: String,
    stopped: AtomicBool,
    log: LogFn,
}

impl fmt::Debug for RemotePlugin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemotePlugin")
            .field("name", &self.name)
            .field("stopped", &self.stopped)
            .finish_non_exhaustive()
    }
}

// SAFETY: the state of the plugin belongs to a `Plugin`, which is `Send` and `Sync`.
unsafe impl Send for RemotePlugin {}
// SAFETY: see above.
unsafe impl Sync for RemotePlugin {}

/// Connects the plugin of a library to the host.
///
/// # Errors
///
/// [`ConnectError::VersionMismatch`] if the library speaks another version of the interface, and
/// [`ConnectError::Failed`] if its entry point or the name of the plugin fails.
///
/// # Safety
///
/// `entry` must be the entry point of a library that stays loaded as long as the process lives,
/// made by [`export_plugin!`](crate::export_plugin) or something that keeps its contract.
pub unsafe fn connect(
    entry: EntryFn,
    host: Arc<dyn Host>,
    log: LogFn,
) -> Result<RemotePlugin, ConnectError> {
    let table = host_table(host, log);
    let mut plugin = core::mem::MaybeUninit::<PluginTable>::uninit();

    // SAFETY: the caller promises that `entry` keeps the contract, which is a valid table that
    // lives forever and a place for the table of the plugin.
    let code = unsafe { entry(table, plugin.as_mut_ptr()) };
    match code {
        0 => {}
        VERSION_MISMATCH => return Err(ConnectError::VersionMismatch),
        other => return Err(ConnectError::Failed(other)),
    }
    // SAFETY: the entry point returned `0`, so it wrote the table.
    let plugin = unsafe { plugin.assume_init() };
    if plugin.abi_version != ABI_VERSION {
        (plugin.release)(plugin.state);
        return Err(ConnectError::VersionMismatch);
    }

    let mut name = String::new();
    let code = (plugin.name)(plugin.state, TextSink::appending_to(&mut name));
    if code != 0 {
        (plugin.release)(plugin.state);
        return Err(ConnectError::Failed(code));
    }
    Ok(RemotePlugin {
        table: plugin,
        name,
        stopped: AtomicBool::new(false),
        log,
    })
}

impl RemotePlugin {
    /// Whether the plugin panicked, so that it gets no more events.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    fn event(&self, event: &str, call: impl FnOnce() -> i32) -> Option<i32> {
        if self.is_stopped() {
            return None;
        }
        let code = call();
        if code == PANICKED {
            self.stopped.store(true, Ordering::Release);
            (self.log)(
                level::ERROR,
                &format!(
                    "The plugin {} in a library panicked at the event {event}. It gets no more events.",
                    self.name
                ),
            );
            return None;
        }
        Some(code)
    }
}

impl Plugin for RemotePlugin {
    fn name(&self) -> &str {
        &self.name
    }

    fn init(&self, _host: &dyn Host) {
        let _ = self.event("init", || (self.table.init)(self.table.state));
    }

    fn chat(&self, _host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
        let record = ChatRecord {
            client_id: event.client_id.get(),
            scope: scope_code(event.scope),
            message: Text::new(event.message),
        };
        match self.event("chat", || {
            (self.table.chat)(self.table.state, &raw const record)
        }) {
            Some(1) => ChatVerdict::Block,
            _ => ChatVerdict::Allow,
        }
    }

    fn client_connect(&self, _host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
        let record = ConnectRecord {
            client_id: event.client_id.get(),
            kind: kind_code(event.kind),
        };
        let mut reason = String::new();
        let code = self.event("client_connect", || {
            (self.table.client_connect)(
                self.table.state,
                &raw const record,
                TextSink::appending_to(&mut reason),
            )
        });
        match code {
            Some(1) => ConnectVerdict::Reject(reason),
            _ => ConnectVerdict::Allow,
        }
    }

    fn client_disconnect(&self, _host: &dyn Host, event: &DisconnectEvent<'_>) {
        let record = DisconnectRecord {
            client_id: event.client_id.get(),
            reason: Text::new(event.reason),
        };
        let _ = self.event("client_disconnect", || {
            (self.table.client_disconnect)(self.table.state, &raw const record)
        });
    }

    fn new_game(&self, _host: &dyn Host, event: &NewGameEvent) {
        let _ = self.event("new_game", || {
            (self.table.new_game)(self.table.state, start_code(event.start))
        });
    }

    fn damage(&self, _host: &dyn Host, event: &DamageEvent) {
        let record = DamageRecord {
            target: event.target.get(),
            has_attacker: event.attacker.is_some(),
            attacker: event.attacker.map_or(0, ClientId::get),
            amount: event.amount,
            flags: event.flags,
            cause: cause_code(event.cause),
        };
        let _ = self.event("damage", || {
            (self.table.damage)(self.table.state, &raw const record)
        });
    }

    fn death(&self, _host: &dyn Host, event: &DeathEvent<'_>) {
        let record = death_record(event);
        let _ = self.event("death", || {
            (self.table.death)(self.table.state, &raw const record)
        });
    }

    fn kill(&self, _host: &dyn Host, event: &DeathEvent<'_>) {
        let record = death_record(event);
        let _ = self.event("kill", || {
            (self.table.kill)(self.table.state, &raw const record)
        });
    }
}

fn death_record(event: &DeathEvent<'_>) -> DeathRecord {
    DeathRecord {
        victim: event.victim.get(),
        has_killer: event.killer.is_some(),
        killer: event.killer.map_or(0, ClientId::get),
        cause: Text::new(event.cause),
        kind: death_kind_code(event.kind),
    }
}

impl Drop for RemotePlugin {
    fn drop(&mut self) {
        let release = self.table.release;
        let state = self.table.state;
        let _ = panic::catch_unwind(AssertUnwindSafe(|| release(state)));
    }
}

#[cfg(test)]
mod bridge_tests {
    use alloc::sync::Arc;
    use std::sync::Mutex;
    use std::thread;

    use pretty_assertions::assert_eq;

    use super::{ConnectError, RemotePlugin, connect, host_table};
    use crate::abi::plugin::{RemoteHost, entry};
    use crate::abi::{
        ABI_VERSION, HostTable, NONE, PANICKED, PluginTable, UNAVAILABLE, VERSION_MISMATCH, level,
    };
    use crate::command::{
        Channel, CommandContext, CommandError, CommandId, CommandOutcome, CommandSpec, Priority,
    };
    use crate::host::{Host, HostError};
    use crate::plugin::{
        ChatEvent, ChatVerdict, ClientKind, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent,
        DeathKind, DisconnectEvent, GameStart, NewGameEvent, Plugin,
    };
    use crate::testing::MemoryHost;
    use crate::types::{ChatScope, ClientId, MeansOfDeath, PlayerInfo, Team};

    static LOG: Mutex<Vec<(thread::ThreadId, i32, String)>> = Mutex::new(Vec::new());

    fn log(level: i32, text: &str) {
        if let Ok(mut lines) = LOG.lock() {
            lines.push((thread::current().id(), level, text.to_owned()));
        }
    }

    fn logged(needle: &str) -> Vec<(i32, String)> {
        let own = thread::current().id();
        LOG.lock()
            .map(|lines| {
                lines
                    .iter()
                    .filter(|(thread, _, text)| *thread == own && text.contains(needle))
                    .map(|(_, level, text)| (*level, text.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    struct Probe;

    impl Plugin for Probe {
        fn name(&self) -> &str {
            "probe"
        }

        fn init(&self, host: &dyn Host) {
            let _ = host.print(&format!("cvar {:?}", host.cvar("sv_hostname")));
            let _ = host.print(&format!("missing {:?}", host.cvar("nothing")));
            let _ = host.set_cvar("g_gametype", "4");
            let _ = host.execute("map campgrounds");
            let _ = host.broadcast("cp \"hi\"");
            let _ = host.print(&format!("players {:?}", host.players()));
            let _ = host.print(&format!("player1 {:?}", host.player(ClientId::new(1))));
            let _ = host.print(&format!("player9 {:?}", host.player(ClientId::new(9))));
            let spec = CommandSpec::new(["echo", "say"])
                .with_permission(3)
                .with_channels([Channel::Chat, Channel::Console])
                .with_excluded_channels([Channel::Tell])
                .with_client_cmd_pass(true)
                .with_client_cmd_permission(1)
                .with_prefix(false)
                .with_usage("!echo <text>")
                .with_priority(Priority::High);
            let echo = |context: &CommandContext<'_>| {
                context.reply(&format!(
                    "{} {:?} {}",
                    context.caller(),
                    context.channel(),
                    context.words().join("|")
                ));
                match context.words().len() {
                    1 => CommandOutcome::Usage,
                    2 => CommandOutcome::Stop,
                    3 => CommandOutcome::StopAll,
                    4 => CommandOutcome::StopEvent,
                    _ => CommandOutcome::Done,
                }
            };
            let _ = host.print(&format!(
                "register {:?}",
                host.register_command(spec, Arc::new(echo))
            ));
            let _ = host.print(&format!(
                "nameless {:?}",
                host.register_command(
                    CommandSpec::new(Vec::<String>::new()),
                    Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done)
                )
            ));
        }

        fn chat(&self, host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
            let _ = host.print(&format!(
                "chat {} {:?} {}",
                event.client_id, event.scope, event.message
            ));
            if event.message.contains("spam") {
                ChatVerdict::Block
            } else {
                ChatVerdict::Allow
            }
        }

        fn client_connect(&self, host: &dyn Host, event: &ConnectEvent) -> ConnectVerdict {
            let _ = host.print(&format!("connect {} {:?}", event.client_id, event.kind));
            if event.kind == ClientKind::Bot {
                ConnectVerdict::Reject("no bots".to_owned())
            } else {
                ConnectVerdict::Allow
            }
        }

        fn client_disconnect(&self, host: &dyn Host, event: &DisconnectEvent<'_>) {
            let _ = host.print(&format!("disconnect {} {}", event.client_id, event.reason));
        }

        fn new_game(&self, host: &dyn Host, event: &NewGameEvent) {
            let _ = host.print(&format!("new_game {:?}", event.start));
        }

        fn damage(&self, host: &dyn Host, event: &DamageEvent) {
            let _ = host.print(&format!(
                "damage {} {:?} {} {} {:?}",
                event.target, event.attacker, event.amount, event.flags, event.cause
            ));
        }

        fn death(&self, host: &dyn Host, event: &DeathEvent<'_>) {
            let _ = host.print(&format!(
                "death {} {:?} {} {:?}",
                event.victim, event.killer, event.cause, event.kind
            ));
        }

        fn kill(&self, host: &dyn Host, event: &DeathEvent<'_>) {
            let _ = host.print(&format!("kill {:?}", event.killer));
        }
    }

    unsafe extern "C" fn probe_entry(host: *const HostTable, out: *mut PluginTable) -> i32 {
        // SAFETY: the tests pass a table from `host_table` and a place for the plugin table.
        unsafe { entry(host, out, || Arc::new(Probe)) }
    }

    struct Boom;

    impl Plugin for Boom {
        fn name(&self) -> &str {
            "boom"
        }

        fn init(&self, host: &dyn Host) {
            let handler = |_: &CommandContext<'_>| -> CommandOutcome { panic!("in the command") };
            let _ = host.register_command(CommandSpec::new(["boom"]), Arc::new(handler));
        }

        fn chat(&self, _host: &dyn Host, _event: &ChatEvent<'_>) -> ChatVerdict {
            panic!("in the chat")
        }

        fn client_connect(&self, _host: &dyn Host, _event: &ConnectEvent) -> ConnectVerdict {
            ConnectVerdict::Reject("never seen".to_owned())
        }

        fn new_game(&self, _host: &dyn Host, _event: &NewGameEvent) {
            panic!("{}", String::from("in the new game"))
        }
    }

    unsafe extern "C" fn boom_entry(host: *const HostTable, out: *mut PluginTable) -> i32 {
        // SAFETY: the tests pass a table from `host_table` and a place for the plugin table.
        unsafe { entry(host, out, || Arc::new(Boom)) }
    }

    unsafe extern "C" fn unbuildable_entry(host: *const HostTable, out: *mut PluginTable) -> i32 {
        // SAFETY: the tests pass a table from `host_table` and a place for the plugin table.
        unsafe {
            entry(host, out, || -> Arc<dyn Plugin> {
                panic!("no plugin today")
            })
        }
    }

    unsafe extern "C" fn refusing_entry(_host: *const HostTable, _out: *mut PluginTable) -> i32 {
        VERSION_MISMATCH
    }

    unsafe extern "C" fn failing_entry(_host: *const HostTable, _out: *mut PluginTable) -> i32 {
        7
    }

    fn server() -> Arc<MemoryHost> {
        Arc::new(
            MemoryHost::default()
                .with_cvar("sv_hostname", "^1crimson arena")
                .with_player(PlayerInfo::new(
                    ClientId::new(1),
                    "^2bob",
                    76_561_198_000_000_001,
                    Team::Red,
                )),
        )
    }

    fn plugin_on(server: &Arc<MemoryHost>) -> RemotePlugin {
        // SAFETY: `probe_entry` keeps the contract of an entry point.
        unsafe { connect(probe_entry, server.clone(), log) }.expect("the probe should connect")
    }

    #[test]
    fn a_plugin_in_a_library_has_its_name_and_starts() {
        let host = server();
        let plugin = plugin_on(&host);

        plugin.init(host.as_ref());

        assert_eq!(plugin.name(), "probe");
        assert!(!plugin.is_stopped());
        assert!(format!("{plugin:?}").contains("probe"));
    }

    #[test]
    fn the_plugin_reads_and_acts_on_the_server_through_the_table() {
        let host = server();
        let plugin = plugin_on(&host);

        plugin.init(host.as_ref());

        assert_eq!(host.executed(), ["map campgrounds"]);
        assert_eq!(host.broadcasts(), ["cp \"hi\""]);
        let printed = host.printed();
        assert!(printed.contains(&r#"cvar Ok(Some("^1crimson arena"))"#.to_owned()));
        assert!(printed.contains(&"missing Ok(None)".to_owned()));
        assert!(
            printed
                .iter()
                .any(|text| text.starts_with("players [PlayerInfo")
                    && text.contains("^2bob")
                    && text.contains("76561198000000001"))
        );
        assert!(
            printed
                .iter()
                .any(|text| text.starts_with("player1 Some(PlayerInfo"))
        );
        assert!(printed.contains(&"player9 None".to_owned()));
        assert_eq!(host.cvar("g_gametype"), Ok(Some("4".to_owned())));
    }

    #[test]
    fn the_commands_of_the_plugin_reach_the_host_with_all_their_settings() {
        let host = server();
        let plugin = plugin_on(&host);

        plugin.init(host.as_ref());

        let specs = host.registered_commands();
        assert_eq!(specs.len(), 1);
        let spec = &specs[0];
        assert_eq!(spec.names, ["echo", "say"]);
        assert_eq!(spec.permission, 3);
        assert_eq!(spec.channels, [Channel::Chat, Channel::Console]);
        assert_eq!(spec.exclude_channels, [Channel::Tell]);
        assert!(spec.client_cmd_pass);
        assert_eq!(spec.client_cmd_perm, 1);
        assert!(!spec.prefix);
        assert_eq!(spec.usage, "!echo <text>");
        assert_eq!(spec.priority, Priority::High);
        assert!(host.printed().contains(&"nameless Err(NoName)".to_owned()));
    }

    #[test]
    fn a_command_of_the_plugin_runs_in_the_library_and_answers_through_the_host() {
        let host = server();
        let plugin = plugin_on(&host);
        plugin.init(host.as_ref());

        let usage = host.run_command(ClientId::new(4), Channel::Chat, "echo");
        let stop = host.run_command(ClientId::new(4), Channel::Console, "echo a");
        let stop_all = host.run_command(ClientId::new(4), Channel::Chat, "echo a b");
        let stop_event = host.run_command(ClientId::new(4), Channel::Chat, "echo a b c");
        let done = host.run_command(ClientId::new(4), Channel::Chat, "echo a b c d");

        assert_eq!(usage.map(|run| run.outcome), Some(CommandOutcome::Usage));
        assert_eq!(
            stop.as_ref().map(|run| run.outcome),
            Some(CommandOutcome::Stop)
        );
        assert_eq!(
            stop.map(|run| run.replies),
            Some(vec!["4 Console echo|a".to_owned()])
        );
        assert_eq!(
            stop_all.map(|run| run.outcome),
            Some(CommandOutcome::StopAll)
        );
        assert_eq!(
            stop_event.map(|run| run.outcome),
            Some(CommandOutcome::StopEvent)
        );
        assert_eq!(done.map(|run| run.outcome), Some(CommandOutcome::Done));
    }

    #[test]
    fn the_events_reach_the_plugin_with_all_their_data() {
        let host = server();
        let plugin = plugin_on(&host);
        let id = ClientId::new(3);

        let chat = plugin.chat(
            host.as_ref(),
            &ChatEvent::new(id, ChatScope::Team, "good game"),
        );
        let spam = plugin.chat(
            host.as_ref(),
            &ChatEvent::new(id, ChatScope::Everybody, "spam"),
        );
        let human = plugin.client_connect(host.as_ref(), &ConnectEvent::new(id, ClientKind::Human));
        let bot = plugin.client_connect(host.as_ref(), &ConnectEvent::new(id, ClientKind::Bot));
        plugin.client_disconnect(host.as_ref(), &DisconnectEvent::new(id, "bye"));
        plugin.new_game(host.as_ref(), &NewGameEvent::new(GameStart::Restart));
        plugin.damage(
            host.as_ref(),
            &DamageEvent::new(
                id,
                Some(ClientId::new(5)),
                40,
                4,
                MeansOfDeath::RocketSplash,
            ),
        );
        plugin.damage(
            host.as_ref(),
            &DamageEvent::new(id, None, 5, 0, MeansOfDeath::Lava),
        );
        let death = DeathEvent::new(id, Some(ClientId::new(5)), "ROCKET", DeathKind::TeamKill);
        plugin.death(host.as_ref(), &death);
        plugin.kill(host.as_ref(), &death);
        plugin.death(
            host.as_ref(),
            &DeathEvent::new(id, None, "LAVA", DeathKind::World),
        );

        assert_eq!(chat, ChatVerdict::Allow);
        assert_eq!(spam, ChatVerdict::Block);
        assert_eq!(human, ConnectVerdict::Allow);
        assert_eq!(bot, ConnectVerdict::Reject("no bots".to_owned()));
        assert_eq!(
            host.printed(),
            [
                "chat 3 Team good game",
                "chat 3 Everybody spam",
                "connect 3 Human",
                "connect 3 Bot",
                "disconnect 3 bye",
                "new_game Restart",
                "damage 3 Some(ClientId(5)) 40 4 RocketSplash",
                "damage 3 None 5 0 Lava",
                "death 3 Some(ClientId(5)) ROCKET TeamKill",
                "kill Some(ClientId(5))",
                "death 3 None LAVA World",
            ]
        );
    }

    #[test]
    fn a_panic_in_the_library_stops_the_plugin_and_leaves_the_server_running() {
        let host = server();
        // SAFETY: `boom_entry` keeps the contract of an entry point.
        let plugin =
            unsafe { connect(boom_entry, host.clone(), log) }.expect("boom should connect");
        let id = ClientId::new(2);

        let first = plugin.chat(
            host.as_ref(),
            &ChatEvent::new(id, ChatScope::Everybody, "hi"),
        );
        let stopped = plugin.is_stopped();
        let connect =
            plugin.client_connect(host.as_ref(), &ConnectEvent::new(id, ClientKind::Human));
        plugin.new_game(host.as_ref(), &NewGameEvent::new(GameStart::NewMap));

        assert_eq!(first, ChatVerdict::Allow);
        assert!(stopped);
        assert_eq!(connect, ConnectVerdict::Allow);
        assert!(
            logged("Panic at the event chat: in the chat")
                .iter()
                .all(|(l, _)| *l == level::ERROR)
        );
        assert_eq!(logged("Panic at the event chat: in the chat").len(), 1);
        assert_eq!(
            logged("The plugin boom in a library panicked at the event chat").len(),
            1
        );
        assert!(logged("Panic at the event new_game").is_empty());
    }

    #[test]
    fn a_panic_with_a_string_payload_keeps_its_message() {
        let host = server();
        // SAFETY: `boom_entry` keeps the contract of an entry point.
        let plugin =
            unsafe { connect(boom_entry, host.clone(), log) }.expect("boom should connect");

        plugin.new_game(host.as_ref(), &NewGameEvent::new(GameStart::NewMap));

        assert_eq!(
            logged("Panic at the event new_game: in the new game").len(),
            1
        );
    }

    #[test]
    fn a_command_that_panics_does_not_run_again() {
        let host = server();
        // SAFETY: `boom_entry` keeps the contract of an entry point.
        let plugin =
            unsafe { connect(boom_entry, host.clone(), log) }.expect("boom should connect");
        plugin.init(host.as_ref());

        let first = host.run_command(ClientId::new(1), Channel::Chat, "!boom");
        let second = host.run_command(ClientId::new(1), Channel::Chat, "!boom");

        assert_eq!(first.map(|run| run.outcome), Some(CommandOutcome::Done));
        assert_eq!(second.map(|run| run.outcome), Some(CommandOutcome::Done));
        assert_eq!(logged("A command panicked: in the command").len(), 1);
        assert_eq!(
            logged("A command of a plugin in a library panicked").len(),
            1
        );
    }

    #[test]
    fn a_library_that_cannot_be_connected_says_why() {
        let host = server();

        // SAFETY: the entry points keep the contract that `connect` needs, or fail before it matters.
        let refused = unsafe { connect(refusing_entry, host.clone(), log) };
        // SAFETY: see above.
        let failed = unsafe { connect(failing_entry, host.clone(), log) };
        // SAFETY: see above.
        let unbuildable = unsafe { connect(unbuildable_entry, host.clone(), log) };

        assert_eq!(refused.map(|_| ()), Err(ConnectError::VersionMismatch));
        assert_eq!(failed.map(|_| ()), Err(ConnectError::Failed(7)));
        assert_eq!(unbuildable.map(|_| ()), Err(ConnectError::Failed(PANICKED)));
        assert_eq!(
            logged("The plugin could not be made: no plugin today").len(),
            1
        );
        assert!(
            ConnectError::VersionMismatch
                .to_string()
                .contains(&ABI_VERSION.to_string())
        );
        assert!(ConnectError::Failed(7).to_string().contains('7'));
    }

    #[test]
    fn the_entry_point_refuses_a_table_of_another_version_and_a_missing_one() {
        let mut table = *host_table(server(), log);
        table.abi_version = ABI_VERSION + 1;
        let table: &'static HostTable = Box::leak(Box::new(table));
        let mut out = core::mem::MaybeUninit::<PluginTable>::uninit();

        // SAFETY: the table lives forever and `out` is a place for a plugin table.
        let other = unsafe { probe_entry(table, out.as_mut_ptr()) };
        // SAFETY: a null table is refused before anything is written.
        let none = unsafe { probe_entry(core::ptr::null(), out.as_mut_ptr()) };

        assert_eq!(other, VERSION_MISMATCH);
        assert_eq!(none, UNAVAILABLE);
    }

    struct Down;

    impl Host for Down {
        fn cvar(&self, _name: &str) -> Result<Option<String>, HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn set_cvar(&self, _name: &str, _value: &str) -> Result<(), HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn execute(&self, _command: &str) -> Result<(), HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn print(&self, _text: &str) -> Result<(), HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn broadcast(&self, _command: &str) -> Result<(), HostError> {
            Err(HostError::EngineUnavailable)
        }

        fn player(&self, _client_id: ClientId) -> Option<PlayerInfo> {
            None
        }

        fn players(&self) -> Vec<PlayerInfo> {
            Vec::new()
        }

        fn register_command(
            &self,
            _spec: CommandSpec,
            _handler: Arc<dyn crate::command::CommandHandler>,
        ) -> Result<CommandId, CommandError> {
            Err(CommandError::Failed)
        }

        fn unregister_command(&self, _id: CommandId) -> bool {
            false
        }
    }

    #[test]
    fn a_host_that_is_down_answers_with_errors() {
        let table: &'static HostTable = host_table(Arc::new(Down), log);
        let remote = RemoteHost::new(table);

        assert_eq!(remote.cvar("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.set_cvar("a", "b"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.execute("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.print("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.broadcast("a"), Err(HostError::EngineUnavailable));
        assert_eq!(remote.player(ClientId::new(1)), None);
        assert_eq!(remote.players(), []);
        assert_eq!(
            remote
                .register_command(
                    CommandSpec::new(["a"]),
                    Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done)
                )
                .map(|_| ()),
            Err(CommandError::Failed)
        );
        assert!(!remote.unregister_command(CommandId::new(1)));
    }

    #[test]
    fn a_command_is_removed_through_the_table() {
        let host = server();
        let table = host_table(host.clone(), log);
        let remote = RemoteHost::new(table);
        let id = remote
            .register_command(
                CommandSpec::new(["gone"]),
                Arc::new(|_: &CommandContext<'_>| CommandOutcome::Done),
            )
            .expect("the command should register");

        assert_eq!(host.registered_commands().len(), 1);
        assert!(remote.unregister_command(id));
        assert!(!remote.unregister_command(id));
        assert_eq!(host.registered_commands().len(), 0);
        assert_eq!((table.unregister_command)(table.context, id.get()), NONE);
    }
}

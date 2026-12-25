//! Runs the plugins that are written in Rust next to the ones in Python.
//!
//! A plugin is queued with [`register_plugin`] and started at the point where the Python plugins
//! start. It gets the [`PluginHost`], which reads and acts on the server through the ports, and it
//! hears the events of the game as a subscriber of the event hub.

use alloc::sync::{Arc, Weak};
use core::mem;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, Ordering};
use std::panic;
use std::sync::Once;

use log::{error, info};
use parking_lot::Mutex;
use shinqlx_plugin_api as api;

use crate::composition;
use crate::domain::EngineUnavailable;
use crate::domain::commands::{
    ChannelKind, CommandContext, CommandError, CommandHandler, CommandId, CommandOutcome,
    CommandSpec,
};
use crate::domain::event_hub::SubscriptionId;
use crate::domain::game_events::{ChatScope, GameEvents};
use crate::domain::player_death::{DeathKind, PlayerDeath, StatsPlayer};
use crate::domain::priority::Priority;

mod library;

const TEAM_RED: i32 = 1;
const TEAM_BLUE: i32 = 2;
const TEAM_SPECTATOR: i32 = 3;

/// Plugins that wait for the server to start, then the plugins that are running already.
enum Queue {
    Waiting(Vec<Arc<dyn api::Plugin>>),
    Started,
}

impl Queue {
    /// Queues the plugin; hands it back when the server runs already so that it starts at once.
    fn add(&mut self, plugin: Arc<dyn api::Plugin>) -> Option<Arc<dyn api::Plugin>> {
        match self {
            Self::Waiting(waiting) => {
                waiting.push(plugin);
                None
            }
            Self::Started => Some(plugin),
        }
    }

    /// The plugins that waited, in the order of their registration; later calls give none.
    fn start(&mut self) -> Vec<Arc<dyn api::Plugin>> {
        match mem::replace(self, Self::Started) {
            Self::Waiting(waiting) => waiting,
            Self::Started => Vec::new(),
        }
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::Waiting(Vec::new()));

type KnownHandlers = Vec<(Weak<dyn api::CommandHandler>, Weak<dyn CommandHandler>)>;

// The registry spots a handler that is registered twice by its address, so one handler of a plugin
// keeps one wrapper for as long as the registry holds the command. The cache holds no strong
// reference, so a command that is unregistered leaves nothing behind.
static HANDLERS: Mutex<KnownHandlers> = Mutex::new(Vec::new());

/// Registers a plugin that is written in Rust.
///
/// Call it before the server starts, for example from a constructor of the library that holds the
/// plugin. The plugin starts together with the Python plugins: its [`init`](api::Plugin::init) runs
/// and it hears the events of the game. A plugin that is registered after that starts at once.
pub fn register_plugin(plugin: Arc<dyn api::Plugin>) {
    register_in(&QUEUE, plugin);
}

pub(crate) fn start() {
    start_all(&QUEUE);
}

static LIBRARIES: Once = Once::new();

/// Loads the libraries that `qlx_rustPlugins` names, once, when the first game starts and the
/// cvars can be read. The plugins start at once, as late plugins do.
pub(crate) fn load_libraries() {
    LIBRARIES.call_once(|| {
        library::create_cvars();
        for plugin in library::configured_plugins() {
            register_in(&QUEUE, plugin);
        }
    });
}

fn register_in(queue: &Mutex<Queue>, plugin: Arc<dyn api::Plugin>) -> Option<SubscriptionId> {
    let late = queue.lock().add(plugin);
    late.and_then(start_plugin)
}

fn start_all(queue: &Mutex<Queue>) -> Vec<SubscriptionId> {
    let waiting = queue.lock().start();
    waiting.into_iter().filter_map(start_plugin).collect()
}

/// Starts a plugin; a plugin whose `init` panics is not started.
fn start_plugin(plugin: Arc<dyn api::Plugin>) -> Option<SubscriptionId> {
    let subscriber = PluginSubscriber::new(plugin);
    info!(target: "shinqlx", "Starting the Rust plugin {}.", subscriber.name);
    if let Err(message) = catch(|| subscriber.plugin.init(&PluginHost)) {
        error!(
            target: "shinqlx",
            "The Rust plugin {} panicked in init: {message}. It is not started.",
            subscriber.name
        );
        return None;
    }

    Some(composition::subscribe_events(
        Priority::Normal,
        Arc::new(subscriber),
    ))
}

fn unavailable(_error: EngineUnavailable) -> api::HostError {
    api::HostError::EngineUnavailable
}

fn api_channel(channel: ChannelKind) -> api::Channel {
    match channel {
        ChannelKind::Chat => api::Channel::Chat,
        ChannelKind::RedTeamChat => api::Channel::RedTeamChat,
        ChannelKind::BlueTeamChat => api::Channel::BlueTeamChat,
        ChannelKind::FreeChat => api::Channel::FreeChat,
        ChannelKind::SpectatorChat => api::Channel::SpectatorChat,
        ChannelKind::Tell => api::Channel::Tell,
        ChannelKind::Console => api::Channel::Console,
        ChannelKind::ClientCommand => api::Channel::ClientCommand,
    }
}

// The API enums are non-exhaustive, so a channel that a newer API crate adds is unknown here.
fn domain_channel(channel: api::Channel) -> Option<ChannelKind> {
    match channel {
        api::Channel::Chat => Some(ChannelKind::Chat),
        api::Channel::RedTeamChat => Some(ChannelKind::RedTeamChat),
        api::Channel::BlueTeamChat => Some(ChannelKind::BlueTeamChat),
        api::Channel::FreeChat => Some(ChannelKind::FreeChat),
        api::Channel::SpectatorChat => Some(ChannelKind::SpectatorChat),
        api::Channel::Tell => Some(ChannelKind::Tell),
        api::Channel::Console => Some(ChannelKind::Console),
        api::Channel::ClientCommand => Some(ChannelKind::ClientCommand),
        _ => None,
    }
}

fn domain_priority(priority: api::Priority) -> Priority {
    match priority {
        api::Priority::Highest => Priority::Highest,
        api::Priority::High => Priority::High,
        api::Priority::Low => Priority::Low,
        api::Priority::Lowest => Priority::Lowest,
        _ => Priority::Normal,
    }
}

fn domain_outcome(outcome: api::CommandOutcome) -> CommandOutcome {
    match outcome {
        api::CommandOutcome::Stop => CommandOutcome::Stop,
        api::CommandOutcome::StopAll => CommandOutcome::StopAll,
        api::CommandOutcome::StopEvent => CommandOutcome::StopEvent,
        api::CommandOutcome::Usage => CommandOutcome::Usage,
        _ => CommandOutcome::Done,
    }
}

// The registry compares the typed name in lower case, so the names have to be lower case as well.
fn domain_spec(spec: &api::CommandSpec) -> CommandSpec {
    CommandSpec {
        names: spec.names.iter().map(|name| name.to_lowercase()).collect(),
        permission: spec.permission,
        channels: spec
            .channels
            .iter()
            .filter_map(|channel| domain_channel(*channel))
            .collect(),
        exclude_channels: spec
            .exclude_channels
            .iter()
            .filter_map(|channel| domain_channel(*channel))
            .collect(),
        client_cmd_pass: spec.client_cmd_pass,
        client_cmd_perm: spec.client_cmd_perm,
        prefix: spec.prefix,
        usage: spec.usage.clone(),
        priority: domain_priority(spec.priority),
    }
}

fn api_team(team: i32) -> api::Team {
    match team {
        TEAM_RED => api::Team::Red,
        TEAM_BLUE => api::Team::Blue,
        TEAM_SPECTATOR => api::Team::Spectator,
        _ => api::Team::Free,
    }
}

/// The causes in the order of the game's `meansOfDeath_t`, so the number of the game is the index.
const CAUSES: [api::MeansOfDeath; 34] = [
    api::MeansOfDeath::Unknown,
    api::MeansOfDeath::Shotgun,
    api::MeansOfDeath::Gauntlet,
    api::MeansOfDeath::Machinegun,
    api::MeansOfDeath::Grenade,
    api::MeansOfDeath::GrenadeSplash,
    api::MeansOfDeath::Rocket,
    api::MeansOfDeath::RocketSplash,
    api::MeansOfDeath::Plasma,
    api::MeansOfDeath::PlasmaSplash,
    api::MeansOfDeath::Railgun,
    api::MeansOfDeath::Lightning,
    api::MeansOfDeath::Bfg,
    api::MeansOfDeath::BfgSplash,
    api::MeansOfDeath::Water,
    api::MeansOfDeath::Slime,
    api::MeansOfDeath::Lava,
    api::MeansOfDeath::Crush,
    api::MeansOfDeath::Telefrag,
    api::MeansOfDeath::Falling,
    api::MeansOfDeath::Suicide,
    api::MeansOfDeath::TargetLaser,
    api::MeansOfDeath::TriggerHurt,
    api::MeansOfDeath::Nail,
    api::MeansOfDeath::Chaingun,
    api::MeansOfDeath::ProximityMine,
    api::MeansOfDeath::Kamikaze,
    api::MeansOfDeath::Juiced,
    api::MeansOfDeath::Grapple,
    api::MeansOfDeath::SwitchTeams,
    api::MeansOfDeath::Thaw,
    api::MeansOfDeath::LightningDischarge,
    api::MeansOfDeath::Hmg,
    api::MeansOfDeath::RailgunHeadshot,
];

fn api_cause(means_of_death: i32) -> api::MeansOfDeath {
    usize::try_from(means_of_death)
        .ok()
        .and_then(|index| CAUSES.get(index))
        .copied()
        .unwrap_or_default()
}

fn api_death_kind(kind: DeathKind) -> api::DeathKind {
    match kind {
        DeathKind::Kill => api::DeathKind::Kill,
        DeathKind::TeamKill => api::DeathKind::TeamKill,
        DeathKind::Suicide => api::DeathKind::Suicide,
        DeathKind::World => api::DeathKind::World,
    }
}

/// The slot of a player of the stats: by Steam ID where there is one, else by name, as the Python
/// plugins find them.
fn client_of(player: &StatsPlayer) -> Option<api::ClientId> {
    use api::Host as _;

    PluginHost
        .players()
        .into_iter()
        .find(|info| match player.steam_id {
            Some(steam_id) => u64::try_from(steam_id) == Ok(info.steam_id),
            None => info.name == player.name,
        })
        .map(|info| info.client_id)
}

fn api_scope(scope: ChatScope) -> api::ChatScope {
    match scope {
        ChatScope::Everybody => api::ChatScope::Everybody,
        ChatScope::Team => api::ChatScope::Team,
    }
}

fn wrapped(handler: &Arc<dyn api::CommandHandler>) -> Arc<dyn CommandHandler> {
    let mut known = HANDLERS.lock();
    known.retain(|(_, wrapper)| wrapper.strong_count() > 0);
    let wanted = Arc::downgrade(handler);
    if let Some(wrapper) = known
        .iter()
        .find(|(own, _)| Weak::ptr_eq(own, &wanted))
        .and_then(|(_, wrapper)| wrapper.upgrade())
    {
        return wrapper;
    }
    let wrapper: Arc<dyn CommandHandler> = Arc::new(NativeHandler::new(Arc::clone(handler)));
    known.push((wanted, Arc::downgrade(&wrapper)));
    wrapper
}

/// The command of a plugin as the registry runs it, until the command panics.
struct NativeHandler {
    handler: Arc<dyn api::CommandHandler>,
    stopped: AtomicBool,
}

impl NativeHandler {
    fn new(handler: Arc<dyn api::CommandHandler>) -> Self {
        Self {
            handler,
            stopped: AtomicBool::new(false),
        }
    }
}

impl CommandHandler for NativeHandler {
    fn run(&self, context: &CommandContext<'_>) -> CommandOutcome {
        if self.stopped.load(Ordering::Relaxed) {
            return CommandOutcome::Done;
        }

        let reply = |message: &str| context.reply(message);
        let call = api::CommandContext::new(
            api::ClientId::new(context.caller.client_id),
            api_channel(context.channel),
            context.words.clone(),
            &PluginHost,
            &reply,
        );
        catch(|| self.handler.run(&call)).map_or_else(
            |message| {
                self.stopped.store(true, Ordering::Relaxed);
                error!(
                    target: "shinqlx",
                    "The command {} of a Rust plugin panicked: {message}. It does not run again.",
                    context.words.first().copied().unwrap_or("without a name")
                );
                CommandOutcome::Done
            },
            domain_outcome,
        )
    }
}

/// What the plugins read and do on the server, through the ports of the composition.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PluginHost;

impl api::Host for PluginHost {
    fn cvar(&self, name: &str) -> Result<Option<String>, api::HostError> {
        composition::cvars().get(name).map_err(unavailable)
    }

    fn set_cvar(&self, name: &str, value: &str) -> Result<(), api::HostError> {
        composition::cvars()
            .set(name, value, false)
            .map_err(unavailable)
    }

    fn execute(&self, command: &str) -> Result<(), api::HostError> {
        composition::console().execute(command).map_err(unavailable)
    }

    fn print(&self, text: &str) -> Result<(), api::HostError> {
        composition::console().print(text).map_err(unavailable)
    }

    fn broadcast(&self, command: &str) -> Result<(), api::HostError> {
        composition::console()
            .broadcast(command)
            .map_err(unavailable)
    }

    fn player(&self, client_id: api::ClientId) -> Option<api::PlayerInfo> {
        let players = composition::players();
        let id = client_id.get();
        let client = players.client(id).filter(|client| !client.is_free())?;
        let entity = players.entity(id);
        let team = api_team(entity.as_ref().map_or(0, |entity| entity.team));
        Some(api::PlayerInfo::new(
            client_id,
            entity.as_ref().map_or("", |entity| entity.name.as_str()),
            client.steam_id,
            team,
        ))
    }

    fn players(&self) -> Vec<api::PlayerInfo> {
        let max_clients = composition::players().max_clients().unwrap_or(0);
        (0..max_clients)
            .filter_map(|id| self.player(api::ClientId::new(id)))
            .collect()
    }

    fn register_command(
        &self,
        spec: api::CommandSpec,
        handler: Arc<dyn api::CommandHandler>,
    ) -> Result<api::CommandId, api::CommandError> {
        composition::commands()
            .register(domain_spec(&spec), wrapped(&handler))
            .map(|id| api::CommandId::new(id.get()))
            .map_err(|error| match error {
                CommandError::NoName => api::CommandError::NoName,
                CommandError::AlreadyRegistered(name) => api::CommandError::AlreadyRegistered(name),
            })
    }

    fn unregister_command(&self, id: api::CommandId) -> bool {
        composition::commands().unregister(CommandId::from_raw(id.get()))
    }
}

/// Runs code of a plugin and hands a panic back as its message.
///
/// The hooks of the engine are `extern "C"`, so a panic that reaches them ends the whole server.
/// The plugins are code of third parties, so a panic has to stay inside the call of the plugin.
fn catch<R>(run: impl FnOnce() -> R) -> Result<R, String> {
    panic::catch_unwind(AssertUnwindSafe(run)).map_err(|payload| {
        payload
            .downcast_ref::<&str>()
            .map(|message| (*message).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "without a message".to_owned())
    })
}

/// Hands the events of the game to one plugin, until the plugin panics.
struct PluginSubscriber {
    plugin: Arc<dyn api::Plugin>,
    name: String,
    stopped: AtomicBool,
}

impl PluginSubscriber {
    fn new(plugin: Arc<dyn api::Plugin>) -> Self {
        let name = catch(|| plugin.name().to_owned()).unwrap_or_else(|_| "unnamed".to_owned());
        Self {
            plugin,
            name,
            stopped: AtomicBool::new(false),
        }
    }

    /// Runs the reaction of the plugin to an event. A plugin that panicked gets no more events and
    /// `fallback` stands for what it would have answered.
    fn guarded<R>(&self, event: &str, fallback: R, run: impl FnOnce(&dyn api::Plugin) -> R) -> R {
        if self.stopped.load(Ordering::Relaxed) {
            return fallback;
        }

        catch(|| run(self.plugin.as_ref())).unwrap_or_else(|message| {
            self.stopped.store(true, Ordering::Relaxed);
            error!(
                target: "shinqlx",
                "The Rust plugin {} panicked at the event {event}: {message}. It gets no more events.",
                self.name
            );
            fallback
        })
    }
}

impl GameEvents for PluginSubscriber {
    fn chat(&self, client_id: i32, scope: ChatScope, message: &str) -> bool {
        let event = api::ChatEvent::new(api::ClientId::new(client_id), api_scope(scope), message);
        self.guarded("chat", true, |plugin| {
            plugin.chat(&PluginHost, &event) != api::ChatVerdict::Block
        })
    }

    fn client_connect(&self, client_id: i32, is_bot: bool) -> Option<String> {
        let kind = if is_bot {
            api::ClientKind::Bot
        } else {
            api::ClientKind::Human
        };
        let event = api::ConnectEvent::new(api::ClientId::new(client_id), kind);
        self.guarded("client_connect", None, |plugin| {
            match plugin.client_connect(&PluginHost, &event) {
                api::ConnectVerdict::Reject(reason) => Some(reason),
                _ => None,
            }
        })
    }

    fn client_disconnect(&self, client_id: i32, reason: &str) {
        let event = api::DisconnectEvent::new(api::ClientId::new(client_id), reason);
        self.guarded("client_disconnect", (), |plugin| {
            plugin.client_disconnect(&PluginHost, &event);
        });
    }

    fn new_game(&self, restart: bool) {
        let start = if restart {
            api::GameStart::Restart
        } else {
            api::GameStart::NewMap
        };
        let event = api::NewGameEvent::new(start);
        self.guarded("new_game", (), |plugin| {
            plugin.new_game(&PluginHost, &event);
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
        let event = api::DamageEvent::new(
            api::ClientId::new(target_client_id),
            attacker_client_id.map(api::ClientId::new),
            damage,
            dflags,
            api_cause(means_of_death),
        );
        self.guarded("damage", (), |plugin| {
            plugin.damage(&PluginHost, &event);
        });
    }

    fn player_death(&self, death: &PlayerDeath) {
        let Some(victim) = client_of(&death.victim) else {
            return;
        };
        let killer = death.killer.as_ref().and_then(client_of);
        let event = api::DeathEvent::new(victim, killer, &death.cause, api_death_kind(death.kind));
        self.guarded("death", (), |plugin| {
            plugin.death(&PluginHost, &event);
        });
        if killer.is_some() {
            self.guarded("kill", (), |plugin| {
                plugin.kill(&PluginHost, &event);
            });
        }
    }
}

/// Entry points for the criterion benchmarks. Not part of the stable API of this crate.
#[cfg(feature = "bench-support")]
pub mod bench_support {
    use alloc::sync::Arc;

    use shinqlx_plugin_api as api;

    use super::PluginSubscriber;
    use crate::domain::event_hub::EventHub;
    use crate::domain::game_events::GameEvents;
    use crate::domain::priority::Priority;
    use crate::python::PythonGameEvents;

    struct Idle;

    impl api::Plugin for Idle {
        fn name(&self) -> &str {
            "idle"
        }
    }

    /// The event hub with the Python plugins and some Rust plugins that do nothing.
    #[derive(Debug)]
    pub struct HubBench {
        hub: EventHub,
    }

    impl HubBench {
        /// A hub with the Python plugins and `plugins` Rust plugins that hear every event.
        #[must_use]
        pub fn new(plugins: usize) -> Self {
            let hub = EventHub::default();
            hub.subscribe(Priority::Normal, Arc::new(PythonGameEvents));
            for _ in 0..plugins {
                let plugin: Arc<dyn api::Plugin> = Arc::new(Idle);
                hub.subscribe(Priority::Normal, Arc::new(PluginSubscriber::new(plugin)));
            }
            Self { hub }
        }

        /// The frame event that the engine raises every frame.
        pub fn frame(&self) {
            self.hub.frame();
        }

        /// A command of a client, the length of what goes on to the game.
        #[must_use]
        pub fn client_command(&self, command: &str) -> Option<usize> {
            self.hub
                .client_command(3, command)
                .map(|passed| passed.len())
        }
    }

    impl HubBench {
        /// A hit on a player, which the engine raises for every hit.
        pub fn damage(&self, amount: i32) {
            self.hub.damage(3, Some(5), amount, 0, 7);
        }
    }

    /// The frame event the way the engine raised it before the hub: the Python plugins alone.
    pub fn python_frame() {
        PythonGameEvents.frame();
    }

    /// A hit on a player the way the engine raised it before the hub.
    pub fn python_damage(amount: i32) {
        PythonGameEvents.damage(3, Some(5), amount, 0, 7);
    }

    /// A command of a client the way the engine raised it before the hub.
    #[must_use]
    pub fn python_client_command(command: &str) -> Option<usize> {
        PythonGameEvents
            .client_command(3, command)
            .map(|passed| passed.len())
    }
}

#[cfg(test)]
mod rust_plugins_tests {
    use alloc::sync::Arc;
    use core::cell::RefCell;
    use std::panic;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;
    use rstest::rstest;
    use serial_test::serial;
    use shinqlx_plugin_api as api;
    use shinqlx_plugin_api::Host;

    use super::{
        HANDLERS, PluginHost, PluginSubscriber, Queue, api_cause, api_channel, api_death_kind,
        api_scope, api_team, catch, domain_channel, domain_outcome, domain_priority, domain_spec,
        register_in, start_all, unavailable, wrapped,
    };
    use crate::composition;
    use crate::domain::EngineUnavailable;
    use crate::domain::commands::{
        Caller, ChannelKind, CommandContext, CommandOutcome, CommandRegistry,
    };
    use crate::domain::console::memory::MemoryConsole;
    use crate::domain::cvar::memory::MemoryCvars;
    use crate::domain::game_events::{ChatScope, GameEvents};
    use crate::domain::player_death::{DeathKind, PlayerDeath};
    use crate::domain::players::memory::MemoryPlayers;
    use crate::domain::players::{CLIENT_ACTIVE, CLIENT_FREE};
    use crate::domain::priority::Priority;
    use crate::engine::types::meansOfDeath_t;

    #[derive(Default)]
    struct Recorder {
        seen: Mutex<Vec<String>>,
        verdict_is_strict: bool,
    }

    impl Recorder {
        fn strict() -> Self {
            Self {
                verdict_is_strict: true,
                ..Self::default()
            }
        }

        fn seen(&self) -> Vec<String> {
            self.seen.lock().clone()
        }
    }

    impl api::Plugin for Recorder {
        fn name(&self) -> &str {
            "recorder"
        }

        fn init(&self, _host: &dyn Host) {
            self.seen.lock().push("init".to_owned());
        }

        fn chat(&self, _host: &dyn Host, event: &api::ChatEvent<'_>) -> api::ChatVerdict {
            self.seen.lock().push(format!(
                "chat {} {:?} {}",
                event.client_id, event.scope, event.message
            ));
            if self.verdict_is_strict {
                api::ChatVerdict::Block
            } else {
                api::ChatVerdict::Allow
            }
        }

        fn client_connect(
            &self,
            _host: &dyn Host,
            event: &api::ConnectEvent,
        ) -> api::ConnectVerdict {
            self.seen
                .lock()
                .push(format!("connect {} {:?}", event.client_id, event.kind));
            if self.verdict_is_strict {
                api::ConnectVerdict::Reject("closed".to_owned())
            } else {
                api::ConnectVerdict::Allow
            }
        }

        fn client_disconnect(&self, _host: &dyn Host, event: &api::DisconnectEvent<'_>) {
            self.seen
                .lock()
                .push(format!("disconnect {} {}", event.client_id, event.reason));
        }

        fn new_game(&self, _host: &dyn Host, event: &api::NewGameEvent) {
            self.seen.lock().push(format!("new_game {:?}", event.start));
        }

        fn damage(&self, _host: &dyn Host, event: &api::DamageEvent) {
            self.seen.lock().push(format!(
                "damage {} {:?} {} {} {:?}",
                event.target, event.attacker, event.amount, event.flags, event.cause
            ));
        }

        fn death(&self, _host: &dyn Host, event: &api::DeathEvent<'_>) {
            self.seen.lock().push(format!(
                "death {} {:?} {} {:?}",
                event.victim, event.killer, event.cause, event.kind
            ));
        }

        fn kill(&self, _host: &dyn Host, event: &api::DeathEvent<'_>) {
            self.seen.lock().push(format!(
                "kill {} {:?}",
                event.killer.map_or(-1, api::ClientId::get),
                event.victim
            ));
        }
    }

    fn death_with(fields: &str) -> PlayerDeath {
        PlayerDeath::from_message(&format!(r#"{{"DATA":{{{fields}}},"TYPE":"PLAYER_DEATH"}}"#))
            .expect("the message should be a death")
    }

    fn players_alice_and_bob() -> impl Drop {
        let players = MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(1, CLIENT_ACTIVE, r"\name\Alice", 76_561_198_000_000_001)
            .with_entity(1, "Alice", 1, 0)
            .with_client(2, CLIENT_ACTIVE, r"\name\Bob", 0)
            .with_entity(2, "Bob", 2, 0);
        composition::replace_players(players)
    }

    #[test]
    #[serial]
    fn a_kill_reaches_the_plugin_as_death_and_kill_with_both_slots() {
        let _reset = players_alice_and_bob();
        let recorder = Arc::new(Recorder::default());
        let subscriber = PluginSubscriber::new(recorder.clone());

        subscriber.player_death(&death_with(
            r#""KILLER":{"NAME":"Alice","STEAM_ID":"76561198000000001"},"MOD":"ROCKET","VICTIM":{"NAME":"Bob","STEAM_ID":"0"}"#,
        ));

        assert_eq!(
            recorder.seen(),
            [
                "death 2 Some(ClientId(1)) ROCKET Kill",
                "kill 1 ClientId(2)"
            ]
        );
    }

    #[test]
    #[serial]
    fn a_death_by_the_world_has_no_killer_and_no_kill() {
        let _reset = players_alice_and_bob();
        let recorder = Arc::new(Recorder::default());
        let subscriber = PluginSubscriber::new(recorder.clone());

        subscriber.player_death(&death_with(
            r#""KILLER":null,"MOD":"LAVA","VICTIM":{"NAME":"Bob"}"#,
        ));

        assert_eq!(recorder.seen(), ["death 2 None LAVA World"]);
    }

    #[test]
    #[serial]
    fn a_death_of_a_player_who_is_gone_is_not_reported() {
        let _reset = players_alice_and_bob();
        let recorder = Arc::new(Recorder::default());
        let subscriber = PluginSubscriber::new(recorder.clone());

        subscriber.player_death(&death_with(r#""MOD":"LAVA","VICTIM":{"NAME":"Eve"}"#));
        subscriber.player_death(&death_with(
            r#""MOD":"LAVA","VICTIM":{"NAME":"Eve","STEAM_ID":"76561198000000001"}"#,
        ));

        assert_eq!(recorder.seen(), ["death 1 None LAVA World"]);
    }

    #[test]
    #[serial]
    fn a_killer_who_is_gone_leaves_the_death_without_a_kill() {
        let _reset = players_alice_and_bob();
        let recorder = Arc::new(Recorder::default());
        let subscriber = PluginSubscriber::new(recorder.clone());

        subscriber.player_death(&death_with(
            r#""KILLER":{"NAME":"Eve"},"MOD":"RAILGUN","VICTIM":{"NAME":"Bob"}"#,
        ));

        assert_eq!(recorder.seen(), ["death 2 None RAILGUN Kill"]);
    }

    #[rstest]
    #[case(r#""SUICIDE":true"#, "Suicide")]
    #[case(r#""TEAMKILL":true,"KILLER":{"NAME":"Alice"}"#, "TeamKill")]
    #[serial]
    fn the_kind_of_the_death_reaches_the_plugin(#[case] flags: &str, #[case] kind: &str) {
        let _reset = players_alice_and_bob();
        let recorder = Arc::new(Recorder::default());
        let subscriber = PluginSubscriber::new(recorder.clone());

        subscriber.player_death(&death_with(&format!(
            r#"{flags},"MOD":"GRENADE","VICTIM":{{"NAME":"Bob"}}"#
        )));

        assert!(recorder.seen()[0].ends_with(kind), "{:?}", recorder.seen());
    }

    #[test]
    fn a_hit_reaches_the_plugin_with_the_cause_of_the_game() {
        let recorder = Arc::new(Recorder::default());
        let subscriber = PluginSubscriber::new(recorder.clone());

        subscriber.damage(2, Some(1), 40, 4, 7);
        subscriber.damage(3, None, 5, 0, 16);
        subscriber.damage(3, None, 5, 0, 999);
        subscriber.damage(3, None, 5, 0, -1);

        assert_eq!(
            recorder.seen(),
            [
                "damage 2 Some(ClientId(1)) 40 4 RocketSplash",
                "damage 3 None 5 0 Lava",
                "damage 3 None 5 0 Unknown",
                "damage 3 None 5 0 Unknown",
            ]
        );
    }

    #[rstest]
    #[case(meansOfDeath_t::MOD_UNKNOWN, api::MeansOfDeath::Unknown)]
    #[case(meansOfDeath_t::MOD_SHOTGUN, api::MeansOfDeath::Shotgun)]
    #[case(meansOfDeath_t::MOD_GRENADE_SPLASH, api::MeansOfDeath::GrenadeSplash)]
    #[case(meansOfDeath_t::MOD_ROCKET, api::MeansOfDeath::Rocket)]
    #[case(meansOfDeath_t::MOD_PLASMA_SPLASH, api::MeansOfDeath::PlasmaSplash)]
    #[case(meansOfDeath_t::MOD_RAILGUN, api::MeansOfDeath::Railgun)]
    #[case(meansOfDeath_t::MOD_BFG_SPLASH, api::MeansOfDeath::BfgSplash)]
    #[case(meansOfDeath_t::MOD_LAVA, api::MeansOfDeath::Lava)]
    #[case(meansOfDeath_t::MOD_FALLING, api::MeansOfDeath::Falling)]
    #[case(meansOfDeath_t::MOD_TRIGGER_HURT, api::MeansOfDeath::TriggerHurt)]
    #[case(meansOfDeath_t::MOD_KAMIKAZE, api::MeansOfDeath::Kamikaze)]
    #[case(meansOfDeath_t::MOD_THAW, api::MeansOfDeath::Thaw)]
    #[case(
        meansOfDeath_t::MOD_RAILGUN_HEADSHOT,
        api::MeansOfDeath::RailgunHeadshot
    )]
    fn the_causes_follow_the_numbers_of_the_game(
        #[case] cause: meansOfDeath_t,
        #[case] expected: api::MeansOfDeath,
    ) {
        assert_eq!(api_cause(cause as i32), expected);
    }

    #[test]
    fn every_kind_of_death_survives_the_trip_to_the_api() {
        assert_eq!(api_death_kind(DeathKind::Kill), api::DeathKind::Kill);
        assert_eq!(
            api_death_kind(DeathKind::TeamKill),
            api::DeathKind::TeamKill
        );
        assert_eq!(api_death_kind(DeathKind::Suicide), api::DeathKind::Suicide);
        assert_eq!(api_death_kind(DeathKind::World), api::DeathKind::World);
    }

    const CHANNELS: [(ChannelKind, api::Channel); 8] = [
        (ChannelKind::Chat, api::Channel::Chat),
        (ChannelKind::RedTeamChat, api::Channel::RedTeamChat),
        (ChannelKind::BlueTeamChat, api::Channel::BlueTeamChat),
        (ChannelKind::FreeChat, api::Channel::FreeChat),
        (ChannelKind::SpectatorChat, api::Channel::SpectatorChat),
        (ChannelKind::Tell, api::Channel::Tell),
        (ChannelKind::Console, api::Channel::Console),
        (ChannelKind::ClientCommand, api::Channel::ClientCommand),
    ];

    #[test]
    fn every_channel_survives_the_trip_to_the_api_and_back() {
        for (domain, api) in CHANNELS {
            assert_eq!(api_channel(domain), api);
            assert_eq!(domain_channel(api), Some(domain));
        }
    }

    #[rstest]
    #[case(api::Priority::Highest, Priority::Highest)]
    #[case(api::Priority::High, Priority::High)]
    #[case(api::Priority::Normal, Priority::Normal)]
    #[case(api::Priority::Low, Priority::Low)]
    #[case(api::Priority::Lowest, Priority::Lowest)]
    fn the_priorities_keep_their_place(#[case] given: api::Priority, #[case] expected: Priority) {
        assert_eq!(domain_priority(given), expected);
    }

    #[rstest]
    #[case(api::CommandOutcome::Done, CommandOutcome::Done)]
    #[case(api::CommandOutcome::Stop, CommandOutcome::Stop)]
    #[case(api::CommandOutcome::StopAll, CommandOutcome::StopAll)]
    #[case(api::CommandOutcome::StopEvent, CommandOutcome::StopEvent)]
    #[case(api::CommandOutcome::Usage, CommandOutcome::Usage)]
    fn the_outcomes_keep_their_meaning(
        #[case] given: api::CommandOutcome,
        #[case] expected: CommandOutcome,
    ) {
        assert_eq!(domain_outcome(given), expected);
    }

    #[rstest]
    #[case(0, api::Team::Free)]
    #[case(1, api::Team::Red)]
    #[case(2, api::Team::Blue)]
    #[case(3, api::Team::Spectator)]
    #[case(9, api::Team::Free)]
    fn the_team_numbers_become_teams(#[case] number: i32, #[case] team: api::Team) {
        assert_eq!(api_team(number), team);
    }

    #[test]
    fn the_scopes_of_the_chat_carry_over() {
        assert_eq!(api_scope(ChatScope::Everybody), api::ChatScope::Everybody);
        assert_eq!(api_scope(ChatScope::Team), api::ChatScope::Team);
    }

    #[test]
    fn the_spec_carries_over_with_lower_case_names() {
        let spec = api::CommandSpec::new(["Slap", "HIT"])
            .with_permission(3)
            .with_channels([api::Channel::Chat, api::Channel::Tell])
            .with_excluded_channels([api::Channel::Console])
            .with_client_cmd_pass(true)
            .with_client_cmd_permission(1)
            .with_prefix(false)
            .with_usage("<id>")
            .with_priority(api::Priority::High);

        let domain = domain_spec(&spec);

        assert_eq!(domain.names, ["slap", "hit"]);
        assert_eq!(domain.permission, 3);
        assert_eq!(domain.channels, [ChannelKind::Chat, ChannelKind::Tell]);
        assert_eq!(domain.exclude_channels, [ChannelKind::Console]);
        assert!(domain.client_cmd_pass);
        assert_eq!(domain.client_cmd_perm, 1);
        assert!(!domain.prefix);
        assert_eq!(domain.usage, "<id>");
        assert_eq!(domain.priority, Priority::High);
    }

    #[test]
    fn the_engine_error_is_told_to_the_plugin() {
        assert_eq!(
            unavailable(EngineUnavailable),
            api::HostError::EngineUnavailable
        );
    }

    #[test]
    #[serial]
    fn a_plugin_reads_and_sets_cvars_through_the_port() {
        let _reset =
            composition::replace_cvars(MemoryCvars::default().with("sv_hostname", "arena"));

        assert_eq!(PluginHost.cvar("sv_hostname"), Ok(Some("arena".to_owned())));
        assert_eq!(PluginHost.cvar("unknown"), Ok(None));
        assert_eq!(PluginHost.set_cvar("sv_hostname", "crimson"), Ok(()));
        assert_eq!(
            PluginHost.cvar("sv_hostname"),
            Ok(Some("crimson".to_owned()))
        );
    }

    #[test]
    #[serial]
    fn a_plugin_acts_on_the_console_through_the_port() {
        let console = MemoryConsole::default().expecting("map campgrounds", 1);
        let _reset = composition::replace_console(console.clone());

        assert_eq!(PluginHost.execute("map campgrounds"), Ok(()));
        assert_eq!(PluginHost.print("hello"), Ok(()));
        assert_eq!(PluginHost.broadcast("cp \"hi\""), Ok(()));

        assert_eq!(console.executed(), ["map campgrounds"]);
        assert_eq!(console.printed(), ["hello"]);
        assert_eq!(console.broadcasts(), ["cp \"hi\""]);
    }

    #[test]
    #[serial]
    fn a_plugin_sees_the_players_that_are_connected() {
        let players = MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(1, CLIENT_ACTIVE, r"\name\bob", 11)
            .with_entity(1, "bob", 1, 0)
            .with_client(2, CLIENT_FREE, "", 0)
            .with_client(3, CLIENT_ACTIVE, r"\name\eve", 33);
        let _reset = composition::replace_players(players);
        let bob = api::PlayerInfo::new(api::ClientId::new(1), "bob", 11, api::Team::Red);
        let eve = api::PlayerInfo::new(api::ClientId::new(3), "", 33, api::Team::Free);

        assert_eq!(PluginHost.player(api::ClientId::new(1)), Some(bob.clone()));
        assert_eq!(PluginHost.player(api::ClientId::new(2)), None);
        assert_eq!(PluginHost.player(api::ClientId::new(0)), None);
        assert_eq!(PluginHost.players(), [bob, eve]);
    }

    #[test]
    #[serial]
    fn without_an_engine_there_are_no_players() {
        let _reset = composition::replace_players(MemoryPlayers::default());

        assert_eq!(PluginHost.players(), []);
    }

    #[test]
    #[serial]
    fn a_command_of_a_plugin_runs_through_the_registry() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let handler: Arc<dyn api::CommandHandler> =
            Arc::new(|context: &api::CommandContext<'_>| {
                context.reply(&format!(
                    "{} {:?} {}",
                    context.caller(),
                    context.channel(),
                    context.words().len()
                ));
                api::CommandOutcome::Stop
            });

        let id = PluginHost
            .register_command(api::CommandSpec::new(["Where"]), handler)
            .expect("the command should be registered");

        let entries = composition::commands().all();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].spec.names, ["where"]);
        let replies = RefCell::new(Vec::new());
        let reply = |message: &str| replies.borrow_mut().push(message.to_owned());
        let context = CommandContext::new(
            Caller {
                client_id: 3,
                steam_id: 7,
            },
            ChannelKind::Tell,
            vec!["!where", "me"],
            &reply,
        );
        assert_eq!(entries[0].handler.run(&context), CommandOutcome::Stop);
        assert_eq!(*replies.borrow(), ["3 Tell 2"]);
        assert!(PluginHost.unregister_command(id));
        assert!(!PluginHost.unregister_command(id));
        assert!(composition::commands().all().is_empty());
    }

    #[test]
    #[serial]
    fn the_wrapper_of_an_unregistered_command_is_dropped() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let handler: Arc<dyn api::CommandHandler> =
            Arc::new(|_: &api::CommandContext<'_>| api::CommandOutcome::Done);
        let id = PluginHost
            .register_command(api::CommandSpec::new(["slap"]), Arc::clone(&handler))
            .expect("the command should be registered");
        let wrapper = Arc::downgrade(&wrapped(&handler));
        assert!(wrapper.upgrade().is_some());

        assert!(PluginHost.unregister_command(id));
        assert!(wrapper.upgrade().is_none());

        let other: Arc<dyn api::CommandHandler> =
            Arc::new(|_: &api::CommandContext<'_>| api::CommandOutcome::Done);
        let _kept = wrapped(&other);
        assert_eq!(HANDLERS.lock().len(), 1);
    }

    #[test]
    #[serial]
    fn the_same_handler_is_registered_once_per_name() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let handler: Arc<dyn api::CommandHandler> =
            Arc::new(|_: &api::CommandContext<'_>| api::CommandOutcome::Done);

        assert_eq!(
            PluginHost.register_command(
                api::CommandSpec::new(Vec::<String>::new()),
                Arc::clone(&handler)
            ),
            Err(api::CommandError::NoName)
        );
        assert!(
            PluginHost
                .register_command(api::CommandSpec::new(["slap"]), Arc::clone(&handler))
                .is_ok()
        );
        assert_eq!(
            PluginHost.register_command(api::CommandSpec::new(["Slap"]), Arc::clone(&handler)),
            Err(api::CommandError::AlreadyRegistered("slap".to_owned()))
        );
        assert!(
            PluginHost
                .register_command(
                    api::CommandSpec::new(["slap"]),
                    Arc::new(|_: &api::CommandContext<'_>| api::CommandOutcome::Done)
                )
                .is_ok()
        );
    }

    #[test]
    fn the_subscriber_hands_the_events_to_the_plugin() {
        let recorder = Arc::new(Recorder::default());
        let subscriber = PluginSubscriber::new(Arc::clone(&recorder) as Arc<dyn api::Plugin>);

        assert!(subscriber.chat(2, ChatScope::Team, "hello"));
        assert_eq!(subscriber.client_connect(5, true), None);
        subscriber.client_disconnect(5, "timeout");
        subscriber.new_game(true);

        assert_eq!(
            recorder.seen(),
            [
                "chat 2 Team hello",
                "connect 5 Bot",
                "disconnect 5 timeout",
                "new_game Restart",
            ]
        );
    }

    #[test]
    fn the_subscriber_passes_on_what_the_plugin_decides() {
        let subscriber = PluginSubscriber::new(Arc::new(Recorder::strict()));

        assert!(!subscriber.chat(2, ChatScope::Everybody, "hello"));
        assert_eq!(
            subscriber.client_connect(5, false),
            Some("closed".to_owned())
        );
    }

    struct Panicking {
        calls: Mutex<Vec<&'static str>>,
        panics_in: &'static str,
    }

    impl Panicking {
        fn new(panics_in: &'static str) -> Arc<Self> {
            Arc::new(Self {
                calls: Mutex::new(Vec::new()),
                panics_in,
            })
        }

        fn enter(&self, what: &'static str) {
            self.calls.lock().push(what);
            assert!(self.panics_in != what, "the plugin broke in {what}");
        }

        fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().clone()
        }
    }

    impl api::Plugin for Panicking {
        fn name(&self) -> &str {
            "panicking"
        }

        fn init(&self, _host: &dyn Host) {
            self.enter("init");
        }

        fn chat(&self, _host: &dyn Host, _event: &api::ChatEvent<'_>) -> api::ChatVerdict {
            self.enter("chat");
            api::ChatVerdict::Block
        }

        fn client_connect(
            &self,
            _host: &dyn Host,
            _event: &api::ConnectEvent,
        ) -> api::ConnectVerdict {
            self.enter("client_connect");
            api::ConnectVerdict::Reject("closed".to_owned())
        }

        fn client_disconnect(&self, _host: &dyn Host, _event: &api::DisconnectEvent<'_>) {
            self.enter("client_disconnect");
        }

        fn new_game(&self, _host: &dyn Host, _event: &api::NewGameEvent) {
            self.enter("new_game");
        }
    }

    fn raise(subscriber: &PluginSubscriber, event: &str) {
        match event {
            "chat" => {
                subscriber.chat(2, ChatScope::Everybody, "hi");
            }
            "client_connect" => {
                subscriber.client_connect(2, false);
            }
            "client_disconnect" => subscriber.client_disconnect(2, "bye"),
            _ => subscriber.new_game(false),
        }
    }

    #[rstest]
    #[case("chat")]
    #[case("client_connect")]
    #[case("client_disconnect")]
    #[case("new_game")]
    fn a_plugin_that_panics_gets_no_more_events(#[case] panics_in: &'static str) {
        let plugin = Panicking::new(panics_in);
        let subscriber = PluginSubscriber::new(Arc::clone(&plugin) as Arc<dyn api::Plugin>);

        raise(&subscriber, panics_in);
        raise(&subscriber, panics_in);
        for event in ["chat", "client_connect", "client_disconnect", "new_game"] {
            raise(&subscriber, event);
        }

        assert_eq!(plugin.calls(), [panics_in]);
    }

    #[test]
    fn a_panic_leaves_the_event_the_way_it_was() {
        let chat = PluginSubscriber::new(Panicking::new("chat"));
        let connect = PluginSubscriber::new(Panicking::new("client_connect"));

        assert!(chat.chat(2, ChatScope::Everybody, "hi"));
        assert_eq!(connect.client_connect(2, false), None);
    }

    #[test]
    fn a_plugin_whose_init_panics_is_not_started() {
        let queue = Mutex::new(Queue::Started);
        let plugin = Panicking::new("init");

        assert_eq!(
            register_in(&queue, Arc::clone(&plugin) as Arc<dyn api::Plugin>),
            None
        );
        assert_eq!(plugin.calls(), ["init"]);
    }

    #[test]
    fn a_plugin_whose_name_panics_is_called_unnamed() {
        struct NoName;

        impl api::Plugin for NoName {
            fn name(&self) -> &str {
                panic!("no name")
            }
        }

        assert_eq!(PluginSubscriber::new(Arc::new(NoName)).name, "unnamed");
    }

    #[test]
    fn a_panic_is_handed_back_with_its_message() {
        let detail = 5;

        assert_eq!(catch(|| 7), Ok(7));
        assert_eq!(
            catch::<()>(|| panic!("static text")),
            Err("static text".to_owned())
        );
        assert_eq!(
            catch::<()>(|| panic!("detail {detail}")),
            Err("detail 5".to_owned())
        );
        assert_eq!(
            catch::<()>(|| panic::panic_any(42_u8)),
            Err("without a message".to_owned())
        );
    }

    #[test]
    #[serial]
    fn a_command_that_panics_does_not_run_again() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let runs = Arc::new(Mutex::new(0_usize));
        let counted = Arc::clone(&runs);
        let handler: Arc<dyn api::CommandHandler> =
            Arc::new(move |_: &api::CommandContext<'_>| -> api::CommandOutcome {
                *counted.lock() += 1;
                panic!("the command broke")
            });
        PluginHost
            .register_command(api::CommandSpec::new(["slap"]), handler)
            .expect("the command should be registered");
        let entries = composition::commands().all();
        let reply = |_: &str| ();
        let context = CommandContext::new(
            Caller {
                client_id: 3,
                steam_id: 7,
            },
            ChannelKind::Chat,
            vec!["!slap"],
            &reply,
        );

        assert_eq!(entries[0].handler.run(&context), CommandOutcome::Done);
        assert_eq!(entries[0].handler.run(&context), CommandOutcome::Done);

        assert_eq!(*runs.lock(), 1);
    }

    #[test]
    fn plugins_wait_in_the_queue_until_it_starts() {
        let mut queue = Queue::Waiting(Vec::new());
        let first: Arc<dyn api::Plugin> = Arc::new(Recorder::default());
        let second: Arc<dyn api::Plugin> = Arc::new(Recorder::strict());

        assert!(queue.add(Arc::clone(&first)).is_none());
        assert!(queue.add(Arc::clone(&second)).is_none());
        let started = queue.start();

        assert_eq!(started.len(), 2);
        assert!(Arc::ptr_eq(&started[0], &first));
        assert!(Arc::ptr_eq(&started[1], &second));
        assert!(queue.start().is_empty());
        assert!(queue.add(Arc::clone(&first)).is_some());
    }

    #[test]
    #[serial]
    fn a_started_plugin_is_initialized_and_subscribed() {
        let queue = Mutex::new(Queue::Waiting(Vec::new()));
        let recorder = Arc::new(Recorder::default());

        assert_eq!(
            register_in(&queue, Arc::clone(&recorder) as Arc<dyn api::Plugin>),
            None
        );
        assert_eq!(recorder.seen(), Vec::<String>::new());
        let ids = start_all(&queue);

        assert_eq!(recorder.seen(), ["init"]);
        assert_eq!(ids.len(), 1);
        assert!(composition::unsubscribe_events(ids[0]));
        assert!(start_all(&queue).is_empty());
    }

    #[test]
    #[serial]
    fn a_plugin_that_comes_late_starts_at_once() {
        let queue = Mutex::new(Queue::Started);
        let recorder = Arc::new(Recorder::default());

        let id = register_in(&queue, Arc::clone(&recorder) as Arc<dyn api::Plugin>)
            .expect("the plugin should start at once");

        assert_eq!(recorder.seen(), ["init"]);
        assert!(composition::unsubscribe_events(id));
    }
}

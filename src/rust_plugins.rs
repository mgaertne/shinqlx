//! Runs the plugins that are written in Rust next to the ones in Python.
//!
//! A plugin is queued with [`register_plugin`] and started at the point where the Python plugins
//! start. It gets the [`PluginHost`], which reads and acts on the server through the ports, and it
//! hears the events of the game as a subscriber of the event hub.

use alloc::borrow::Cow;
use alloc::sync::{Arc, Weak};
use core::mem;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, Ordering};
use std::panic;
use std::sync::Once;

use log::{error, info};
use parking_lot::Mutex;
use shinqlx_plugin_api as api;
use shinqlx_plugin_api::database::{Hashes, KeyType, Keyspace, Lists, Sets, SortedSets, Strings};

use crate::composition;
#[cfg(feature = "demo-recording")]
use crate::demo_capture::catalog::RecordingInfo;
use crate::domain::commands::{
    ChannelKind, CommandContext, CommandError, CommandHandler, CommandId, CommandOutcome,
    CommandSpec,
};
use crate::domain::database::{DatabaseError, KeyKind};
use crate::domain::demo_recorder::{RecorderState, RecordingSummary};
use crate::domain::entities::EntityView;
use crate::domain::entity_control::{EntityChange, EntityChangeError, spawn_and_find};
use crate::domain::event_hub::SubscriptionId;
use crate::domain::game_events::{
    ChatScope, GameEvents, Team, TeamChoice, UserinfoDecision, VoteResult,
};
use crate::domain::game_info::{self, GameInfo, GameState, RoundState};
use crate::domain::player_control::{PlayerChange, PlayerChangeError};
use crate::domain::player_death::{DeathKind, PlayerDeath, StatsPlayer};
use crate::domain::players::{
    ConnectionState, PlayerCondition, PlayerStateView, PlayerStatsView, PrivilegeLevel, Weapon,
};
use crate::domain::plugin_control::PluginFailure;
use crate::domain::priority::Priority;
use crate::domain::stats_events::{GameEnd, GameStart, RoundEnd, TeamSwitch};
use crate::domain::{EngineUnavailable, messages, votes};
use crate::engine::types::{CS_STEAM_WORKSHOP_IDS, MAX_CLIENTS, MAX_GENTITIES};
use crate::maps::model::MapInfo;
use crate::maps::store;

mod library;
mod ownership;

/// A plugin that waits for the server to start, with the entry that owns it, if there is one.
struct Waiting {
    plugin: Arc<dyn api::Plugin>,
    owner: Option<ownership::Owner>,
}

/// Plugins that wait for the server to start, then the plugins that are running already.
enum Queue {
    Waiting(Vec<Waiting>),
    Started,
}

impl Queue {
    /// Queues the plugin; hands it back when the server runs already so that it starts at once.
    fn add(
        &mut self,
        plugin: Arc<dyn api::Plugin>,
        owner: Option<ownership::Owner>,
    ) -> Option<Waiting> {
        let plugin = Waiting { plugin, owner };
        match self {
            Self::Waiting(waiting) => {
                waiting.push(plugin);
                None
            }
            Self::Started => Some(plugin),
        }
    }

    /// The plugins that waited, in the order of their registration; later calls give none.
    fn start(&mut self) -> Vec<Waiting> {
        match mem::replace(self, Self::Started) {
            Self::Waiting(waiting) => waiting,
            Self::Started => Vec::new(),
        }
    }

    /// Takes the plugin of an entry out of the queue; whether it waited there.
    fn remove(&mut self, name: &str) -> bool {
        match self {
            Self::Waiting(waiting) => {
                let before = waiting.len();
                waiting.retain(|queued| queued.owner.as_deref() != Some(name));
                waiting.len() != before
            }
            Self::Started => false,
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

/// Starts the plugin of a built-in entry as long as the entry is loaded: with the other plugins when
/// the server starts, or at once when it runs already. Loading the entry again changes nothing.
#[cfg(not(test))]
pub(crate) fn start_named(name: &str, plugin: impl FnOnce() -> Arc<dyn api::Plugin>) {
    if let Some(owner) = ownership::begin(name) {
        register_owned_in(&QUEUE, plugin(), Some(owner));
    }
}

/// Stops the plugin of a built-in entry and takes back its commands and its events; `false` if it
/// did not run.
pub(crate) fn stop_named(name: &str) -> bool {
    stop_in(&QUEUE, name)
}

fn stop_in(queue: &Mutex<Queue>, name: &str) -> bool {
    queue.lock().remove(name);
    let Some(registrations) = ownership::end(name) else {
        return false;
    };
    for id in registrations.commands {
        composition::commands().unregister(id);
    }
    if let Some(subscription) = registrations.subscription {
        composition::unsubscribe_events(subscription);
    }
    info!(target: "shinqlx", "Stopped the Rust plugin {name}.");
    true
}

fn register_in(queue: &Mutex<Queue>, plugin: Arc<dyn api::Plugin>) -> Option<SubscriptionId> {
    register_owned_in(queue, plugin, None)
}

fn register_owned_in(
    queue: &Mutex<Queue>,
    plugin: Arc<dyn api::Plugin>,
    owner: Option<ownership::Owner>,
) -> Option<SubscriptionId> {
    let late = queue.lock().add(plugin, owner);
    late.and_then(start_plugin)
}

fn start_all(queue: &Mutex<Queue>) -> Vec<SubscriptionId> {
    let waiting = queue.lock().start();
    waiting.into_iter().filter_map(start_plugin).collect()
}

/// Starts a plugin; a plugin whose `init` panics is not started.
fn start_plugin(waiting: Waiting) -> Option<SubscriptionId> {
    let owner = waiting.owner;
    let subscriber = PluginSubscriber::new(waiting.plugin).owned_by(owner.clone());
    info!(target: "shinqlx", "Starting the Rust plugin {}.", subscriber.name);
    let init = {
        let _scope = ownership::enter(owner.as_ref());
        catch(|| subscriber.plugin.init(&PluginHost))
    };
    if let Err(message) = init {
        error!(
            target: "shinqlx",
            "The Rust plugin {} panicked in init: {message}. It is not started.",
            subscriber.name
        );
        return None;
    }

    let subscription = composition::subscribe_events(Priority::Normal, Arc::new(subscriber));
    if let Some(owner) = &owner {
        ownership::record_subscription(owner, subscription);
    }
    Some(subscription)
}

fn plugin_error(failure: PluginFailure) -> api::PluginError {
    api::PluginError::new(failure.message)
}

fn map_entry(map: &MapInfo) -> api::MapEntry {
    map.arenas
        .iter()
        .filter_map(|arena| arena.longname.as_deref())
        .fold(
            api::MapEntry::new(map.name.as_str(), map.longname.as_str()),
            api::MapEntry::with_arena_name,
        )
}

fn recorded_demo(recording: RecordingSummary) -> api::RecordedDemo {
    recording.requests.into_iter().fold(
        api::RecordedDemo::new(recording.name, recording.size)
            .with_match_played(recording.match_played)
            .with_players(recording.players),
        |demo, request| {
            demo.with_request(if request.automatic {
                api::DemoRequest::automatic(request.reason)
            } else {
                api::DemoRequest::manual(request.reason)
            })
        },
    )
}

fn unavailable(_error: EngineUnavailable) -> api::HostError {
    api::HostError::EngineUnavailable
}

fn show_to_player(client_id: api::ClientId, commands: &[String]) -> Result<(), api::HostError> {
    let players = composition::players();
    let client_commands = composition::client_commands();
    commands
        .iter()
        .all(|command| {
            messages::send_to_active_client(
                players.as_ref(),
                client_commands.as_ref(),
                client_id.get(),
                command,
            )
        })
        .then_some(())
        .ok_or(api::HostError::NoSuchPlayer)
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

fn api_game(game: GameInfo) -> api::GameInfo {
    let mut info = api::GameInfo::new(game.map, game.factory);
    info.state = game.state.map(|state| match state {
        GameState::Warmup => api::GameState::Warmup,
        GameState::Countdown => api::GameState::Countdown,
        GameState::InProgress => api::GameState::InProgress,
    });
    info.round_state = game.round_state.map(|state| match state {
        RoundState::Pregame => api::RoundState::Pregame,
        RoundState::RoundWarmup => api::RoundState::RoundWarmup,
        RoundState::RoundShuffle => api::RoundState::RoundShuffle,
        RoundState::RoundBegun => api::RoundState::RoundBegun,
        RoundState::RoundOver => api::RoundState::RoundOver,
        RoundState::Postgame => api::RoundState::Postgame,
    });
    info.red_score = game.red_score;
    info.blue_score = game.blue_score;
    info.timelimit = game.timelimit;
    info.fraglimit = game.fraglimit;
    info.roundlimit = game.roundlimit;
    info.roundtimelimit = game.roundtimelimit;
    info.scorelimit = game.scorelimit;
    info.capturelimit = game.capturelimit;
    info.teamsize = game.teamsize;
    info.maxclients = game.maxclients;
    info
}

fn api_player_state(
    view: &PlayerStateView,
    stats: Option<&PlayerStatsView>,
    connection_state: ConnectionState,
    privilege: PrivilegeLevel,
) -> api::PlayerState {
    let mut state = api::PlayerState::new();
    state.alive = view.condition.contains(PlayerCondition::ALIVE);
    state.frozen = view.condition.contains(PlayerCondition::FROZEN);
    state.health = view.health;
    state.armor = view.armor;
    state.weapon = view.weapon.map(api_weapon);
    state.connection_state = api_connection_state(connection_state);
    state.privilege = api_privilege(privilege);
    state.position = [view.position.0, view.position.1, view.position.2];
    state.velocity = [view.velocity.0, view.velocity.1, view.velocity.2];
    state.weapons = view.weapons.map(|held| held != 0);
    state.ammo = view.ammo;
    state.powerups = api::Powerups::from_array(view.powerups);
    state.holdable = api::Holdable::from_number(view.holdable);
    state.flight = api::Flight::from_array([
        view.flight_fuel,
        view.flight_max_fuel,
        view.flight_thrust,
        view.flight_refuel,
    ]);
    if let Some(stats) = stats {
        state.score = stats.score;
        state.kills = stats.kills;
        state.deaths = stats.deaths;
        state.damage_dealt = stats.damage_dealt;
        state.damage_taken = stats.damage_taken;
        state.time_on_team = stats.time_on_team;
        state.ping = stats.ping;
    }
    state
}

fn api_entity(view: EntityView) -> api::EntityInfo {
    api::EntityInfo::new(
        view.id,
        view.classname,
        view.entity_type,
        view.origin,
        view.in_use,
    )
}

fn entity_error(error: EntityChangeError) -> api::HostError {
    match error {
        EntityChangeError::NoSuchEntity => api::HostError::NoSuchEntity,
        EntityChangeError::NotAnItem | EntityChangeError::NotAPlayer => {
            api::HostError::InvalidArgument
        }
        EntityChangeError::NotLinked => api::HostError::EngineUnavailable,
    }
}

fn api_weapon(weapon: Weapon) -> api::Weapon {
    match weapon {
        Weapon::Gauntlet => api::Weapon::Gauntlet,
        Weapon::MachineGun => api::Weapon::MachineGun,
        Weapon::Shotgun => api::Weapon::Shotgun,
        Weapon::GrenadeLauncher => api::Weapon::GrenadeLauncher,
        Weapon::RocketLauncher => api::Weapon::RocketLauncher,
        Weapon::Lightning => api::Weapon::Lightning,
        Weapon::Railgun => api::Weapon::Railgun,
        Weapon::PlasmaGun => api::Weapon::PlasmaGun,
        Weapon::Bfg => api::Weapon::Bfg,
        Weapon::GrapplingHook => api::Weapon::GrapplingHook,
        Weapon::NailGun => api::Weapon::NailGun,
        Weapon::ProxLauncher => api::Weapon::ProxLauncher,
        Weapon::ChainGun => api::Weapon::ChainGun,
        Weapon::Hmg => api::Weapon::Hmg,
        Weapon::Hands => api::Weapon::Hands,
    }
}

fn api_connection_state(state: ConnectionState) -> api::ConnectionState {
    match state {
        ConnectionState::Free => api::ConnectionState::Free,
        ConnectionState::Zombie => api::ConnectionState::Zombie,
        ConnectionState::Connected => api::ConnectionState::Connected,
        ConnectionState::Primed => api::ConnectionState::Primed,
        ConnectionState::Active => api::ConnectionState::Active,
    }
}

fn api_privilege(level: PrivilegeLevel) -> api::PrivilegeLevel {
    match level {
        PrivilegeLevel::Banned => api::PrivilegeLevel::Banned,
        PrivilegeLevel::None => api::PrivilegeLevel::None,
        PrivilegeLevel::Moderator => api::PrivilegeLevel::Moderator,
        PrivilegeLevel::Admin => api::PrivilegeLevel::Admin,
        PrivilegeLevel::Root => api::PrivilegeLevel::Root,
    }
}

fn api_domain_team(team: Team) -> api::Team {
    match team {
        Team::Free => api::Team::Free,
        Team::Red => api::Team::Red,
        Team::Blue => api::Team::Blue,
        Team::Spectator => api::Team::Spectator,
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
    let wrapper: Arc<dyn CommandHandler> =
        Arc::new(NativeHandler::new(Arc::clone(handler)).owned_by(ownership::current()));
    known.push((wanted, Arc::downgrade(&wrapper)));
    wrapper
}

/// The command of a plugin as the registry runs it, until the command panics.
struct NativeHandler {
    handler: Arc<dyn api::CommandHandler>,
    owner: Option<ownership::Owner>,
    stopped: AtomicBool,
}

impl NativeHandler {
    fn new(handler: Arc<dyn api::CommandHandler>) -> Self {
        Self {
            handler,
            owner: None,
            stopped: AtomicBool::new(false),
        }
    }

    /// The commands that the handler registers belong to the plugin of `owner`.
    fn owned_by(mut self, owner: Option<ownership::Owner>) -> Self {
        self.owner = owner;
        self
    }
}

impl CommandHandler for NativeHandler {
    fn run(&self, context: &CommandContext<'_>) -> CommandOutcome {
        if self.stopped.load(Ordering::Relaxed) {
            return CommandOutcome::Done;
        }

        let _scope = ownership::enter(self.owner.as_ref());
        let reply = |message: &str| context.reply(message);
        let keep = || {
            context
                .keep_reply()
                .map(|later| api::ReplyId::new(composition::kept_replies().keep(later)))
        };
        let call = api::CommandContext::new(
            api::ClientId::new(context.caller.client_id),
            api_channel(context.channel),
            context.words.clone(),
            &PluginHost,
            &reply,
        )
        .with_keeper(&keep);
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

/// Both causes look the same to a plugin: the database did not give what it asked for.
fn database_failed(_error: DatabaseError) -> api::HostError {
    api::HostError::Database
}

impl Keyspace for PluginHost {
    fn exists(&self, key: &str) -> Result<bool, api::HostError> {
        composition::database().exists(key).map_err(database_failed)
    }

    fn del(&self, key: &str) -> Result<bool, api::HostError> {
        composition::database().delete(key).map_err(database_failed)
    }

    fn keys(&self, pattern: &str) -> Result<Vec<String>, api::HostError> {
        composition::database()
            .keys(pattern)
            .map_err(database_failed)
    }

    fn key_type(&self, key: &str) -> Result<KeyType, api::HostError> {
        composition::database()
            .key_kind(key)
            .map(|kind| match kind {
                KeyKind::Missing => KeyType::Missing,
                KeyKind::Text => KeyType::Text,
                KeyKind::List => KeyType::List,
                KeyKind::Set => KeyType::Set,
                KeyKind::SortedSet => KeyType::SortedSet,
                KeyKind::Hash => KeyType::Hash,
                KeyKind::Other => KeyType::Other,
            })
            .map_err(database_failed)
    }
}

impl Strings for PluginHost {
    fn get(&self, key: &str) -> Result<Option<String>, api::HostError> {
        composition::database().get(key).map_err(database_failed)
    }

    fn set(&self, key: &str, value: &str) -> Result<(), api::HostError> {
        composition::database()
            .set(key, value)
            .map_err(database_failed)
    }

    fn set_nx(&self, key: &str, value: &str) -> Result<bool, api::HostError> {
        composition::database()
            .set_if_absent(key, value)
            .map_err(database_failed)
    }

    fn mget(&self, keys: &[&str]) -> Result<Vec<Option<String>>, api::HostError> {
        composition::database()
            .get_many(keys)
            .map_err(database_failed)
    }

    fn incr_by(&self, key: &str, delta: i64) -> Result<i64, api::HostError> {
        composition::database()
            .increment(key, delta)
            .map_err(database_failed)
    }
}

impl Sets for PluginHost {
    fn sadd(&self, key: &str, member: &str) -> Result<bool, api::HostError> {
        composition::database()
            .set_add(key, member)
            .map_err(database_failed)
    }

    fn srem(&self, key: &str, member: &str) -> Result<bool, api::HostError> {
        composition::database()
            .set_remove(key, member)
            .map_err(database_failed)
    }

    fn smembers(&self, key: &str) -> Result<Vec<String>, api::HostError> {
        composition::database()
            .set_members(key)
            .map_err(database_failed)
    }

    fn sismember(&self, key: &str, member: &str) -> Result<bool, api::HostError> {
        composition::database()
            .set_contains(key, member)
            .map_err(database_failed)
    }
}

impl Hashes for PluginHost {
    fn hget(&self, key: &str, field: &str) -> Result<Option<String>, api::HostError> {
        composition::database()
            .hash_get(key, field)
            .map_err(database_failed)
    }

    fn hset(&self, key: &str, field: &str, value: &str) -> Result<bool, api::HostError> {
        composition::database()
            .hash_set(key, field, value)
            .map_err(database_failed)
    }

    fn hdel(&self, key: &str, field: &str) -> Result<bool, api::HostError> {
        composition::database()
            .hash_delete(key, field)
            .map_err(database_failed)
    }

    fn hincr_by(&self, key: &str, field: &str, delta: i64) -> Result<i64, api::HostError> {
        composition::database()
            .hash_increment(key, field, delta)
            .map_err(database_failed)
    }

    fn hgetall(&self, key: &str) -> Result<Vec<(String, String)>, api::HostError> {
        composition::database()
            .hash_all(key)
            .map_err(database_failed)
    }
}

impl Lists for PluginHost {
    fn lpush(&self, key: &str, value: &str) -> Result<usize, api::HostError> {
        composition::database()
            .list_push_front(key, value)
            .map_err(database_failed)
    }

    fn rpush(&self, key: &str, value: &str) -> Result<usize, api::HostError> {
        composition::database()
            .list_push_back(key, value)
            .map_err(database_failed)
    }

    fn lrange(&self, key: &str, start: i64, stop: i64) -> Result<Vec<String>, api::HostError> {
        composition::database()
            .list_range(key, start, stop)
            .map_err(database_failed)
    }

    fn lrange_many(
        &self,
        keys: &[&str],
        start: i64,
        stop: i64,
    ) -> Result<Vec<Vec<String>>, api::HostError> {
        composition::database()
            .list_range_many(keys, start, stop)
            .map_err(database_failed)
    }

    fn lindex(&self, key: &str, index: i64) -> Result<Option<String>, api::HostError> {
        composition::database()
            .list_get(key, index)
            .map_err(database_failed)
    }

    fn llen(&self, key: &str) -> Result<usize, api::HostError> {
        composition::database()
            .list_len(key)
            .map_err(database_failed)
    }

    fn ltrim(&self, key: &str, start: i64, stop: i64) -> Result<(), api::HostError> {
        composition::database()
            .list_trim(key, start, stop)
            .map_err(database_failed)
    }
}

impl SortedSets for PluginHost {
    fn zadd(&self, key: &str, member: &str, score: f64) -> Result<bool, api::HostError> {
        composition::database()
            .sorted_add(key, member, score)
            .map_err(database_failed)
    }

    fn zrem(&self, key: &str, member: &str) -> Result<bool, api::HostError> {
        composition::database()
            .sorted_remove(key, member)
            .map_err(database_failed)
    }

    fn zrange_by_score(
        &self,
        key: &str,
        min: f64,
        max: f64,
    ) -> Result<Vec<(String, f64)>, api::HostError> {
        composition::database()
            .sorted_range_by_score(key, min, max)
            .map_err(database_failed)
    }

    fn zcard(&self, key: &str) -> Result<usize, api::HostError> {
        composition::database()
            .sorted_len(key)
            .map_err(database_failed)
    }

    fn zincr_by(&self, key: &str, member: &str, delta: f64) -> Result<f64, api::HostError> {
        composition::database()
            .sorted_increment(key, member, delta)
            .map_err(database_failed)
    }

    fn zrange(
        &self,
        key: &str,
        start: i64,
        stop: i64,
    ) -> Result<Vec<(String, f64)>, api::HostError> {
        composition::database()
            .sorted_range(key, start, stop)
            .map_err(database_failed)
    }

    fn zrevrange(
        &self,
        key: &str,
        start: i64,
        stop: i64,
    ) -> Result<Vec<(String, f64)>, api::HostError> {
        composition::database()
            .sorted_range_reversed(key, start, stop)
            .map_err(database_failed)
    }

    fn zscore(&self, key: &str, member: &str) -> Result<Option<f64>, api::HostError> {
        composition::database()
            .sorted_score(key, member)
            .map_err(database_failed)
    }

    fn zrem_range_by_score(&self, key: &str, min: f64, max: f64) -> Result<usize, api::HostError> {
        composition::database()
            .sorted_remove_range_by_score(key, min, max)
            .map_err(database_failed)
    }
}

impl api::Host for PluginHost {
    fn cvar(&self, name: &str) -> Result<Option<String>, api::HostError> {
        composition::cvars().get(name).map_err(unavailable)
    }

    fn set_cvar(&self, name: &str, value: &str) -> Result<(), api::HostError> {
        composition::cvars()
            .set(name, value, false)
            .map_err(unavailable)
    }

    fn create_cvar(
        &self,
        name: &str,
        value: &str,
        flags: api::CvarFlags,
    ) -> Result<bool, api::HostError> {
        let cvars = composition::cvars();
        if cvars.get(name).map_err(unavailable)?.is_some() {
            return Ok(false);
        }
        cvars
            .create(name, value, Some(flags.bits()))
            .map_err(unavailable)?;
        Ok(true)
    }

    fn create_limited_cvar(
        &self,
        name: &str,
        value: &str,
        minimum: &str,
        maximum: &str,
        flags: api::CvarFlags,
    ) -> Result<bool, api::HostError> {
        let cvars = composition::cvars();
        let created = cvars.get(name).map_err(unavailable)?.is_none();
        cvars
            .create_limited(name, value, minimum, maximum, Some(flags.bits()))
            .map_err(unavailable)?;
        Ok(created)
    }

    fn execute(&self, command: &str) -> Result<(), api::HostError> {
        composition::console().execute(command).map_err(unavailable)
    }

    fn load_plugin(&self, plugin: &str) -> Result<(), api::PluginError> {
        composition::plugin_control()
            .load(plugin)
            .map_err(plugin_error)
    }

    fn unload_plugin(&self, plugin: &str) -> Result<(), api::PluginError> {
        composition::plugin_control()
            .unload(plugin)
            .map_err(plugin_error)
    }

    fn reload_plugin(&self, plugin: &str) -> Result<(), api::PluginError> {
        composition::plugin_control()
            .reload(plugin)
            .map_err(plugin_error)
    }

    fn load_preset_plugins(&self) -> Result<(), api::PluginError> {
        composition::plugin_control()
            .load_preset()
            .map_err(plugin_error)
    }

    fn loaded_plugins(&self) -> Vec<String> {
        composition::plugin_control().loaded()
    }

    fn votable_maps(&self) -> Vec<api::MapEntry> {
        store::current().map_or_else(Vec::new, |snapshot| {
            snapshot.catalog_maps().values().map(map_entry).collect()
        })
    }

    fn factory_ids(&self) -> Vec<String> {
        store::current().map_or_else(Vec::new, |snapshot| {
            snapshot
                .factories
                .iter()
                .map(|info| info.factory.id.clone())
                .collect()
        })
    }

    fn entities(&self, in_use_only: bool) -> Result<Vec<api::EntityInfo>, api::HostError> {
        let entities = composition::entities();
        let limit = entities.limit();
        if limit == 0 {
            return Err(api::HostError::EngineUnavailable);
        }
        Ok((0..limit)
            .filter_map(|entity_id| entities.entity(i32::try_from(entity_id).ok()?))
            .filter(|view| !in_use_only || view.in_use)
            .map(api_entity)
            .collect())
    }

    fn change_entity(
        &self,
        entity_id: i32,
        change: api::EntityChange,
    ) -> Result<(), api::HostError> {
        if !(MAX_CLIENTS as i32..MAX_GENTITIES as i32).contains(&entity_id) {
            return Err(api::HostError::NoSuchEntity);
        }
        let change = match change {
            api::EntityChange::Free => EntityChange::Free,
            api::EntityChange::Move(position) if position.iter().all(|c| c.is_finite()) => {
                EntityChange::Move(position)
            }
            api::EntityChange::ReplaceItem(item_id)
                if (0..composition::entities().item_count()).contains(&item_id) =>
            {
                EntityChange::ReplaceItem(item_id)
            }
            api::EntityChange::Move(_) | api::EntityChange::ReplaceItem(_) => {
                return Err(api::HostError::InvalidArgument);
            }
            _ => return Err(api::HostError::EngineUnavailable),
        };
        composition::entity_control()
            .apply(entity_id, change)
            .map_err(entity_error)
    }

    fn spawn_entity(
        &self,
        classname: &str,
        keys: &[(&str, &str)],
    ) -> Result<Option<api::EntityInfo>, api::HostError> {
        api::check_spawn(classname, keys)?;
        let vars: Vec<(String, String)> =
            core::iter::once(("classname".to_owned(), classname.to_owned()))
                .chain(
                    keys.iter()
                        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned())),
                )
                .collect();
        Ok(spawn_and_find(
            composition::entities().as_ref(),
            composition::entity_control().as_ref(),
            classname,
            &vars,
        )
        .map(api_entity))
    }

    fn item_classnames(&self) -> Result<Vec<String>, api::HostError> {
        let entities = composition::entities();
        let count = entities.item_count();
        if count == 0 {
            return Err(api::HostError::EngineUnavailable);
        }
        Ok((1..count)
            .map(|item_id| entities.item_classname(item_id).unwrap_or_default())
            .collect())
    }

    fn spawn_item(&self, item_id: i32, position: [i32; 3]) -> Result<(), api::HostError> {
        if !(1..composition::entities().item_count()).contains(&item_id) {
            return Err(api::HostError::InvalidArgument);
        }
        composition::entity_control().spawn_item(item_id, position);
        Ok(())
    }

    fn remove_dropped_items(&self) -> Result<(), api::HostError> {
        composition::entity_control().remove_dropped_items();
        Ok(())
    }

    fn destroy_kamikaze_timers(&self) -> Result<(), api::HostError> {
        composition::entity_control().destroy_kamikaze_timers();
        Ok(())
    }

    fn set_weapon_respawn_time(&self, respawn_time: i32) -> Result<(), api::HostError> {
        if respawn_time < 0 {
            return Err(api::HostError::InvalidArgument);
        }
        composition::entity_control().set_weapon_respawn_time(respawn_time);
        Ok(())
    }

    fn demo_status(&self) -> api::DemoStatus {
        let status = composition::demo_recorder().status();
        api::DemoStatus::new(
            match status.state {
                RecorderState::Unavailable => api::DemoState::Unavailable,
                RecorderState::Disabled => api::DemoState::Disabled,
                RecorderState::Waiting => api::DemoState::Waiting,
                RecorderState::Recording => api::DemoState::Recording,
                RecorderState::DiskFull => api::DemoState::DiskFull,
            },
            status.current.map(recorded_demo),
        )
    }

    fn recordings(&self) -> Result<Vec<api::RecordedDemo>, api::HostError> {
        let recordings = composition::demo_recorder()
            .recordings()
            .map_err(|_| api::HostError::EngineUnavailable)?;
        Ok(recordings.into_iter().map(recorded_demo).collect())
    }

    fn request_demo(
        &self,
        requested_by: Option<u64>,
        reason: &str,
    ) -> Result<Option<api::RecordedDemo>, api::HostError> {
        composition::demo_recorder()
            .request(requested_by, reason)
            .map(|recording| recording.map(recorded_demo))
            .map_err(|_| api::HostError::EngineUnavailable)
    }

    fn workshop_items(&self) -> Result<Vec<u64>, api::HostError> {
        let items = composition::configstrings()
            .get(CS_STEAM_WORKSHOP_IDS as u16)
            .map_err(unavailable)?;
        Ok(items.split(' ').filter_map(|id| id.parse().ok()).collect())
    }

    fn set_workshop_items(&self, items: &[u64]) -> Result<(), api::HostError> {
        let text = items
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        composition::configstrings()
            .set(CS_STEAM_WORKSHOP_IDS as u16, &text)
            .map_err(unavailable)
    }

    fn reply_to(&self, id: api::ReplyId, message: &str) -> Result<(), api::HostError> {
        if composition::kept_replies().send(id.get(), message) {
            Ok(())
        } else {
            Err(api::HostError::NoSuchReply)
        }
    }

    fn drop_reply(&self, id: api::ReplyId) -> bool {
        composition::kept_replies().release(id.get())
    }

    fn execute_with_output(&self, command: &str) -> Result<String, api::HostError> {
        let (result, output) =
            composition::console_capture().capture(|| composition::console().execute(command));
        result.map(|()| output).map_err(unavailable)
    }

    fn print(&self, text: &str) -> Result<(), api::HostError> {
        composition::console().print(text).map_err(unavailable)
    }

    fn log(&self, level: api::LogLevel, plugin: &str, message: &str) {
        let level = match level {
            api::LogLevel::Error => log::Level::Error,
            api::LogLevel::Warn => log::Level::Warn,
            api::LogLevel::Info => log::Level::Info,
            _ => log::Level::Debug,
        };
        log::log!(target: "shinqlx", level, "{plugin}: {message}");
    }

    fn broadcast(&self, command: &str) -> Result<(), api::HostError> {
        composition::console()
            .broadcast(command)
            .map_err(unavailable)
    }

    fn say(&self, message: &str) -> Result<(), api::HostError> {
        messages::channel_messages(message, 100, " ")
            .iter()
            .try_for_each(|line| self.broadcast(&format!("print \"{line}\n\"\n")))
    }

    fn kick(&self, client_id: api::ClientId, reason: &str) -> Result<(), api::HostError> {
        let id = client_id.get();
        let is_there = composition::players()
            .client(id)
            .is_some_and(|client| !client.is_free());
        if is_there && composition::client_commands().drop_client(id, reason) {
            Ok(())
        } else {
            Err(api::HostError::NoSuchPlayer)
        }
    }

    fn client_command(
        &self,
        client_id: api::ClientId,
        command: &str,
    ) -> Result<(), api::HostError> {
        let id = client_id.get();
        let is_connected = composition::players()
            .client(id)
            .is_some_and(|client| client.is_connected());
        if is_connected && composition::client_commands().execute(id, command) {
            Ok(())
        } else {
            Err(api::HostError::NoSuchPlayer)
        }
    }

    fn local_time(&self, epoch_seconds: i64) -> Result<String, api::HostError> {
        jiff::Timestamp::from_second(epoch_seconds)
            .map(|time| {
                time.to_zoned_datetime(jiff::tz::TimeZone::system())
                    .strftime("%Y-%m-%d %H:%M:%S")
                    .to_string()
            })
            .map_err(|_| api::HostError::EngineUnavailable)
    }

    fn change_player(
        &self,
        client_id: api::ClientId,
        change: api::PlayerChange,
    ) -> Result<(), api::HostError> {
        let change = match change {
            api::PlayerChange::Health(value) => PlayerChange::Health(value),
            api::PlayerChange::Armor(value) => PlayerChange::Armor(value),
            api::PlayerChange::Score(value) => PlayerChange::Score(value),
            api::PlayerChange::Noclip(on) => PlayerChange::Noclip(on),
            api::PlayerChange::Spawn => PlayerChange::Spawn,
            api::PlayerChange::Weapon(weapon) => PlayerChange::Weapon(weapon.number()),
            api::PlayerChange::Weapons(held) => PlayerChange::Weapons(held.map(i32::from)),
            api::PlayerChange::Ammos(ammo) => PlayerChange::Ammos(ammo),
            api::PlayerChange::Powerups(powerups) => PlayerChange::Powerups(powerups.to_array()),
            api::PlayerChange::Holdable(holdable) => PlayerChange::Holdable(holdable.number()),
            api::PlayerChange::DropHoldable => PlayerChange::DropHoldable,
            api::PlayerChange::Flight(flight) => PlayerChange::Flight(flight.to_array()),
            api::PlayerChange::Invulnerability(value) => PlayerChange::Invulnerability(value),
            api::PlayerChange::Velocity(velocity) => PlayerChange::Velocity(velocity),
            api::PlayerChange::Position(position) => PlayerChange::Position(position),
            api::PlayerChange::Privileges(level) => PlayerChange::Privileges(level.number()),
            _ => return Err(api::HostError::EngineUnavailable),
        };
        composition::player_control()
            .apply(client_id.get(), change)
            .map_err(|error| match error {
                PlayerChangeError::NoSuchPlayer => api::HostError::NoSuchPlayer,
                PlayerChangeError::NothingToChange => api::HostError::NothingToChange,
                PlayerChangeError::EngineUnavailable => api::HostError::EngineUnavailable,
            })
    }

    fn permission(&self, client_id: api::ClientId) -> Option<i32> {
        let client = composition::players()
            .client(client_id.get())
            .filter(|client| !client.is_free())?;
        let steam_id = i64::try_from(client.steam_id).unwrap_or_default();
        let levels = composition::permission_levels();
        Some(if levels.is_owner(steam_id) {
            api::OWNER_LEVEL
        } else {
            levels.level(steam_id)
        })
    }

    fn tell(&self, client_id: api::ClientId, message: &str) -> Result<(), api::HostError> {
        show_to_player(client_id, &messages::tell_commands(message))
    }

    fn center_print(&self, client_id: api::ClientId, message: &str) -> Result<(), api::HostError> {
        show_to_player(client_id, &[messages::center_print_command(message)])
    }

    fn send_server_command(
        &self,
        client_id: api::ClientId,
        command: &str,
    ) -> Result<(), api::HostError> {
        show_to_player(client_id, &[command.to_owned()])
    }

    fn configstring(&self, index: u32) -> Result<String, api::HostError> {
        let index = u16::try_from(index).map_err(|_| api::HostError::EngineUnavailable)?;
        composition::configstrings()
            .get(index)
            .map_err(|EngineUnavailable| api::HostError::EngineUnavailable)
    }

    fn set_configstring(&self, index: u32, value: &str) -> Result<(), api::HostError> {
        let index = u16::try_from(index).map_err(|_| api::HostError::EngineUnavailable)?;
        composition::configstrings()
            .set(index, value)
            .map_err(|EngineUnavailable| api::HostError::EngineUnavailable)
    }

    fn set_player_name(&self, client_id: api::ClientId, name: &str) -> Result<(), api::HostError> {
        let client = composition::players()
            .client(client_id.get())
            .filter(|client| !client.is_free())
            .ok_or(api::HostError::NoSuchPlayer)?;
        composition::client_commands()
            .execute(client_id.get(), &client.userinfo_command_with("name", name))
            .then_some(())
            .ok_or(api::HostError::NoSuchPlayer)
    }

    fn player(&self, client_id: api::ClientId) -> Option<api::PlayerInfo> {
        let players = composition::players();
        let id = client_id.get();
        let client = players.client(id).filter(|client| !client.is_free())?;
        let entity = players.entity(id);
        let team = entity
            .as_ref()
            .map_or(api::Team::Free, |entity| api_domain_team(entity.team));
        Some(
            api::PlayerInfo::new(
                client_id,
                entity
                    .as_ref()
                    .map(|entity| entity.name.as_str())
                    .filter(|name| !name.is_empty())
                    .or_else(|| client.info_value("name"))
                    .unwrap_or_default(),
                client.steam_id,
                team,
            )
            .with_ip(client.ip())
            .with_bot_if(client.is_bot),
        )
    }

    fn players(&self) -> Vec<api::PlayerInfo> {
        let max_clients = composition::players().max_clients().unwrap_or(0);
        (0..max_clients)
            .filter_map(|id| self.player(api::ClientId::new(id)))
            .collect()
    }

    fn player_state(&self, client_id: api::ClientId) -> Option<api::PlayerState> {
        let players = composition::players();
        let id = client_id.get();
        let client = players.client(id).filter(|client| !client.is_free())?;
        let view = players.state(id)?;
        let privilege = players
            .entity(id)
            .map(|entity| entity.privileges)
            .unwrap_or_default();
        Some(api_player_state(
            &view,
            players.stats(id).as_ref(),
            client.connection_state,
            privilege,
        ))
    }

    fn game(&self) -> Option<api::GameInfo> {
        game_info::read(
            composition::configstrings().as_ref(),
            composition::level().as_ref(),
        )
        .map(api_game)
    }

    fn vote(&self) -> Option<api::VoteCount> {
        composition::level().vote_time()?;
        votes::count(composition::configstrings().as_ref())
            .map(|(yes, no)| api::VoteCount::new(yes, no))
    }

    fn force_vote(&self, pass: bool) -> Result<bool, api::HostError> {
        votes::force(
            composition::level().as_ref(),
            composition::players().as_ref(),
            composition::player_control().as_ref(),
            pass,
        )
        .map_err(|_| api::HostError::EngineUnavailable)
    }

    fn register_command(
        &self,
        spec: api::CommandSpec,
        handler: Arc<dyn api::CommandHandler>,
    ) -> Result<api::CommandId, api::CommandError> {
        composition::commands()
            .register(domain_spec(&spec), wrapped(&handler))
            .inspect(|id| {
                if let Some(owner) = ownership::current() {
                    ownership::record_command(&owner, *id);
                }
            })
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
    owner: Option<ownership::Owner>,
    stopped: AtomicBool,
}

impl PluginSubscriber {
    fn new(plugin: Arc<dyn api::Plugin>) -> Self {
        let name = catch(|| plugin.name().to_owned()).unwrap_or_else(|_| "unnamed".to_owned());
        Self {
            plugin,
            name,
            owner: None,
            stopped: AtomicBool::new(false),
        }
    }

    /// The commands that the plugin registers while it reacts belong to the entry `owner`.
    fn owned_by(mut self, owner: Option<ownership::Owner>) -> Self {
        self.owner = owner;
        self
    }

    /// Runs the reaction of the plugin to an event. A plugin that panicked gets no more events and
    /// `fallback` stands for what it would have answered.
    fn guarded<R>(&self, event: &str, fallback: R, run: impl FnOnce(&dyn api::Plugin) -> R) -> R {
        if self.stopped.load(Ordering::Relaxed) {
            return fallback;
        }

        let _scope = ownership::enter(self.owner.as_ref());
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

    fn frame(&self) {
        self.guarded("frame", (), |plugin| plugin.frame(&PluginHost));
    }

    fn client_loaded(&self, client_id: i32) {
        let event = api::ClientEvent::new(api::ClientId::new(client_id));
        self.guarded("client_loaded", (), |plugin| {
            plugin.client_loaded(&PluginHost, &event);
        });
    }

    fn client_spawn(&self, client_id: i32) {
        let event = api::ClientEvent::new(api::ClientId::new(client_id));
        self.guarded("client_spawn", (), |plugin| {
            plugin.client_spawn(&PluginHost, &event);
        });
    }

    fn kamikaze_use(&self, client_id: i32) {
        let event = api::ClientEvent::new(api::ClientId::new(client_id));
        self.guarded("kamikaze_use", (), |plugin| {
            plugin.kamikaze_use(&PluginHost, &event);
        });
    }

    fn kamikaze_explode(&self, client_id: i32, is_used_on_demand: bool) {
        let event =
            api::KamikazeExplodeEvent::new(api::ClientId::new(client_id), is_used_on_demand);
        self.guarded("kamikaze_explode", (), |plugin| {
            plugin.kamikaze_explode(&PluginHost, &event);
        });
    }

    fn command(&self, caller_id: i32, name: &str, message: &str) {
        let event = api::CommandEvent::new(api::ClientId::new(caller_id), name, message);
        self.guarded("command", (), |plugin| {
            plugin.command(&PluginHost, &event);
        });
    }

    fn weapon_fired(&self, client_id: i32, weapon: i32) {
        let event = api::WeaponFiredEvent::new(api::ClientId::new(client_id), weapon);
        self.guarded("weapon_fired", (), |plugin| {
            plugin.weapon_fired(&PluginHost, &event);
        });
    }

    fn objective(&self, client_id: i32, kind: &str, count: i32) {
        let event = api::ObjectiveEvent::new(api::ClientId::new(client_id), kind, count);
        self.guarded("objective", (), |plugin| {
            plugin.objective(&PluginHost, &event);
        });
    }

    fn medal(&self, client_id: i32, medal: &str, total: i32) {
        let event = api::MedalEvent::new(api::ClientId::new(client_id), medal, total);
        self.guarded("medal", (), |plugin| plugin.medal(&PluginHost, &event));
    }

    fn flag_status(&self, team: i32, status: i32, carrier_id: Option<i32>) {
        let event = api::FlagStatusEvent::new(
            api::abi::team_from_code(team),
            status,
            carrier_id.map(api::ClientId::new),
        );
        self.guarded("flag_status", (), |plugin| {
            plugin.flag_status(&PluginHost, &event);
        });
    }

    fn cvar_changed(&self, name: &str, old_value: &str, new_value: &str) {
        let event = api::CvarChangedEvent::new(name, old_value, new_value);
        self.guarded("cvar_changed", (), |plugin| {
            plugin.cvar_changed(&PluginHost, &event);
        });
    }

    fn item_pickup(&self, client_id: i32, entity_id: i32, classname: &str) {
        let event = api::ItemEvent::new(api::ClientId::new(client_id), entity_id, classname);
        self.guarded("item_pickup", (), |plugin| {
            plugin.item_pickup(&PluginHost, &event);
        });
    }

    fn item_touch(&self, client_id: i32, entity_id: i32, classname: &str) -> bool {
        let event = api::ItemEvent::new(api::ClientId::new(client_id), entity_id, classname);
        self.guarded("item_touch", true, |plugin| {
            plugin.item_touch(&PluginHost, &event) != api::Verdict::Block
        })
    }

    fn map_change_attempt(&self, mapname: &str, factory: Option<&str>) -> bool {
        let event = api::MapChangeEvent::new(mapname, factory);
        self.guarded("map_change_attempt", true, |plugin| {
            plugin.map_change_attempt(&PluginHost, &event) != api::Verdict::Block
        })
    }

    fn catalog_ready(&self) {
        self.guarded("catalog_ready", (), |plugin| {
            plugin.catalog_ready(&PluginHost);
        });
    }

    fn rcon(&self, command: &str) {
        let event = api::RconEvent::new(command);
        self.guarded("rcon", (), |plugin| plugin.rcon(&PluginHost, &event));
    }

    fn vote_called(&self, client_id: i32, vote: &str, args: &str) -> bool {
        let event = api::VoteCalledEvent::new(api::ClientId::new(client_id), vote, args);
        self.guarded("vote_called", true, |plugin| {
            plugin.vote_called(&PluginHost, &event) != api::Verdict::Block
        })
    }

    fn vote(&self, client_id: i32, yes: bool) -> bool {
        let event = api::VoteEvent::new(api::ClientId::new(client_id), yes);
        self.guarded("vote", true, |plugin| {
            plugin.vote(&PluginHost, &event) != api::Verdict::Block
        })
    }

    fn team_switch_attempt(&self, client_id: i32, current: Team, target: TeamChoice) -> bool {
        let target = match target {
            TeamChoice::Team(team) => api::TeamChoice::Team(api_domain_team(team)),
            TeamChoice::Any => api::TeamChoice::Any,
        };
        let event = api::TeamSwitchAttemptEvent::new(
            api::ClientId::new(client_id),
            api_domain_team(current),
            target,
        );
        self.guarded("team_switch_attempt", true, |plugin| {
            plugin.team_switch_attempt(&PluginHost, &event) != api::Verdict::Block
        })
    }

    fn userinfo(&self, client_id: i32, changed: &[(String, String)]) -> UserinfoDecision {
        let changed: String = changed
            .iter()
            .map(|(key, value)| format!("\\{key}\\{value}"))
            .collect();
        let event = api::UserinfoEvent::new(api::ClientId::new(client_id), &changed);
        let verdict = self.guarded("userinfo", api::TextVerdict::Pass, |plugin| {
            plugin.userinfo(&PluginHost, &event)
        });
        match verdict {
            api::TextVerdict::Swallow => UserinfoDecision::Drop,
            api::TextVerdict::Replace(text) => UserinfoDecision::Update(
                api::UserinfoEvent::new(event.client_id, &text)
                    .pairs()
                    .map(|(key, value)| (key.to_owned(), value.to_owned()))
                    .collect(),
            ),
            _ => UserinfoDecision::Keep,
        }
    }

    fn vote_started(&self, caller: Option<i32>, vote: &str, args: &str) {
        let event = api::VoteStartedEvent::new(caller.map(api::ClientId::new), vote, args);
        self.guarded("vote_started", (), |plugin| {
            plugin.vote_started(&PluginHost, &event);
        });
    }

    fn vote_ended(&self, result: &VoteResult) {
        let event = api::VoteEndedEvent::new(
            &result.vote,
            &result.args,
            result.yes_votes,
            result.no_votes,
            result.passed,
        );
        self.guarded("vote_ended", (), |plugin| {
            plugin.vote_ended(&PluginHost, &event);
        });
    }

    fn game_countdown(&self) {
        self.guarded("game_countdown", (), |plugin| {
            plugin.game_countdown(&PluginHost);
        });
    }

    fn round_countdown(&self, round: i32) {
        let event = api::RoundEvent::new(round);
        self.guarded("round_countdown", (), |plugin| {
            plugin.round_countdown(&PluginHost, &event);
        });
    }

    fn round_start(&self, round: i32) {
        let event = api::RoundEvent::new(round);
        self.guarded("round_start", (), |plugin| {
            plugin.round_start(&PluginHost, &event);
        });
    }

    fn map(&self, mapname: &str, factory: &str) {
        let event = api::MapEvent::new(mapname, factory);
        self.guarded("map", (), |plugin| plugin.map(&PluginHost, &event));
    }

    fn stats(&self, kind: &str, message: &str) {
        let event = api::StatsEvent::new(kind, message);
        self.guarded("stats", (), |plugin| plugin.stats(&PluginHost, &event));
    }

    #[cfg(feature = "demo-recording")]
    fn demo_finished(&self, recording: &RecordingInfo) {
        let path = recording.path.to_string_lossy();
        let json = serde_json::json!({
            "name": recording.name,
            "path": path,
            "size": recording.size,
            "sidecar": serde_json::to_value(&recording.sidecar).unwrap_or_default(),
        })
        .to_string();
        let event = api::DemoFinishedEvent::new(
            &recording.name,
            &path,
            recording.sidecar.match_played,
            &json,
        );
        self.guarded("demo_finished", (), |plugin| {
            plugin.demo_finished(&PluginHost, &event);
        });
    }

    fn game_start(&self, start: &GameStart) {
        let event = api::GameStartEvent::new(&start.map, &start.factory, &start.json);
        self.guarded("game_start", (), |plugin| {
            plugin.game_start(&PluginHost, &event);
        });
    }

    fn round_end(&self, round: &RoundEnd) {
        let event = api::RoundEndEvent::new(
            round.round,
            round.team_won.map(api_domain_team),
            &round.json,
        );
        self.guarded("round_end", (), |plugin| {
            plugin.round_end(&PluginHost, &event);
        });
    }

    fn game_end(&self, end: &GameEnd) {
        let event = api::GameEndEvent::new(end.aborted, &end.map, &end.exit_message, &end.json);
        self.guarded("game_end", (), |plugin| {
            plugin.game_end(&PluginHost, &event);
        });
    }

    fn team_switch(&self, switch: &TeamSwitch) {
        let Some(client_id) = client_of(&switch.player) else {
            return;
        };
        let event = api::TeamSwitchEvent::new(
            client_id,
            api_domain_team(switch.old_team),
            api_domain_team(switch.new_team),
        );
        self.guarded("team_switch", (), |plugin| {
            plugin.team_switch(&PluginHost, &event);
        });
    }

    fn client_command<'a>(&self, client_id: i32, command: &'a str) -> Option<Cow<'a, str>> {
        let event = api::ClientCommandEvent::new(api::ClientId::new(client_id), command);
        self.guarded("client_command", Some(Cow::Borrowed(command)), |plugin| {
            text_after(plugin.client_command(&PluginHost, &event), command)
        })
    }

    fn server_command<'a>(&self, client_id: Option<i32>, command: &'a str) -> Option<Cow<'a, str>> {
        let event = api::ServerCommandEvent::new(client_id.map(api::ClientId::new), command);
        self.guarded("server_command", Some(Cow::Borrowed(command)), |plugin| {
            text_after(plugin.server_command(&PluginHost, &event), command)
        })
    }

    fn console_print<'a>(&self, text: &'a str) -> Option<Cow<'a, str>> {
        let event = api::ConsolePrintEvent::new(text);
        self.guarded("console_print", Some(Cow::Borrowed(text)), |plugin| {
            text_after(plugin.console_print(&PluginHost, &event), text)
        })
    }

    fn set_configstring<'a>(&self, index: u32, value: &'a str) -> Option<Cow<'a, str>> {
        let event = api::ConfigstringEvent::new(index, value);
        self.guarded("set_configstring", Some(Cow::Borrowed(value)), |plugin| {
            text_after(plugin.set_configstring(&PluginHost, &event), value)
        })
    }
}

/// What goes on with a text after a plugin had its say: the original, nothing, or a new text.
fn text_after(verdict: api::TextVerdict, original: &str) -> Option<Cow<'_, str>> {
    match verdict {
        api::TextVerdict::Swallow => None,
        api::TextVerdict::Replace(text) => Some(Cow::Owned(text)),
        _ => Some(Cow::Borrowed(original)),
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
    use shinqlx_plugin_api::database::{
        Hashes, KeyType, Keyspace, Lists, Sets, SortedSets, Strings,
    };

    use super::{
        HANDLERS, PluginHost, PluginSubscriber, Queue, api_cause, api_channel,
        api_connection_state, api_death_kind, api_domain_team, api_game, api_privilege, api_scope,
        api_weapon, catch, domain_channel, domain_outcome, domain_priority, domain_spec, ownership,
        register_in, register_owned_in, start_all, stop_in, unavailable, wrapped,
    };
    use crate::composition;
    use crate::domain::EngineUnavailable;
    use crate::domain::client_commands::ClientCall;
    use crate::domain::client_commands::memory::MemoryClientCommands;
    use crate::domain::commands::{
        Caller, ChannelKind, CommandContext, CommandOutcome, CommandRegistry,
    };
    use crate::domain::configstring::memory::MemoryConfigstrings;
    use crate::domain::console::memory::MemoryConsole;
    use crate::domain::cvar::memory::MemoryCvars;
    use crate::domain::database::Database;
    use crate::domain::database::memory::MemoryDatabase;
    use crate::domain::demo_recorder::memory::MemoryDemoRecorder;
    use crate::domain::demo_recorder::{
        RecorderState, RecordingSummary, RequestSummary, UnavailableRecorder,
    };
    use crate::domain::entities::memory::MemoryEntities;
    use crate::domain::entity_control::memory::{EntityCall, MemoryEntityControl};
    use crate::domain::entity_control::{EntityChange, EntityChangeError, EntityControl};
    use crate::domain::game_events::{ChatScope, GameEvents, Team};
    use crate::domain::game_info::{GameInfo, GameState, RoundState};
    use crate::domain::kept_replies::LaterReply;
    use crate::domain::level::memory::MemoryLevel;
    use crate::domain::permission_levels::memory::MemoryPermissionLevels;
    use crate::domain::player_control::memory::MemoryPlayerControl;
    use crate::domain::player_control::{PlayerChange, PlayerChangeError, PlayerControl};
    use crate::domain::player_death::{DeathKind, PlayerDeath};
    use crate::domain::players::memory::MemoryPlayers;
    use crate::domain::players::{
        CLIENT_ACTIVE, CLIENT_FREE, CLIENT_ZOMBIE, ConnectionState, PlayerCondition,
        PlayerStateView, PlayerStatsView, PrivilegeLevel, Weapon,
    };
    use crate::domain::priority::Priority;
    use crate::engine::types::{CS_STEAM_WORKSHOP_IDS, meansOfDeath_t};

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
    #[case(Team::Free, api::Team::Free)]
    #[case(Team::Red, api::Team::Red)]
    #[case(Team::Blue, api::Team::Blue)]
    #[case(Team::Spectator, api::Team::Spectator)]
    fn the_teams_of_the_domain_become_the_teams_of_the_api(
        #[case] team: Team,
        #[case] expected: api::Team,
    ) {
        assert_eq!(api_domain_team(team), expected);
    }

    #[test]
    fn the_numbers_of_the_domain_and_of_the_api_agree_for_weapons_states_and_levels() {
        let weapons = (1..=15)
            .map(|code| Weapon::from_code(code).map(|weapon| api_weapon(weapon).number()))
            .collect::<Vec<_>>();
        let states = (0..=4)
            .map(|code| {
                ConnectionState::from_code(code).map(|state| api_connection_state(state).number())
            })
            .collect::<Vec<_>>();
        let levels = (-1..=3)
            .map(|code| PrivilegeLevel::from_code(code).map(|level| api_privilege(level).number()))
            .collect::<Vec<_>>();

        assert_eq!(weapons, (1..=15).map(Some).collect::<Vec<_>>());
        assert_eq!(states, (0..=4).map(Some).collect::<Vec<_>>());
        assert_eq!(levels, (-1..=3).map(Some).collect::<Vec<_>>());
    }

    fn game_in(state: Option<GameState>, round_state: Option<RoundState>) -> GameInfo {
        GameInfo {
            map: "campgrounds".to_owned(),
            factory: "ca".to_owned(),
            state,
            round_state,
            red_score: 0,
            blue_score: 0,
            timelimit: 0,
            fraglimit: 0,
            roundlimit: 0,
            roundtimelimit: 0,
            scorelimit: 0,
            capturelimit: 0,
            teamsize: 0,
            maxclients: 0,
        }
    }

    #[test]
    fn every_state_of_the_game_and_of_the_round_reaches_the_plugins() {
        let states = [
            (GameState::Warmup, api::GameState::Warmup),
            (GameState::Countdown, api::GameState::Countdown),
            (GameState::InProgress, api::GameState::InProgress),
        ];
        let rounds = [
            (RoundState::Pregame, api::RoundState::Pregame),
            (RoundState::RoundWarmup, api::RoundState::RoundWarmup),
            (RoundState::RoundShuffle, api::RoundState::RoundShuffle),
            (RoundState::RoundBegun, api::RoundState::RoundBegun),
            (RoundState::RoundOver, api::RoundState::RoundOver),
            (RoundState::Postgame, api::RoundState::Postgame),
        ];

        for (domain, expected) in states {
            assert_eq!(api_game(game_in(Some(domain), None)).state, Some(expected));
        }
        for (domain, expected) in rounds {
            assert_eq!(
                api_game(game_in(None, Some(domain))).round_state,
                Some(expected)
            );
        }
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
    fn a_plugin_creates_cvars_with_flags_and_limits_through_the_port() {
        let cvars = MemoryCvars::default().with("sv_hostname", "arena");
        let _reset = composition::replace_cvars(cvars.clone());

        assert_eq!(
            PluginHost.create_cvar("sv_hostname", "x", api::CvarFlags::ARCHIVE),
            Ok(false)
        );
        assert_eq!(
            PluginHost.create_cvar("sample_new", "1", api::CvarFlags::ARCHIVE),
            Ok(true)
        );
        assert_eq!(
            PluginHost.create_limited_cvar("sample_ranged", "5", "1", "9", api::CvarFlags::ROM),
            Ok(true)
        );
        assert_eq!(
            PluginHost.create_limited_cvar("sv_hostname", "x", "1", "9", api::CvarFlags::ROM),
            Ok(false)
        );

        assert_eq!(PluginHost.cvar("sv_hostname"), Ok(Some("arena".to_owned())));
        assert_eq!(cvars.flags_of("sample_new"), Some(1));
        assert_eq!(cvars.flags_of("sample_ranged"), Some(64));
        assert_eq!(
            cvars.limits_of("sample_ranged"),
            Some(("1".to_owned(), "9".to_owned()))
        );
    }

    #[test]
    #[serial]
    fn a_plugin_changes_the_plugins_of_the_server_and_reads_which_are_loaded() {
        use crate::domain::plugin_control::memory::MemoryPluginControl;

        let control = MemoryPluginControl::default()
            .with_loaded(&["essentials", "ban"])
            .failing("broken", "PluginLoadError - it is broken");
        let _control = composition::replace_plugin_control(control.clone());

        assert_eq!(PluginHost.loaded_plugins(), ["essentials", "ban"]);
        assert_eq!(PluginHost.load_plugin("workshop"), Ok(()));
        assert_eq!(PluginHost.unload_plugin("ban"), Ok(()));
        assert_eq!(PluginHost.reload_plugin("essentials"), Ok(()));
        assert_eq!(PluginHost.load_preset_plugins(), Ok(()));
        assert_eq!(
            PluginHost.load_plugin("broken"),
            Err(api::PluginError::new("PluginLoadError - it is broken"))
        );
        assert_eq!(
            control.actions(),
            [
                "load workshop",
                "unload ban",
                "reload essentials",
                "load_preset ",
                "load broken"
            ]
        );
        assert_eq!(PluginHost.loaded_plugins(), ["essentials", "workshop"]);
    }

    #[test]
    #[serial]
    fn a_plugin_reads_the_maps_a_vote_can_name_and_the_factories() {
        use crate::maps::factory::Factory;
        use crate::maps::model::{FactoryInfo, MapInfo, WorldSpawn};
        use crate::maps::scan::Snapshot;
        use crate::maps::store;

        let map = |name: &str, message: &str| {
            let worldspawn = WorldSpawn {
                message: Some(message.to_owned()),
                ..WorldSpawn::default()
            };
            MapInfo::assemble(name, Some(worldspawn), Vec::new(), Vec::new())
        };
        let mut snapshot = Snapshot::default();
        for info in [
            map("campgrounds", "The Camping Grounds"),
            map("aerowalk", "Aerowalk"),
        ] {
            snapshot.maps.insert(info.key(), info);
        }
        let cold = map("coldmap", "Cold Storage");
        snapshot.catalog.insert(cold.key(), cold);
        snapshot.factories = vec![FactoryInfo {
            factory: Factory {
                id: "ca".to_owned(),
                title: None,
                author: None,
                description: None,
                basegt: None,
                cvars: Default::default(),
            },
            source: None,
        }];
        store::publish(snapshot);

        let maps = PluginHost.votable_maps();
        let factories = PluginHost.factory_ids();
        store::publish(Snapshot::default());
        let _ = store::take_publication();

        assert_eq!(
            maps,
            [
                api::MapEntry::new("aerowalk", "Aerowalk"),
                api::MapEntry::new("campgrounds", "The Camping Grounds"),
                api::MapEntry::new("coldmap", "Cold Storage"),
            ]
        );
        assert_eq!(factories, ["ca"]);
        assert_eq!(PluginHost.votable_maps(), Vec::new());
    }

    #[test]
    #[serial]
    fn a_plugin_reads_the_recorder_of_the_matches_and_asks_to_keep_a_recording() {
        let recording = |name: &str| RecordingSummary {
            name: name.to_owned(),
            size: 2048,
            match_played: true,
            players: 6,
            requests: vec![RequestSummary {
                reason: "afk".to_owned(),
                automatic: true,
            }],
        };
        let recorder = MemoryDemoRecorder::new(
            RecorderState::Recording,
            &[recording("old"), recording("new")],
        )
        .running(1);
        let _recorder = composition::replace_demo_recorder(recorder.clone());

        let status = PluginHost.demo_status();
        assert_eq!(status.state, api::DemoState::Recording);
        let current = status.current.expect("a running recording");
        assert_eq!(current.name, "new");
        assert_eq!(current.players, 6);
        assert_eq!(current.requests, [api::DemoRequest::automatic("afk")]);
        assert_eq!(
            PluginHost
                .recordings()
                .map(|demos| demos.into_iter().map(|demo| demo.name).collect::<Vec<_>>()),
            Ok(vec!["old".to_owned(), "new".to_owned()])
        );
        let kept = PluginHost.request_demo(Some(7), "nice").expect("kept");
        assert_eq!(kept.map(|kept| kept.name), Some("new".to_owned()));
        assert_eq!(recorder.requests(), [(Some(7), "nice".to_owned())]);
    }

    #[test]
    #[serial]
    fn a_plugin_sees_no_recorder_on_a_server_that_cannot_record_and_an_error_when_it_breaks() {
        let _recorder = composition::replace_demo_recorder(UnavailableRecorder);
        assert_eq!(PluginHost.demo_status(), api::DemoStatus::unavailable());
        assert_eq!(PluginHost.recordings(), Ok(Vec::new()));
        assert_eq!(PluginHost.request_demo(None, ""), Ok(None));

        let _broken = composition::replace_demo_recorder(
            MemoryDemoRecorder::new(RecorderState::Waiting, &[]).broken(),
        );
        assert_eq!(
            PluginHost.recordings(),
            Err(api::HostError::EngineUnavailable)
        );
        assert_eq!(
            PluginHost.request_demo(None, ""),
            Err(api::HostError::EngineUnavailable)
        );
    }

    #[test]
    #[serial]
    fn a_plugin_reads_and_sets_the_workshop_items_of_the_game() {
        let _configstrings = composition::replace_configstrings(
            MemoryConfigstrings::default().with(CS_STEAM_WORKSHOP_IDS as u16, "1234 5678 x 9101"),
        );

        assert_eq!(PluginHost.workshop_items(), Ok(vec![1234, 5678, 9101]));
        assert_eq!(PluginHost.set_workshop_items(&[7, 8]), Ok(()));
        assert_eq!(
            composition::configstrings().get(CS_STEAM_WORKSHOP_IDS as u16),
            Ok("7 8".to_owned())
        );
        assert_eq!(PluginHost.workshop_items(), Ok(vec![7, 8]));
        assert_eq!(PluginHost.set_workshop_items(&[]), Ok(()));
        assert_eq!(PluginHost.workshop_items(), Ok(Vec::new()));
    }

    #[test]
    #[serial]
    fn a_plugin_reads_what_the_console_printed_for_a_command() {
        let console = MemoryConsole::default()
            .expecting("cvarlist", 3)
            .printing_into(composition::console_capture(), "a 1\nb 2\n");
        let _reset = composition::replace_console(console.clone());

        assert_eq!(
            PluginHost.execute_with_output("cvarlist"),
            Ok("a 1\nb 2\n".to_owned())
        );
        assert_eq!(PluginHost.execute("cvarlist"), Ok(()));
        assert_eq!(
            PluginHost.execute_with_output("cvarlist"),
            Ok("a 1\nb 2\n".to_owned())
        );
        assert_eq!(console.executed(), ["cvarlist", "cvarlist", "cvarlist"]);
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
    fn a_plugin_says_a_message_in_the_chat_of_everybody() {
        let console = MemoryConsole::default();
        let _reset = composition::replace_console(console.clone());

        assert_eq!(PluginHost.say("^7Leavers: ^6bob \"x\""), Ok(()));
        assert_eq!(
            PluginHost.say(&format!("^1{}", "word ".repeat(30).trim_end())),
            Ok(())
        );

        let broadcasts = console.broadcasts();
        assert_eq!(broadcasts[0], "print \"^7Leavers: ^6bob 'x'\n\"\n");
        assert_eq!(broadcasts.len(), 2);
        assert!(broadcasts[1].starts_with("print \"^1word word"));
        assert!(broadcasts[1].contains(" \nword word"));
    }

    #[test]
    #[serial]
    fn a_plugin_sees_the_players_that_are_connected() {
        let players = MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(1, CLIENT_ACTIVE, r"\name\bob\ip\192.0.2.1:27960", 11)
            .with_entity(1, "bob", 1, 0)
            .with_client(2, CLIENT_FREE, "", 0)
            .with_client(3, CLIENT_ACTIVE, r"\name\eve", 33);
        let _reset = composition::replace_players(players);
        let bob = api::PlayerInfo::new(api::ClientId::new(1), "bob", 11, api::Team::Red)
            .with_ip("192.0.2.1");
        let eve = api::PlayerInfo::new(api::ClientId::new(3), "eve", 33, api::Team::Free);

        assert_eq!(PluginHost.player(api::ClientId::new(1)), Some(bob.clone()));
        assert_eq!(PluginHost.player(api::ClientId::new(2)), None);
        assert_eq!(PluginHost.player(api::ClientId::new(0)), None);
        assert_eq!(PluginHost.players(), [bob, eve]);
    }

    #[test]
    #[serial]
    fn a_plugin_writes_to_the_log_of_the_server_with_its_name() {
        use shinqlx_plugin_api::LogExt;

        use crate::logging::capture;

        capture::install();
        let mark = capture::mark();

        PluginHost.warn("demo_plugin", "careful");
        PluginHost.debug("demo_plugin", "details");

        let lines = capture::records_since(mark)
            .into_iter()
            .filter(|(_, _, message)| message.starts_with("demo_plugin: "))
            .collect::<Vec<_>>();
        assert_eq!(
            lines,
            [
                (
                    log::Level::Warn,
                    "shinqlx".to_owned(),
                    "demo_plugin: careful".to_owned()
                ),
                (
                    log::Level::Debug,
                    "shinqlx".to_owned(),
                    "demo_plugin: details".to_owned()
                ),
            ]
        );
    }

    #[test]
    #[serial]
    fn a_plugin_tells_a_bot_from_a_player_over_the_network() {
        let players = MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(1, CLIENT_ACTIVE, r"\name\bob", 11)
            .with_client(2, CLIENT_ACTIVE, r"\name\Anarki", 0)
            .with_bot(2);
        let _reset = composition::replace_players(players);

        assert_eq!(
            PluginHost
                .players()
                .iter()
                .map(|player| player.is_bot)
                .collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    #[serial]
    fn a_player_that_is_still_connecting_has_the_name_of_the_user_info() {
        let players = MemoryPlayers::default()
            .with_client(1, CLIENT_ACTIVE, r"\name\^1bob\ip\192.0.2.1:27960", 11)
            .with_entity(1, "", 0, 0);
        let _reset = composition::replace_players(players);

        let player = PluginHost.player(api::ClientId::new(1));

        assert_eq!(player.map(|player| player.name), Some("^1bob".to_owned()));
    }

    #[test]
    #[serial]
    fn a_plugin_tells_a_player_through_the_port() {
        let players = MemoryPlayers::default().with_client(1, CLIENT_ACTIVE, r"\name\bob", 11);
        let _players = composition::replace_players(players);
        let clients = MemoryClientCommands::default().with_client(1);
        let _clients = composition::replace_client_commands(clients.clone());

        assert_eq!(PluginHost.tell(api::ClientId::new(1), "100% sure"), Ok(()));

        assert_eq!(
            clients.calls(),
            [ClientCall::ServerCommand {
                client_id: Some(1),
                command: "print \"100％ sure\n\"\n".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn a_plugin_shows_a_player_a_text_in_the_middle_of_the_screen() {
        let players = MemoryPlayers::default().with_client(1, CLIENT_ACTIVE, r"\name\bob", 11);
        let _players = composition::replace_players(players);
        let clients = MemoryClientCommands::default().with_client(1);
        let _clients = composition::replace_client_commands(clients.clone());

        assert_eq!(
            PluginHost.center_print(api::ClientId::new(1), r#"say "hi""#),
            Ok(())
        );

        assert_eq!(
            clients.calls(),
            [ClientCall::ServerCommand {
                client_id: Some(1),
                command: "cp \"say ＂hi＂\"".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn a_plugin_sends_a_server_command_to_one_client() {
        let players = MemoryPlayers::default().with_client(1, CLIENT_ACTIVE, r"\name\bob", 11);
        let _players = composition::replace_players(players);
        let clients = MemoryClientCommands::default().with_client(1);
        let _clients = composition::replace_client_commands(clients.clone());

        assert_eq!(
            PluginHost.send_server_command(api::ClientId::new(1), "playSound a.wav"),
            Ok(())
        );
        assert_eq!(
            PluginHost.send_server_command(api::ClientId::new(2), "playSound a.wav"),
            Err(api::HostError::NoSuchPlayer)
        );

        assert_eq!(
            clients.calls(),
            [ClientCall::ServerCommand {
                client_id: Some(1),
                command: "playSound a.wav".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn a_plugin_reads_and_writes_the_configstrings() {
        let configstrings = MemoryConfigstrings::default().with(660, r"n\bob");
        let _configstrings = composition::replace_configstrings(configstrings);

        assert_eq!(PluginHost.configstring(660), Ok(r"n\bob".to_owned()));
        assert_eq!(PluginHost.configstring(661), Ok(String::new()));
        assert_eq!(PluginHost.set_configstring(661, r"n\amy\cn\ab"), Ok(()));
        assert_eq!(PluginHost.configstring(661), Ok(r"n\amy\cn\ab".to_owned()));
        assert_eq!(
            PluginHost.configstring(70_000),
            Err(api::HostError::EngineUnavailable)
        );
        assert_eq!(
            PluginHost.set_configstring(70_000, "x"),
            Err(api::HostError::EngineUnavailable)
        );
    }

    #[test]
    #[serial]
    fn a_plugin_changes_the_name_of_a_player_and_keeps_the_rest_of_the_userinfo() {
        let players = MemoryPlayers::default().with_client(
            1,
            CLIENT_ACTIVE,
            r"\name\bob\rate\25000\model\sarge",
            11,
        );
        let _players = composition::replace_players(players);
        let clients = MemoryClientCommands::default().with_client(1);
        let _clients = composition::replace_client_commands(clients.clone());

        assert_eq!(
            PluginHost.set_player_name(api::ClientId::new(1), "^1bob"),
            Ok(())
        );
        assert_eq!(
            PluginHost.set_player_name(api::ClientId::new(2), "^1bob"),
            Err(api::HostError::NoSuchPlayer)
        );

        assert_eq!(
            clients.calls(),
            [ClientCall::Execute {
                client_id: 1,
                command: r#"userinfo "\name\^1bob\rate\25000\model\sarge""#.to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn a_plugin_cannot_show_anything_to_a_slot_that_is_not_in_the_game() {
        let players = MemoryPlayers::default()
            .with_client(1, CLIENT_ZOMBIE, "", 11)
            .with_client(2, CLIENT_FREE, "", 0);
        let _players = composition::replace_players(players);
        let clients = MemoryClientCommands::default()
            .with_client(1)
            .with_client(2);
        let _clients = composition::replace_client_commands(clients.clone());

        for id in [1, 2, 3] {
            let id = api::ClientId::new(id);
            assert_eq!(
                PluginHost.tell(id, "hello"),
                Err(api::HostError::NoSuchPlayer)
            );
            assert_eq!(
                PluginHost.center_print(id, "hello"),
                Err(api::HostError::NoSuchPlayer)
            );
        }
        assert_eq!(clients.calls(), []);
    }

    #[test]
    #[serial]
    fn a_plugin_has_the_server_run_a_command_of_a_client() {
        let players = MemoryPlayers::default()
            .with_client(1, CLIENT_ACTIVE, r"\name\bob", 11)
            .with_client(2, CLIENT_FREE, "", 0);
        let _players = composition::replace_players(players);
        let clients = MemoryClientCommands::default().with_client(1);
        let _clients = composition::replace_client_commands(clients.clone());

        assert_eq!(
            PluginHost.client_command(api::ClientId::new(1), "say hi"),
            Ok(())
        );
        assert_eq!(
            PluginHost.client_command(api::ClientId::new(2), "say hi"),
            Err(api::HostError::NoSuchPlayer)
        );

        assert_eq!(
            clients.calls(),
            [ClientCall::Execute {
                client_id: 1,
                command: "say hi".to_owned()
            }]
        );
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "reads the time zone of the system, which Miri does not allow"
    )]
    fn a_plugin_reads_the_local_time_of_the_server() {
        let time = PluginHost
            .local_time(1_700_000_000)
            .expect("the time should be in range");

        assert_eq!(time.len(), 19);
        assert!(time.starts_with("2023-11-1"), "{time}");
        assert_eq!(
            PluginHost.local_time(i64::MAX),
            Err(api::HostError::EngineUnavailable)
        );
    }

    #[test]
    #[serial]
    fn a_plugin_kicks_a_client_through_the_port() {
        let players = MemoryPlayers::default()
            .with_client(1, CLIENT_ACTIVE, r"\name\bob", 11)
            .with_client(2, CLIENT_FREE, "", 0);
        let _players = composition::replace_players(players);
        let clients = MemoryClientCommands::default().with_client(1);
        let _clients = composition::replace_client_commands(clients.clone());

        assert_eq!(PluginHost.kick(api::ClientId::new(1), "bye"), Ok(()));
        assert_eq!(
            PluginHost.kick(api::ClientId::new(2), "bye"),
            Err(api::HostError::NoSuchPlayer)
        );
        assert_eq!(
            PluginHost.kick(api::ClientId::new(3), "bye"),
            Err(api::HostError::NoSuchPlayer)
        );

        assert_eq!(
            clients.calls(),
            [ClientCall::Drop {
                client_id: 1,
                reason: "bye".to_owned()
            }]
        );
    }

    #[test]
    #[serial]
    fn a_plugin_changes_a_player_through_the_port() {
        let control = MemoryPlayerControl::default().with_player(1);
        let _control = composition::replace_player_control(control.clone());

        for change in [
            api::PlayerChange::Health(50),
            api::PlayerChange::Armor(10),
            api::PlayerChange::Score(3),
            api::PlayerChange::Noclip(true),
            api::PlayerChange::Spawn,
        ] {
            assert_eq!(
                PluginHost.change_player(api::ClientId::new(1), change),
                Ok(())
            );
        }
        assert_eq!(
            PluginHost.change_player(api::ClientId::new(2), api::PlayerChange::Spawn),
            Err(api::HostError::NoSuchPlayer)
        );

        assert_eq!(
            control.applied(),
            [
                (1, PlayerChange::Health(50)),
                (1, PlayerChange::Armor(10)),
                (1, PlayerChange::Score(3)),
                (1, PlayerChange::Noclip(true)),
                (1, PlayerChange::Spawn),
            ]
        );
    }

    #[test]
    #[serial]
    fn a_plugin_changes_the_weapons_powerups_and_position_of_a_player_through_the_port() {
        let control = MemoryPlayerControl::default().with_player(1);
        let _control = composition::replace_player_control(control.clone());
        let mut held = [false; 15];
        held[4] = true;
        let mut ammo = [0; 15];
        ammo[4] = 25;

        for change in [
            api::PlayerChange::Weapon(api::Weapon::RocketLauncher),
            api::PlayerChange::Weapons(held),
            api::PlayerChange::Ammos(ammo),
            api::PlayerChange::Powerups(api::Powerups::from_array([30_000, 0, 5_000, 0, 0, 0])),
            api::PlayerChange::Holdable(api::Holdable::Teleporter),
            api::PlayerChange::DropHoldable,
            api::PlayerChange::Flight(api::Flight::from_array([16_000, 16_000, 800, 200])),
            api::PlayerChange::Invulnerability(3_000),
            api::PlayerChange::Velocity([0.0, 0.0, 300.0]),
            api::PlayerChange::Position([1.5, -2.5, 3.0]),
            api::PlayerChange::Privileges(api::PrivilegeLevel::Admin),
        ] {
            assert_eq!(
                PluginHost.change_player(api::ClientId::new(1), change),
                Ok(())
            );
        }

        let mut weapons = [0; 15];
        weapons[4] = 1;
        assert_eq!(
            control.applied(),
            [
                (1, PlayerChange::Weapon(5)),
                (1, PlayerChange::Weapons(weapons)),
                (1, PlayerChange::Ammos(ammo)),
                (1, PlayerChange::Powerups([30_000, 0, 5_000, 0, 0, 0])),
                (1, PlayerChange::Holdable(27)),
                (1, PlayerChange::DropHoldable),
                (1, PlayerChange::Flight([16_000, 16_000, 800, 200])),
                (1, PlayerChange::Invulnerability(3_000)),
                (1, PlayerChange::Velocity([0.0, 0.0, 300.0])),
                (1, PlayerChange::Position([1.5, -2.5, 3.0])),
                (1, PlayerChange::Privileges(2)),
            ]
        );
    }

    struct RefusingEntities(EntityChangeError);

    impl EntityControl for RefusingEntities {
        fn apply(&self, _entity_id: i32, _change: EntityChange) -> Result<(), EntityChangeError> {
            Err(self.0)
        }

        fn remove_dropped_items(&self) {}

        fn destroy_kamikaze_timers(&self) {}

        fn set_weapon_respawn_time(&self, _respawn_time: i32) {}

        fn spawn(&self, _vars: &[(String, String)]) -> bool {
            false
        }

        fn spawn_item(&self, _item_id: i32, _position: [i32; 3]) {}
    }

    #[test]
    #[serial]
    fn a_plugin_reads_the_entities_of_the_game() {
        let _entities = composition::replace_entities(
            MemoryEntities::default()
                .with_entity(70, "item_armor_body", 2, [64.0, 0.0, 16.0], true)
                .with_entity(71, "func_door", 4, [0.0; 3], false),
        );

        assert_eq!(
            PluginHost.entities(true),
            Ok(vec![api::EntityInfo::new(
                70,
                "item_armor_body",
                2,
                [64.0, 0.0, 16.0],
                true
            )])
        );
        assert_eq!(PluginHost.entities(false).map(|all| all.len()), Ok(2));
    }

    #[test]
    #[serial]
    fn without_a_game_module_there_are_no_entities_and_no_items() {
        let _entities = composition::replace_entities(MemoryEntities::default());

        assert_eq!(
            PluginHost.entities(true),
            Err(api::HostError::EngineUnavailable)
        );
        assert_eq!(
            PluginHost.item_classnames(),
            Err(api::HostError::EngineUnavailable)
        );
    }

    #[test]
    #[serial]
    fn a_plugin_changes_the_entities_of_the_game_through_the_port() {
        let _entities = composition::replace_entities(
            MemoryEntities::default().with_items(&["noitem", "item_a", "item_b"]),
        );
        let control = MemoryEntityControl::default()
            .with_entity(70)
            .with_entity(71);
        let _control = composition::replace_entity_control(control.clone());

        assert_eq!(
            PluginHost.change_entity(70, api::EntityChange::Free),
            Ok(())
        );
        assert_eq!(
            PluginHost.change_entity(71, api::EntityChange::Move([1.0, 2.0, 3.0])),
            Ok(())
        );
        assert_eq!(
            PluginHost.change_entity(70, api::EntityChange::ReplaceItem(2)),
            Ok(())
        );
        assert_eq!(
            PluginHost.change_entity(70, api::EntityChange::ReplaceItem(0)),
            Ok(())
        );
        assert_eq!(
            control.calls(),
            [
                EntityCall::Change(70, EntityChange::Free),
                EntityCall::Change(71, EntityChange::Move([1.0, 2.0, 3.0])),
                EntityCall::Change(70, EntityChange::ReplaceItem(2)),
                EntityCall::Change(70, EntityChange::ReplaceItem(0)),
            ]
        );
    }

    #[rstest]
    #[case(63, api::EntityChange::Free, api::HostError::NoSuchEntity)]
    #[case(1024, api::EntityChange::Free, api::HostError::NoSuchEntity)]
    #[case(99, api::EntityChange::Free, api::HostError::NoSuchEntity)]
    #[case(70, api::EntityChange::Move([f32::NAN, 0.0, 0.0]), api::HostError::InvalidArgument)]
    #[case(70, api::EntityChange::ReplaceItem(3), api::HostError::InvalidArgument)]
    #[case(70, api::EntityChange::ReplaceItem(-1), api::HostError::InvalidArgument)]
    #[serial]
    fn a_change_the_game_would_not_survive_is_refused_before_the_port(
        #[case] entity_id: i32,
        #[case] change: api::EntityChange,
        #[case] expected: api::HostError,
    ) {
        let _entities = composition::replace_entities(
            MemoryEntities::default().with_items(&["noitem", "item_a", "item_b"]),
        );
        let control = MemoryEntityControl::default().with_entity(70);
        let _control = composition::replace_entity_control(control.clone());

        assert_eq!(PluginHost.change_entity(entity_id, change), Err(expected));
        assert_eq!(control.calls(), []);
    }

    #[rstest]
    #[case(EntityChangeError::NoSuchEntity, api::HostError::NoSuchEntity)]
    #[case(EntityChangeError::NotAnItem, api::HostError::InvalidArgument)]
    #[case(EntityChangeError::NotAPlayer, api::HostError::InvalidArgument)]
    #[case(EntityChangeError::NotLinked, api::HostError::EngineUnavailable)]
    #[serial]
    fn why_an_entity_was_not_changed_reaches_the_plugin(
        #[case] error: EntityChangeError,
        #[case] expected: api::HostError,
    ) {
        let _control = composition::replace_entity_control(RefusingEntities(error));

        assert_eq!(
            PluginHost.change_entity(70, api::EntityChange::Free),
            Err(expected)
        );
    }

    #[test]
    #[serial]
    fn a_plugin_spawns_an_entity_and_finds_it_again() {
        let entities =
            MemoryEntities::default().with_entity(200, "func_door", 4, [1.0, 2.0, 3.0], false);
        let _entities = composition::replace_entities(entities.clone());
        let control = MemoryEntityControl::default().spawning_into(entities, 200);
        let _control = composition::replace_entity_control(control.clone());

        assert_eq!(
            PluginHost.spawn_entity("func_door", &[("wait", "2")]),
            Ok(Some(api::EntityInfo::new(
                200,
                "func_door",
                4,
                [1.0, 2.0, 3.0],
                true
            )))
        );
        assert_eq!(
            PluginHost.spawn_entity("", &[]),
            Err(api::HostError::InvalidArgument)
        );
        assert_eq!(
            PluginHost.spawn_entity("func_door", &[("classname", "x")]),
            Err(api::HostError::InvalidArgument)
        );
        assert_eq!(
            control.calls(),
            [EntityCall::Spawn(vec![
                ("classname".to_owned(), "func_door".to_owned()),
                ("wait".to_owned(), "2".to_owned()),
            ])]
        );
    }

    #[test]
    #[serial]
    fn a_spawn_the_game_does_not_do_gives_no_entity() {
        let _entities = composition::replace_entities(MemoryEntities::default());
        let _control =
            composition::replace_entity_control(MemoryEntityControl::default().failing_spawns());

        assert_eq!(PluginHost.spawn_entity("func_door", &[]), Ok(None));
    }

    #[test]
    #[serial]
    fn a_plugin_reads_the_items_and_spawns_one() {
        let _entities = composition::replace_entities(
            MemoryEntities::default().with_items(&["noitem", "item_a", "item_b"]),
        );
        let control = MemoryEntityControl::default();
        let _control = composition::replace_entity_control(control.clone());

        assert_eq!(
            PluginHost.item_classnames(),
            Ok(vec!["item_a".to_owned(), "item_b".to_owned()])
        );
        assert_eq!(PluginHost.spawn_item(2, [1, 2, 3]), Ok(()));
        assert_eq!(
            PluginHost.spawn_item(3, [1, 2, 3]),
            Err(api::HostError::InvalidArgument)
        );
        assert_eq!(
            PluginHost.spawn_item(0, [1, 2, 3]),
            Err(api::HostError::InvalidArgument)
        );
        assert_eq!(control.calls(), [EntityCall::SpawnItem(2, [1, 2, 3])]);
    }

    #[test]
    #[serial]
    fn a_plugin_cleans_up_the_world_through_the_port() {
        let control = MemoryEntityControl::default();
        let _control = composition::replace_entity_control(control.clone());

        assert_eq!(PluginHost.remove_dropped_items(), Ok(()));
        assert_eq!(PluginHost.destroy_kamikaze_timers(), Ok(()));
        assert_eq!(PluginHost.set_weapon_respawn_time(250), Ok(()));
        assert_eq!(
            PluginHost.set_weapon_respawn_time(-1),
            Err(api::HostError::InvalidArgument)
        );
        assert_eq!(
            control.calls(),
            [
                EntityCall::RemoveDroppedItems,
                EntityCall::DestroyKamikazeTimers,
                EntityCall::SetWeaponRespawnTime(250),
            ]
        );
    }

    struct Refusing(PlayerChangeError);

    impl PlayerControl for Refusing {
        fn apply(&self, _client_id: i32, _change: PlayerChange) -> Result<(), PlayerChangeError> {
            Err(self.0)
        }
    }

    #[rstest]
    #[case(PlayerChangeError::NoSuchPlayer, api::HostError::NoSuchPlayer)]
    #[case(PlayerChangeError::NothingToChange, api::HostError::NothingToChange)]
    #[case(
        PlayerChangeError::EngineUnavailable,
        api::HostError::EngineUnavailable
    )]
    #[serial]
    fn the_reason_why_a_change_did_not_happen_reaches_the_plugin(
        #[case] refused: PlayerChangeError,
        #[case] expected: api::HostError,
    ) {
        let _control = composition::replace_player_control(Refusing(refused));

        assert_eq!(
            PluginHost.change_player(api::ClientId::new(1), api::PlayerChange::Spawn),
            Err(expected)
        );
    }

    #[test]
    #[serial]
    fn a_plugin_reads_and_writes_the_database_of_the_plugins() {
        let database = MemoryDatabase::default()
            .with_text("minqlx:motd:home", "welcome")
            .with_member("minqlx:motd", "home");
        let _database = composition::replace_database(database.clone());

        assert_eq!(
            PluginHost.get("minqlx:motd:home"),
            Ok(Some("welcome".to_owned()))
        );
        assert_eq!(PluginHost.get("none"), Ok(None));
        assert_eq!(PluginHost.set("minqlx:motd:away", "bye"), Ok(()));
        assert_eq!(PluginHost.sadd("minqlx:motd", "away"), Ok(true));
        assert_eq!(PluginHost.sadd("minqlx:motd", "away"), Ok(false));
        assert_eq!(
            PluginHost.smembers("minqlx:motd"),
            Ok(vec!["away".to_owned(), "home".to_owned()])
        );
        assert_eq!(PluginHost.srem("minqlx:motd", "home"), Ok(true));
        assert_eq!(PluginHost.srem("minqlx:motd", "home"), Ok(false));
        assert_eq!(PluginHost.del("minqlx:motd:home"), Ok(true));
        assert_eq!(PluginHost.del("minqlx:motd:home"), Ok(false));

        assert_eq!(database.get("minqlx:motd:away"), Ok(Some("bye".to_owned())));
    }

    #[test]
    #[serial]
    fn a_plugin_sees_the_type_of_the_value_at_a_key() {
        let database = MemoryDatabase::default()
            .with_text("text", "a")
            .with_member("set", "a")
            .with_field("hash", "a", "b")
            .with_item("list", "a")
            .with_scored("sorted", "a", 1.0);
        let _database = composition::replace_database(database);

        for (key, kind) in [
            ("text", KeyType::Text),
            ("set", KeyType::Set),
            ("hash", KeyType::Hash),
            ("list", KeyType::List),
            ("sorted", KeyType::SortedSet),
            ("none", KeyType::Missing),
        ] {
            assert_eq!(PluginHost.key_type(key), Ok(kind), "{key}");
        }
    }

    #[test]
    #[serial]
    fn a_plugin_uses_hashes_sorted_sets_and_keys_of_the_database() {
        let database = MemoryDatabase::default()
            .with_field("minqlx:ban:1:0", "reason", "cheating")
            .with_scored("minqlx:ban:1", "0", 100.0);
        let _database = composition::replace_database(database.clone());

        assert_eq!(
            PluginHost.hget("minqlx:ban:1:0", "reason"),
            Ok(Some("cheating".to_owned()))
        );
        assert_eq!(
            PluginHost.hset("minqlx:ban:1:0", "expires", "soon"),
            Ok(true)
        );
        assert_eq!(
            PluginHost.hgetall("minqlx:ban:1:0"),
            Ok(vec![
                ("expires".to_owned(), "soon".to_owned()),
                ("reason".to_owned(), "cheating".to_owned())
            ])
        );
        assert_eq!(PluginHost.hdel("minqlx:ban:1:0", "expires"), Ok(true));
        assert_eq!(PluginHost.zadd("minqlx:ban:1", "1", 200.0), Ok(true));
        assert_eq!(PluginHost.zcard("minqlx:ban:1"), Ok(2));
        assert_eq!(
            PluginHost.zrange_by_score("minqlx:ban:1", 150.0, f64::INFINITY),
            Ok(vec![("1".to_owned(), 200.0)])
        );
        assert_eq!(PluginHost.zrem("minqlx:ban:1", "0"), Ok(true));
        let mut keys = PluginHost.keys("minqlx:ban:*").unwrap_or_default();
        keys.sort();
        assert_eq!(keys, ["minqlx:ban:1", "minqlx:ban:1:0"]);

        assert_eq!(
            database.hash_get("minqlx:ban:1:0", "reason"),
            Ok(Some("cheating".to_owned()))
        );
    }

    #[test]
    #[serial]
    fn a_plugin_ranks_the_scores_of_the_database() {
        let database = MemoryDatabase::default()
            .with_scored("minqlx:midair", "1", 3.0)
            .with_scored("minqlx:midair", "2", 8.0);
        let _database = composition::replace_database(database.clone());

        assert_eq!(PluginHost.zincr_by("minqlx:midair", "1", 6.0), Ok(9.0));
        assert_eq!(
            PluginHost.zrevrange("minqlx:midair", 0, 1),
            Ok(vec![("1".to_owned(), 9.0), ("2".to_owned(), 8.0)])
        );
        assert_eq!(
            PluginHost.zrange("minqlx:midair", 0, 0),
            Ok(vec![("2".to_owned(), 8.0)])
        );
        assert_eq!(PluginHost.zscore("minqlx:midair", "2"), Ok(Some(8.0)));
        assert_eq!(PluginHost.zscore("minqlx:midair", "3"), Ok(None));
        assert_eq!(
            PluginHost.zrem_range_by_score("minqlx:midair", 0.0, 8.5),
            Ok(1)
        );

        assert_eq!(database.sorted_len("minqlx:midair"), Ok(1));
    }

    #[test]
    #[serial]
    fn a_plugin_counts_and_reads_many_texts_of_the_database() {
        let database = MemoryDatabase::default()
            .with_text("minqlx:players:1:kills", "9")
            .with_member("minqlx:banvote", "1");
        let _database = composition::replace_database(database.clone());

        assert_eq!(PluginHost.incr_by("minqlx:players:1:kills", 1), Ok(10));
        assert_eq!(PluginHost.incr_by("minqlx:players:2:kills", 1), Ok(1));
        assert_eq!(PluginHost.set_nx("minqlx:lock", "me"), Ok(true));
        assert_eq!(PluginHost.set_nx("minqlx:lock", "you"), Ok(false));
        assert_eq!(
            PluginHost.mget(&["minqlx:players:1:kills", "none", "minqlx:lock"]),
            Ok(vec![Some("10".to_owned()), None, Some("me".to_owned())])
        );
        assert_eq!(PluginHost.sismember("minqlx:banvote", "1"), Ok(true));
        assert_eq!(PluginHost.sismember("minqlx:banvote", "2"), Ok(false));
        assert_eq!(PluginHost.hincr_by("minqlx:stats", "games", 1), Ok(1));
        assert_eq!(PluginHost.hincr_by("minqlx:stats", "games", 1), Ok(2));
        PluginHost
            .set("minqlx:word", "x")
            .expect("memory should store");
        assert_eq!(
            PluginHost.incr_by("minqlx:word", 1),
            Err(api::HostError::Database)
        );

        assert_eq!(database.get("minqlx:lock"), Ok(Some("me".to_owned())));
    }

    #[test]
    #[serial]
    fn a_plugin_keeps_the_names_of_a_player_in_a_list_of_the_database() {
        let database = MemoryDatabase::default().with_item("minqlx:players:1", "old");
        let _database = composition::replace_database(database.clone());

        assert_eq!(PluginHost.lpush("minqlx:players:1", "new"), Ok(2));
        assert_eq!(PluginHost.rpush("minqlx:players:1", "oldest"), Ok(3));
        assert_eq!(PluginHost.llen("minqlx:players:1"), Ok(3));
        assert_eq!(
            PluginHost.lrange("minqlx:players:1", 0, 1),
            Ok(vec!["new".to_owned(), "old".to_owned()])
        );
        assert_eq!(
            PluginHost.lindex("minqlx:players:1", 0),
            Ok(Some("new".to_owned()))
        );
        assert_eq!(
            PluginHost.lrange_many(&["minqlx:players:1", "minqlx:players:2"], 0, 0),
            Ok(vec![vec!["new".to_owned()], vec![]])
        );
        assert_eq!(PluginHost.ltrim("minqlx:players:1", 0, 1), Ok(()));

        assert_eq!(database.list_len("minqlx:players:1"), Ok(2));
    }

    #[test]
    #[serial]
    fn a_database_that_is_down_is_an_error_for_the_plugin() {
        let _database = composition::replace_database(MemoryDatabase::down());

        assert_eq!(PluginHost.get("a"), Err(api::HostError::Database));
        assert_eq!(PluginHost.set("a", "1"), Err(api::HostError::Database));
        assert_eq!(PluginHost.del("a"), Err(api::HostError::Database));
        assert_eq!(PluginHost.sadd("s", "x"), Err(api::HostError::Database));
        assert_eq!(PluginHost.srem("s", "x"), Err(api::HostError::Database));
        assert_eq!(PluginHost.smembers("s"), Err(api::HostError::Database));
        assert_eq!(PluginHost.exists("a"), Err(api::HostError::Database));
        assert_eq!(PluginHost.keys("*"), Err(api::HostError::Database));
        assert_eq!(PluginHost.hget("h", "f"), Err(api::HostError::Database));
        assert_eq!(
            PluginHost.hset("h", "f", "v"),
            Err(api::HostError::Database)
        );
        assert_eq!(PluginHost.hdel("h", "f"), Err(api::HostError::Database));
        assert_eq!(PluginHost.hgetall("h"), Err(api::HostError::Database));
        assert_eq!(
            PluginHost.zadd("z", "m", 1.0),
            Err(api::HostError::Database)
        );
        assert_eq!(PluginHost.zrem("z", "m"), Err(api::HostError::Database));
        assert_eq!(
            PluginHost.zrange_by_score("z", 0.0, 1.0),
            Err(api::HostError::Database)
        );
        assert_eq!(PluginHost.zcard("z"), Err(api::HostError::Database));
        assert_eq!(
            PluginHost.zincr_by("z", "m", 1.0),
            Err(api::HostError::Database)
        );
        assert_eq!(PluginHost.zrange("z", 0, -1), Err(api::HostError::Database));
        assert_eq!(
            PluginHost.zrevrange("z", 0, -1),
            Err(api::HostError::Database)
        );
        assert_eq!(PluginHost.zscore("z", "m"), Err(api::HostError::Database));
        assert_eq!(
            PluginHost.zrem_range_by_score("z", 0.0, 1.0),
            Err(api::HostError::Database)
        );
        assert_eq!(PluginHost.set_nx("a", "1"), Err(api::HostError::Database));
        assert_eq!(PluginHost.mget(&["a"]), Err(api::HostError::Database));
        assert_eq!(PluginHost.incr_by("a", 1), Err(api::HostError::Database));
        assert_eq!(
            PluginHost.sismember("s", "x"),
            Err(api::HostError::Database)
        );
        assert_eq!(
            PluginHost.hincr_by("h", "f", 1),
            Err(api::HostError::Database)
        );
        assert_eq!(PluginHost.lpush("l", "x"), Err(api::HostError::Database));
        assert_eq!(PluginHost.rpush("l", "x"), Err(api::HostError::Database));
        assert_eq!(PluginHost.lrange("l", 0, -1), Err(api::HostError::Database));
        assert_eq!(
            PluginHost.lrange_many(&["l"], 0, -1),
            Err(api::HostError::Database)
        );
        assert_eq!(PluginHost.lindex("l", 0), Err(api::HostError::Database));
        assert_eq!(PluginHost.llen("l"), Err(api::HostError::Database));
        assert_eq!(PluginHost.ltrim("l", 0, 1), Err(api::HostError::Database));
    }

    #[test]
    #[serial]
    fn a_plugin_reads_the_permission_level_of_a_player() {
        let players = MemoryPlayers::default()
            .with_client(1, CLIENT_ACTIVE, r"\name\owner", 11)
            .with_client(2, CLIENT_ACTIVE, r"\name\admin", 12)
            .with_client(3, CLIENT_ACTIVE, r"\name\guest", 13)
            .with_client(4, CLIENT_FREE, "", 0);
        let _players = composition::replace_players(players);
        let _levels = composition::replace_permission_levels(
            MemoryPermissionLevels::default()
                .with_owner(11)
                .with_level(12, 3),
        );

        assert_eq!(
            [1, 2, 3, 4, 5].map(|id| PluginHost.permission(api::ClientId::new(id))),
            [Some(api::OWNER_LEVEL), Some(3), Some(0), None, None]
        );
    }

    #[test]
    #[serial]
    fn without_an_engine_there_are_no_players() {
        let _reset = composition::replace_players(MemoryPlayers::default());

        assert_eq!(PluginHost.players(), []);
    }

    fn view_of_a_player() -> PlayerStateView {
        PlayerStateView {
            condition: PlayerCondition::ALIVE | PlayerCondition::FROZEN,
            position: (1.5, -2.5, 3.0),
            velocity: (0.5, 0.0, -9.75),
            health: 80,
            armor: 25,
            weapon: Some(Weapon::RocketLauncher),
            weapons: [0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
            ammo: [0, 0, 0, 0, 25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            powerups: [30_000, 0, 5_000, 0, 0, 1_000],
            holdable: 27,
            flight_fuel: 16_000,
            flight_max_fuel: 16_000,
            flight_thrust: 800,
            flight_refuel: 200,
        }
    }

    #[test]
    #[serial]
    fn a_plugin_sees_how_a_player_is_doing() {
        let players = MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(1, CLIENT_ACTIVE, r"\name\bob", 11)
            .with_entity(1, "bob", 1, 2)
            .with_state(1, view_of_a_player())
            .with_stats(
                1,
                PlayerStatsView {
                    score: 12,
                    kills: 7,
                    deaths: 3,
                    damage_dealt: 900,
                    damage_taken: 400,
                    time_on_team: 61_000,
                    ping: 33,
                },
            );
        let _reset = composition::replace_players(players);
        let mut expected = api::PlayerState::new();
        expected.frozen = true;
        expected.health = 80;
        expected.armor = 25;
        expected.weapon = Some(api::Weapon::RocketLauncher);
        expected.privilege = api::PrivilegeLevel::Admin;
        expected.position = [1.5, -2.5, 3.0];
        expected.velocity = [0.5, 0.0, -9.75];
        expected.score = 12;
        expected.kills = 7;
        expected.deaths = 3;
        expected.damage_dealt = 900;
        expected.damage_taken = 400;
        expected.time_on_team = 61_000;
        expected.ping = 33;
        expected.weapons[4] = true;
        expected.weapons[6] = true;
        expected.ammo[4] = 25;
        expected.powerups = api::Powerups::from_array([30_000, 0, 5_000, 0, 0, 1_000]);
        expected.holdable = Some(api::Holdable::Teleporter);
        expected.flight = api::Flight::from_array([16_000, 16_000, 800, 200]);

        assert_eq!(
            PluginHost.player_state(api::ClientId::new(1)),
            Some(expected)
        );
    }

    #[test]
    #[serial]
    fn a_player_without_stats_has_zeros_for_the_score() {
        let players = MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(2, CLIENT_ACTIVE, r"\name\eve", 22)
            .with_state(2, view_of_a_player());
        let _reset = composition::replace_players(players);

        let state = PluginHost
            .player_state(api::ClientId::new(2))
            .expect("a player");

        assert_eq!((state.health, state.score, state.ping), (80, 0, 0));
    }

    #[test]
    #[serial]
    fn a_free_slot_and_a_slot_without_a_player_have_no_state() {
        let players = MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(1, CLIENT_FREE, "", 0)
            .with_state(1, view_of_a_player())
            .with_client(3, CLIENT_ACTIVE, r"\name\eve", 33);
        let _reset = composition::replace_players(players);

        assert_eq!(PluginHost.player_state(api::ClientId::new(1)), None);
        assert_eq!(PluginHost.player_state(api::ClientId::new(3)), None);
        assert_eq!(PluginHost.player_state(api::ClientId::new(9)), None);
    }

    #[test]
    #[serial]
    fn a_plugin_sees_the_game_that_runs() {
        let serverinfo = r"\mapname\campgrounds\g_factory\ca\g_gameState\COUNT_DOWN\timelimit\15\sv_maxclients\16";
        let _configstrings = composition::replace_configstrings(
            MemoryConfigstrings::default()
                .with(0, serverinfo)
                .with(6, "2")
                .with(7, "5"),
        );
        let _level = composition::replace_level(MemoryLevel::running().with_round_state(4));
        let mut game = api::GameInfo::new("campgrounds", "ca");
        game.state = Some(api::GameState::Countdown);
        game.round_state = Some(api::RoundState::RoundOver);
        game.red_score = 2;
        game.blue_score = 5;
        game.timelimit = 15;
        game.maxclients = 16;

        assert_eq!(PluginHost.game(), Some(game));
    }

    #[test]
    #[serial]
    fn a_plugin_sees_the_votes_of_the_vote_that_runs() {
        let _configstrings = composition::replace_configstrings(
            MemoryConfigstrings::default().with(10, "4").with(11, "1"),
        );
        let _level = composition::replace_level(MemoryLevel::running().with_vote_time(100));

        assert_eq!(PluginHost.vote(), Some(api::VoteCount::new(4, 1)));
    }

    #[test]
    #[serial]
    fn without_a_vote_a_plugin_sees_no_votes() {
        let _configstrings = composition::replace_configstrings(
            MemoryConfigstrings::default().with(10, "4").with(11, "1"),
        );
        let _level = composition::replace_level(MemoryLevel::running());

        assert_eq!(PluginHost.vote(), None);
    }

    #[test]
    #[serial]
    fn a_plugin_ends_the_vote_for_everybody_who_plays() {
        let _level = composition::replace_level(MemoryLevel::running().with_vote_time(100));
        let _players = composition::replace_players(
            MemoryPlayers::default()
                .with_max_clients(3)
                .with_client(0, CLIENT_ACTIVE, "", 1)
                .with_client(1, CLIENT_FREE, "", 2)
                .with_client(2, CLIENT_ACTIVE, "", 3),
        );
        let control = MemoryPlayerControl::default()
            .with_player(0)
            .with_player(1)
            .with_player(2);
        let _control = composition::replace_player_control(control.clone());

        assert_eq!(PluginHost.force_vote(true), Ok(true));
        assert_eq!(
            control.applied(),
            vec![(0, PlayerChange::Vote(true)), (2, PlayerChange::Vote(true))]
        );
    }

    #[test]
    #[serial]
    fn a_plugin_cannot_end_a_vote_that_does_not_run_and_a_server_without_clients() {
        let _level = composition::replace_level(MemoryLevel::running());
        assert_eq!(PluginHost.force_vote(true), Ok(false));

        let _level = composition::replace_level(MemoryLevel::running().with_vote_time(100));
        let _players = composition::replace_players(MemoryPlayers::default());
        assert_eq!(
            PluginHost.force_vote(true),
            Err(api::HostError::EngineUnavailable)
        );
    }

    #[test]
    #[serial]
    fn while_the_map_loads_there_is_no_game() {
        let _configstrings = composition::replace_configstrings(MemoryConfigstrings::default());
        let _level = composition::replace_level(MemoryLevel::default());

        assert_eq!(PluginHost.game(), None);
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
    fn a_command_keeps_its_channel_and_the_plugin_answers_in_it_later() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let kept = Arc::new(parking_lot::Mutex::new(None));
        let handler: Arc<dyn api::CommandHandler> = {
            let kept = Arc::clone(&kept);
            Arc::new(move |context: &api::CommandContext<'_>| {
                *kept.lock() = context.keep_reply();
                api::CommandOutcome::Done
            })
        };
        PluginHost
            .register_command(api::CommandSpec::new(["later"]), handler)
            .expect("the command should be registered");
        let entries = composition::commands().all();
        let replies = RefCell::new(Vec::new());
        let reply = |message: &str| replies.borrow_mut().push(message.to_owned());
        let sent = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let keep = || -> LaterReply {
            let sent = Arc::clone(&sent);
            Arc::new(move |message: &str| sent.lock().push(message.to_owned()))
        };
        let context = CommandContext::new(
            Caller {
                client_id: 3,
                steam_id: 7,
            },
            ChannelKind::Chat,
            vec!["!later"],
            &reply,
        )
        .with_keeper(Some(&keep));

        assert_eq!(entries[0].handler.run(&context), CommandOutcome::Done);

        let id = kept
            .lock()
            .expect("the command should have kept the channel");
        assert_eq!(PluginHost.reply_to(id, "one"), Ok(()));
        assert_eq!(PluginHost.reply_to(id, "two"), Ok(()));
        assert!(PluginHost.drop_reply(id));
        assert!(!PluginHost.drop_reply(id));
        assert_eq!(
            PluginHost.reply_to(id, "three"),
            Err(api::HostError::NoSuchReply)
        );
        assert_eq!(*sent.lock(), ["one", "two"]);
        assert_eq!(*replies.borrow(), Vec::<String>::new());
    }

    #[test]
    #[serial]
    fn a_command_without_a_keeper_cannot_keep_its_channel() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let kept = Arc::new(parking_lot::Mutex::new(Some(api::ReplyId::new(99))));
        let handler: Arc<dyn api::CommandHandler> = {
            let kept = Arc::clone(&kept);
            Arc::new(move |context: &api::CommandContext<'_>| {
                *kept.lock() = context.keep_reply();
                api::CommandOutcome::Done
            })
        };
        PluginHost
            .register_command(api::CommandSpec::new(["later"]), handler)
            .expect("the command should be registered");
        let entries = composition::commands().all();
        let reply = |_: &str| ();
        let context = CommandContext::new(
            Caller {
                client_id: 3,
                steam_id: 7,
            },
            ChannelKind::Chat,
            vec!["!later"],
            &reply,
        );

        assert_eq!(entries[0].handler.run(&context), CommandOutcome::Done);

        assert_eq!(*kept.lock(), None);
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

        assert!(queue.add(Arc::clone(&first), None).is_none());
        assert!(queue.add(Arc::clone(&second), None).is_none());
        let started = queue.start();

        assert_eq!(started.len(), 2);
        assert!(Arc::ptr_eq(&started[0].plugin, &first));
        assert!(Arc::ptr_eq(&started[1].plugin, &second));
        assert!(queue.start().is_empty());
        assert!(queue.add(Arc::clone(&first), None).is_some());
    }

    #[test]
    fn a_plugin_of_an_entry_leaves_the_queue_with_its_entry() {
        let mut queue = Queue::Waiting(Vec::new());
        let named: Arc<dyn api::Plugin> = Arc::new(Recorder::default());
        let other: Arc<dyn api::Plugin> = Arc::new(Recorder::default());

        assert!(
            queue
                .add(Arc::clone(&named), Some(Arc::from("sample")))
                .is_none()
        );
        assert!(queue.add(Arc::clone(&other), None).is_none());

        assert!(!queue.remove("elsewhere"));
        assert!(queue.remove("sample"));
        assert!(!queue.remove("sample"));
        let started = queue.start();
        assert_eq!(started.len(), 1);
        assert!(Arc::ptr_eq(&started[0].plugin, &other));
        assert!(!queue.remove("sample"));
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

    /// Registers a command in `init` and another one at the first frame.
    #[derive(Default)]
    struct Registering {
        frames: Mutex<usize>,
    }

    fn quiet_command() -> Arc<dyn api::CommandHandler> {
        Arc::new(|_: &api::CommandContext<'_>| -> api::CommandOutcome { api::CommandOutcome::Done })
    }

    impl api::Plugin for Registering {
        fn name(&self) -> &str {
            "registering"
        }

        fn init(&self, host: &dyn Host) {
            host.register_command(api::CommandSpec::new(["first"]), quiet_command())
                .expect("the first command should be registered");
        }

        fn frame(&self, host: &dyn Host) {
            let mut frames = self.frames.lock();
            *frames += 1;
            if *frames == 1 {
                host.register_command(api::CommandSpec::new(["second"]), quiet_command())
                    .expect("the second command should be registered");
            }
        }
    }

    #[test]
    #[serial]
    fn stopping_a_plugin_takes_back_its_commands_and_its_events() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let queue = Mutex::new(Queue::Started);
        let owner = ownership::begin("stop_sample").expect("the plugin should begin");

        let subscription = register_owned_in(
            &queue,
            Arc::new(Registering::default()) as Arc<dyn api::Plugin>,
            Some(owner),
        )
        .expect("the plugin should start at once");
        assert_eq!(composition::commands().all().len(), 1);

        assert!(stop_in(&queue, "stop_sample"));

        assert!(composition::commands().all().is_empty());
        assert!(!composition::unsubscribe_events(subscription));
        assert!(!stop_in(&queue, "stop_sample"));
    }

    #[test]
    #[serial]
    fn a_command_that_a_plugin_registers_later_is_taken_back_too() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let queue = Mutex::new(Queue::Started);
        let owner = ownership::begin("stop_late").expect("the plugin should begin");
        let plugin = Arc::new(Registering::default());
        let subscription = register_owned_in(
            &queue,
            Arc::clone(&plugin) as Arc<dyn api::Plugin>,
            Some(Arc::clone(&owner)),
        )
        .expect("the plugin should start at once");

        PluginSubscriber::new(plugin as Arc<dyn api::Plugin>)
            .owned_by(Some(owner))
            .frame();
        assert_eq!(composition::commands().all().len(), 2);

        assert!(stop_in(&queue, "stop_late"));

        assert!(composition::commands().all().is_empty());
        composition::unsubscribe_events(subscription);
    }

    #[test]
    #[serial]
    fn a_plugin_that_is_stopped_before_the_server_starts_never_starts() {
        let queue = Mutex::new(Queue::Waiting(Vec::new()));
        let owner = ownership::begin("stop_waiting").expect("the plugin should begin");
        let recorder = Arc::new(Recorder::default());

        assert_eq!(
            register_owned_in(
                &queue,
                Arc::clone(&recorder) as Arc<dyn api::Plugin>,
                Some(owner)
            ),
            None
        );
        assert!(stop_in(&queue, "stop_waiting"));

        assert!(start_all(&queue).is_empty());
        assert_eq!(recorder.seen(), Vec::<String>::new());
    }

    #[test]
    #[serial]
    fn a_plugin_without_an_entry_keeps_its_commands_when_another_one_stops() {
        let _reset = composition::replace_commands(CommandRegistry::default());
        let queue = Mutex::new(Queue::Started);
        let own = ownership::begin("stop_other").expect("the plugin should begin");
        let kept = register_in(
            &queue,
            Arc::new(Registering::default()) as Arc<dyn api::Plugin>,
        )
        .expect("the plugin should start at once");

        assert!(stop_in(&queue, "stop_other"));
        drop(own);

        assert_eq!(composition::commands().all().len(), 1);
        assert!(composition::unsubscribe_events(kept));
    }
}

#[cfg(test)]
mod more_events_tests {
    use alloc::borrow::Cow;
    use alloc::sync::Arc;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;
    use shinqlx_plugin_api as api;
    use shinqlx_plugin_api::Host;

    use super::{PluginSubscriber, text_after};
    use crate::domain::game_events::GameEvents;

    #[derive(Default)]
    struct Watcher {
        seen: Mutex<Vec<String>>,
        panics_in_console: bool,
    }

    impl Watcher {
        fn note(&self, line: String) {
            self.seen.lock().push(line);
        }

        fn seen(&self) -> Vec<String> {
            self.seen.lock().clone()
        }
    }

    fn reaction(text: &str) -> api::TextVerdict {
        match text {
            "swallow" => api::TextVerdict::Swallow,
            "replace" => api::TextVerdict::Replace("changed".to_owned()),
            _ => api::TextVerdict::Pass,
        }
    }

    impl api::Plugin for Watcher {
        fn name(&self) -> &str {
            "watcher"
        }

        fn frame(&self, _host: &dyn Host) {
            self.note("frame".to_owned());
        }

        fn client_loaded(&self, _host: &dyn Host, event: &api::ClientEvent) {
            self.note(format!("loaded {}", event.client_id));
        }

        fn client_spawn(&self, _host: &dyn Host, event: &api::ClientEvent) {
            self.note(format!("spawn {}", event.client_id));
        }

        fn kamikaze_use(&self, _host: &dyn Host, event: &api::ClientEvent) {
            self.note(format!("kamikaze_use {}", event.client_id));
        }

        fn kamikaze_explode(&self, _host: &dyn Host, event: &api::KamikazeExplodeEvent) {
            self.note(format!(
                "kamikaze_explode {} {}",
                event.client_id, event.on_demand
            ));
        }

        fn weapon_fired(&self, _host: &dyn Host, event: &api::WeaponFiredEvent) {
            self.note(format!("weapon {} {}", event.client_id, event.weapon));
        }

        fn command(&self, _host: &dyn Host, event: &api::CommandEvent<'_>) {
            self.note(format!(
                "command {} {} {}",
                event.caller, event.name, event.message
            ));
        }

        fn objective(&self, _host: &dyn Host, event: &api::ObjectiveEvent<'_>) {
            self.note(format!(
                "objective {} {} {}",
                event.client_id, event.kind, event.count
            ));
        }

        fn medal(&self, _host: &dyn Host, event: &api::MedalEvent<'_>) {
            self.note(format!(
                "medal {} {} {}",
                event.client_id, event.medal, event.total
            ));
        }

        fn flag_status(&self, _host: &dyn Host, event: &api::FlagStatusEvent) {
            self.note(format!(
                "flag {:?} {} {:?}",
                event.team, event.status, event.carrier
            ));
        }

        fn cvar_changed(&self, _host: &dyn Host, event: &api::CvarChangedEvent<'_>) {
            self.note(format!(
                "cvar {} {} {}",
                event.name, event.old_value, event.new_value
            ));
        }

        fn item_pickup(&self, _host: &dyn Host, event: &api::ItemEvent<'_>) {
            self.note(format!(
                "pickup {} {} {}",
                event.client_id, event.entity_id, event.classname
            ));
        }

        fn item_touch(&self, _host: &dyn Host, event: &api::ItemEvent<'_>) -> api::Verdict {
            self.note(format!("touch {}", event.classname));
            if event.classname.contains("armor") {
                api::Verdict::Block
            } else {
                api::Verdict::Allow
            }
        }

        fn map_change_attempt(
            &self,
            _host: &dyn Host,
            event: &api::MapChangeEvent<'_>,
        ) -> api::Verdict {
            self.note(format!("map {} {:?}", event.map, event.factory));
            if event.map == "blocked" {
                api::Verdict::Block
            } else {
                api::Verdict::Allow
            }
        }

        fn catalog_ready(&self, _host: &dyn Host) {
            self.note("catalog".to_owned());
        }

        fn client_command(
            &self,
            _host: &dyn Host,
            event: &api::ClientCommandEvent<'_>,
        ) -> api::TextVerdict {
            self.note(format!("client_command {}", event.client_id));
            reaction(event.command)
        }

        fn server_command(
            &self,
            _host: &dyn Host,
            event: &api::ServerCommandEvent<'_>,
        ) -> api::TextVerdict {
            self.note(format!("server_command {:?}", event.client_id));
            reaction(event.command)
        }

        fn console_print(
            &self,
            _host: &dyn Host,
            event: &api::ConsolePrintEvent<'_>,
        ) -> api::TextVerdict {
            assert!(!self.panics_in_console, "the plugin broke in the console");
            reaction(event.text)
        }

        fn set_configstring(
            &self,
            _host: &dyn Host,
            event: &api::ConfigstringEvent<'_>,
        ) -> api::TextVerdict {
            self.note(format!("configstring {}", event.index));
            reaction(event.value)
        }

        fn rcon(&self, _host: &dyn Host, event: &api::RconEvent<'_>) {
            self.note(format!("rcon {}", event.command));
        }
    }

    fn subscriber(watcher: &Arc<Watcher>) -> PluginSubscriber {
        PluginSubscriber::new(Arc::clone(watcher) as Arc<dyn api::Plugin>)
    }

    #[test]
    fn the_events_of_the_game_reach_a_plugin_with_what_they_hold() {
        let watcher = Arc::new(Watcher::default());
        let subscriber = subscriber(&watcher);

        subscriber.frame();
        subscriber.client_loaded(3);
        subscriber.client_spawn(3);
        subscriber.kamikaze_use(3);
        subscriber.kamikaze_explode(3, true);
        subscriber.weapon_fired(3, 7);
        subscriber.objective(3, "CAPTURE", 2);
        subscriber.command(3, "kills", "!kills now");
        subscriber.medal(3, "EXCELLENT", 5);
        subscriber.flag_status(2, 1, Some(3));
        subscriber.flag_status(1, 0, None);
        subscriber.cvar_changed("g_gravity", "800", "400");
        subscriber.item_pickup(3, 90, "item_health");
        subscriber.catalog_ready();
        subscriber.rcon("status");

        assert_eq!(
            watcher.seen(),
            [
                "frame",
                "loaded 3",
                "spawn 3",
                "kamikaze_use 3",
                "kamikaze_explode 3 true",
                "weapon 3 7",
                "objective 3 CAPTURE 2",
                "command 3 kills !kills now",
                "medal 3 EXCELLENT 5",
                "flag Blue 1 Some(ClientId(3))",
                "flag Red 0 None",
                "cvar g_gravity 800 400",
                "pickup 3 90 item_health",
                "catalog",
                "rcon status",
            ]
        );
    }

    #[test]
    fn a_plugin_can_stop_an_item_and_a_map_change() {
        let watcher = Arc::new(Watcher::default());
        let subscriber = subscriber(&watcher);

        assert!(!subscriber.item_touch(1, 5, "item_armor_body"));
        assert!(subscriber.item_touch(1, 6, "item_health"));
        assert!(!subscriber.map_change_attempt("blocked", None));
        assert!(subscriber.map_change_attempt("campgrounds", Some("ca")));
        assert_eq!(
            watcher.seen(),
            [
                "touch item_armor_body",
                "touch item_health",
                "map blocked None",
                "map campgrounds Some(\"ca\")",
            ]
        );
    }

    #[test]
    fn a_plugin_can_drop_or_replace_a_text() {
        let watcher = Arc::new(Watcher::default());
        let subscriber = subscriber(&watcher);

        assert_eq!(subscriber.client_command(2, "swallow"), None);
        assert_eq!(
            subscriber.client_command(2, "replace"),
            Some(Cow::Owned("changed".to_owned()))
        );
        assert_eq!(
            subscriber.client_command(2, "other"),
            Some(Cow::Borrowed("other"))
        );
        assert_eq!(subscriber.server_command(None, "swallow"), None);
        assert_eq!(
            subscriber.server_command(Some(2), "replace"),
            Some(Cow::Owned("changed".to_owned()))
        );
        assert_eq!(subscriber.console_print("swallow"), None);
        assert_eq!(
            subscriber.console_print("replace"),
            Some(Cow::Owned("changed".to_owned()))
        );
        assert_eq!(
            subscriber.set_configstring(660, "other"),
            Some(Cow::Borrowed("other"))
        );
        assert_eq!(
            watcher.seen(),
            [
                "client_command 2",
                "client_command 2",
                "client_command 2",
                "server_command None",
                "server_command Some(ClientId(2))",
                "configstring 660",
            ]
        );
    }

    #[test]
    fn an_unchanged_text_stays_borrowed() {
        let original = String::from("text");

        assert_eq!(
            text_after(api::TextVerdict::Pass, &original),
            Some(Cow::Borrowed("text"))
        );
    }

    #[test]
    fn a_panic_in_a_text_event_lets_the_text_go_on_and_stops_the_plugin() {
        let watcher = Arc::new(Watcher {
            panics_in_console: true,
            ..Watcher::default()
        });
        let subscriber = subscriber(&watcher);

        assert_eq!(
            subscriber.console_print("hello"),
            Some(Cow::Borrowed("hello"))
        );
        subscriber.frame();

        assert_eq!(watcher.seen(), Vec::<String>::new());
    }
}

#[cfg(test)]
mod derived_events_tests {
    use alloc::sync::Arc;

    use parking_lot::Mutex;
    use pretty_assertions::assert_eq;
    use serial_test::serial;
    use shinqlx_plugin_api as api;
    use shinqlx_plugin_api::Host;

    use super::PluginSubscriber;
    use crate::composition;
    use crate::domain::game_events::{GameEvents, Team, TeamChoice, UserinfoDecision, VoteResult};
    use crate::domain::player_death::StatsPlayer;
    use crate::domain::players::CLIENT_ACTIVE;
    use crate::domain::players::memory::MemoryPlayers;
    use crate::domain::stats_events::{GameEnd, GameStart, RoundEnd, TeamSwitch};

    #[derive(Default)]
    struct Observer {
        seen: Mutex<Vec<String>>,
        blocks: bool,
        rewrites: bool,
        panics: bool,
    }

    impl Observer {
        fn note(&self, line: String) {
            assert!(!self.panics, "the plugin broke");
            self.seen.lock().push(line);
        }

        fn seen(&self) -> Vec<String> {
            self.seen.lock().clone()
        }

        fn verdict(&self) -> api::Verdict {
            if self.blocks {
                api::Verdict::Block
            } else {
                api::Verdict::Allow
            }
        }
    }

    impl api::Plugin for Observer {
        fn name(&self) -> &str {
            "observer"
        }

        fn vote_called(&self, _host: &dyn Host, event: &api::VoteCalledEvent<'_>) -> api::Verdict {
            self.note(format!(
                "vote_called {} {} {}",
                event.caller, event.vote, event.args
            ));
            self.verdict()
        }

        fn vote(&self, _host: &dyn Host, event: &api::VoteEvent) -> api::Verdict {
            self.note(format!("vote {} {}", event.client_id, event.yes));
            self.verdict()
        }

        fn team_switch_attempt(
            &self,
            _host: &dyn Host,
            event: &api::TeamSwitchAttemptEvent,
        ) -> api::Verdict {
            self.note(format!(
                "team_switch_attempt {} {:?} {:?}",
                event.client_id, event.current, event.target
            ));
            self.verdict()
        }

        fn userinfo(&self, _host: &dyn Host, event: &api::UserinfoEvent<'_>) -> api::TextVerdict {
            self.note(format!("userinfo {} {}", event.client_id, event.changed));
            if self.blocks {
                api::TextVerdict::Swallow
            } else if self.rewrites {
                api::TextVerdict::Replace(r"\name\^1Anna\skill\5".to_owned())
            } else {
                api::TextVerdict::Pass
            }
        }

        fn vote_started(&self, _host: &dyn Host, event: &api::VoteStartedEvent<'_>) {
            self.note(format!(
                "vote_started {:?} {} {}",
                event.caller, event.vote, event.args
            ));
        }

        fn vote_ended(&self, _host: &dyn Host, event: &api::VoteEndedEvent<'_>) {
            self.note(format!(
                "vote_ended {} {:?} {}:{} {}",
                event.vote, event.args, event.yes_votes, event.no_votes, event.passed
            ));
        }

        fn game_countdown(&self, _host: &dyn Host) {
            self.note("game_countdown".to_owned());
        }

        fn round_countdown(&self, _host: &dyn Host, event: &api::RoundEvent) {
            self.note(format!("round_countdown {}", event.round));
        }

        fn round_start(&self, _host: &dyn Host, event: &api::RoundEvent) {
            self.note(format!("round_start {}", event.round));
        }

        fn map(&self, _host: &dyn Host, event: &api::MapEvent<'_>) {
            self.note(format!("map {} {}", event.map, event.factory));
        }

        fn game_start(&self, _host: &dyn Host, event: &api::GameStartEvent<'_>) {
            self.note(format!(
                "game_start {} {} {}",
                event.map, event.factory, event.json
            ));
        }

        fn round_end(&self, _host: &dyn Host, event: &api::RoundEndEvent<'_>) {
            self.note(format!(
                "round_end {} {:?} {}",
                event.round, event.team_won, event.json
            ));
        }

        fn game_end(&self, _host: &dyn Host, event: &api::GameEndEvent<'_>) {
            self.note(format!(
                "game_end {} {} {} {}",
                event.aborted, event.map, event.exit_message, event.json
            ));
        }

        fn team_switch(&self, _host: &dyn Host, event: &api::TeamSwitchEvent) {
            self.note(format!(
                "team_switch {} {:?} {:?}",
                event.client_id, event.old_team, event.new_team
            ));
        }

        fn stats(&self, _host: &dyn Host, event: &api::StatsEvent<'_>) {
            self.note(format!("stats {} {}", event.kind, event.json));
        }

        fn demo_finished(&self, _host: &dyn Host, event: &api::DemoFinishedEvent<'_>) {
            self.note(format!(
                "demo_finished {} {} {} {}",
                event.name, event.path, event.match_played, event.json
            ));
        }
    }

    fn subscriber(observer: &Arc<Observer>) -> PluginSubscriber {
        PluginSubscriber::new(Arc::clone(observer) as Arc<dyn api::Plugin>)
    }

    #[test]
    fn the_stats_events_reach_a_plugin_with_what_they_hold() {
        let observer = Arc::new(Observer::default());
        let subscriber = subscriber(&observer);

        subscriber.stats("PLAYER_MEDAL", r#"{"TYPE":"PLAYER_MEDAL"}"#);
        subscriber.game_start(&GameStart {
            map: "campgrounds".to_owned(),
            factory: "ca".to_owned(),
            json: "{}".to_owned(),
        });
        subscriber.round_end(&RoundEnd {
            round: 2,
            team_won: Some(Team::Red),
            json: "{}".to_owned(),
        });
        subscriber.round_end(&RoundEnd {
            round: 3,
            team_won: None,
            json: "{}".to_owned(),
        });
        subscriber.game_end(&GameEnd {
            aborted: true,
            map: "campgrounds".to_owned(),
            exit_message: "done".to_owned(),
            json: "{}".to_owned(),
        });

        assert_eq!(
            observer.seen(),
            [
                r#"stats PLAYER_MEDAL {"TYPE":"PLAYER_MEDAL"}"#,
                "game_start campgrounds ca {}",
                "round_end 2 Some(Red) {}",
                "round_end 3 None {}",
                "game_end true campgrounds done {}",
            ]
        );
    }

    #[cfg(feature = "demo-recording")]
    #[test]
    fn a_finished_recording_reaches_a_plugin_with_its_sidecar() {
        use ql_sqx::sidecar::Sidecar;

        use crate::demo_capture::catalog::RecordingInfo;

        let observer = Arc::new(Observer::default());
        let subscriber = subscriber(&observer);

        subscriber.demo_finished(&RecordingInfo {
            name: "ca-1".into(),
            path: "/nowhere/ca-1.dm_sqx".into(),
            size: 42,
            sidecar: Sidecar {
                map: "campgrounds".into(),
                match_played: true,
                ..Sidecar::default()
            },
        });

        let seen = observer.seen();
        let [line] = seen.as_slice() else {
            panic!("the plugin should have been told once, but was told {seen:?}");
        };
        let mut parts = line.splitn(5, ' ');
        assert_eq!(
            parts.by_ref().take(4).collect::<Vec<_>>(),
            ["demo_finished", "ca-1", "/nowhere/ca-1.dm_sqx", "true"]
        );
        let json: serde_json::Value =
            serde_json::from_str(parts.next().unwrap_or_default()).expect("the event holds JSON");
        assert_eq!(json["name"], "ca-1");
        assert_eq!(json["size"], 42);
        assert_eq!(json["sidecar"]["map"], "campgrounds");
    }

    #[test]
    #[serial]
    fn a_team_switch_names_the_slot_of_the_player_and_skips_a_player_who_is_gone() {
        let players = MemoryPlayers::default()
            .with_max_clients(4)
            .with_client(1, CLIENT_ACTIVE, r"\name\Alice", 76_561_198_000_000_001)
            .with_entity(1, "Alice", 1, 0);
        let _reset = composition::replace_players(players);
        let observer = Arc::new(Observer::default());
        let subscriber = subscriber(&observer);
        let switch = |name: &str, steam_id: Option<i64>| TeamSwitch {
            player: StatsPlayer {
                steam_id,
                name: name.to_owned(),
            },
            old_team: Team::Spectator,
            new_team: Team::Blue,
        };

        subscriber.team_switch(&switch("Alice", Some(76_561_198_000_000_001)));
        subscriber.team_switch(&switch("Carol", None));

        assert_eq!(observer.seen(), ["team_switch 1 Spectator Blue"]);
    }

    #[test]
    fn the_derived_events_reach_a_plugin_with_what_they_hold() {
        let observer = Arc::new(Observer::default());
        let subscriber = subscriber(&observer);

        assert!(subscriber.vote_called(3, "map", "campgrounds ca"));
        assert!(subscriber.vote(4, true));
        assert!(subscriber.team_switch_attempt(5, Team::Blue, TeamChoice::Team(Team::Spectator)));
        assert!(subscriber.team_switch_attempt(5, Team::Free, TeamChoice::Any));
        assert_eq!(
            subscriber.userinfo(
                6,
                &[("name".into(), "Anna".into()), ("rate".into(), "9".into())]
            ),
            UserinfoDecision::Keep
        );
        subscriber.vote_started(Some(3), "map", "campgrounds ca");
        subscriber.vote_started(None, "shuffle", "");
        subscriber.vote_ended(&VoteResult {
            vote: "shuffle".to_owned(),
            args: String::new(),
            yes_votes: 1,
            no_votes: 4,
            passed: false,
        });
        subscriber.game_countdown();
        subscriber.round_countdown(2);
        subscriber.round_start(2);
        subscriber.map("campgrounds", "ca");

        assert_eq!(
            observer.seen(),
            [
                "vote_called 3 map campgrounds ca",
                "vote 4 true",
                "team_switch_attempt 5 Blue Team(Spectator)",
                "team_switch_attempt 5 Free Any",
                "userinfo 6 \\name\\Anna\\rate\\9",
                "vote_started Some(ClientId(3)) map campgrounds ca",
                "vote_started None shuffle ",
                "vote_ended shuffle \"\" 1:4 false",
                "game_countdown",
                "round_countdown 2",
                "round_start 2",
                "map campgrounds ca",
            ]
        );
    }

    #[test]
    fn a_plugin_can_stop_a_vote_call_a_vote_a_team_switch_and_a_userinfo_change() {
        let observer = Arc::new(Observer {
            blocks: true,
            ..Observer::default()
        });
        let subscriber = subscriber(&observer);

        assert!(!subscriber.vote_called(3, "kick", "Anna"));
        assert!(!subscriber.vote(4, false));
        assert!(!subscriber.team_switch_attempt(5, Team::Red, TeamChoice::Any));
        assert_eq!(subscriber.userinfo(6, &[]), UserinfoDecision::Drop);
    }

    #[test]
    fn a_plugin_can_rewrite_a_userinfo_change() {
        let observer = Arc::new(Observer {
            rewrites: true,
            ..Observer::default()
        });
        let subscriber = subscriber(&observer);

        assert_eq!(
            subscriber.userinfo(6, &[("name".into(), "Anna".into())]),
            UserinfoDecision::Update(vec![
                ("name".to_owned(), "^1Anna".to_owned()),
                ("skill".to_owned(), "5".to_owned()),
            ])
        );
    }

    #[test]
    fn a_panic_in_a_derived_event_lets_it_go_on_and_stops_the_plugin() {
        let observer = Arc::new(Observer {
            panics: true,
            blocks: true,
            ..Observer::default()
        });
        let subscriber = subscriber(&observer);

        assert!(subscriber.vote_called(3, "map", ""));
        subscriber.round_start(1);
        assert!(subscriber.vote(4, true));

        assert_eq!(observer.seen(), Vec::<String>::new());
    }
}

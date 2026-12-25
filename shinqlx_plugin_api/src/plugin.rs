//! The events a plugin reacts to, and the plugin itself.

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
pub trait Plugin: Send + Sync {
    /// The name of the plugin, as it shows in the logs.
    fn name(&self) -> &str;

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
}

#[cfg(test)]
mod plugin_tests {
    use pretty_assertions::assert_eq;

    use super::{
        ChatEvent, ChatVerdict, ClientKind, ConnectEvent, ConnectVerdict, DamageEvent, DeathEvent,
        DeathKind, DisconnectEvent, GameStart, NewGameEvent, Plugin,
    };
    use crate::testing::MemoryHost;
    use crate::types::{ChatScope, ClientId, MeansOfDeath};

    struct Quiet;

    impl Plugin for Quiet {
        fn name(&self) -> &str {
            "quiet"
        }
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

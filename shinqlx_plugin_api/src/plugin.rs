//! The events a plugin reacts to, and the plugin itself.

use crate::host::Host;
use crate::types::{ChatScope, ClientId};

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
}

#[cfg(test)]
mod plugin_tests {
    use pretty_assertions::assert_eq;

    use super::{
        ChatEvent, ChatVerdict, ClientKind, ConnectEvent, ConnectVerdict, DisconnectEvent,
        GameStart, NewGameEvent, Plugin,
    };
    use crate::testing::MemoryHost;
    use crate::types::{ChatScope, ClientId};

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
}

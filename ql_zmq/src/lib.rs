//! What `ql_rcon`, `ql_stats` and `ql_deck` share to talk to the ZMQ interfaces of a server, including
//! what their rcon [consoles](console) know.

pub mod console;
pub mod quake_colors;
pub mod servers;
pub mod sockets;
pub mod stats_format;

use core::time::Duration;
use std::io::{IsTerminal, stdout};

use arzmq::context::Context;
use arzmq::prelude::{ContextBuilder, MonitorFlags, MonitorSocketEvent};
pub use arzmq::{ZmqError, ZmqResult};
use clap::ValueEnum;
use jiff::ZonedDateTime;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::error::SendError;
use tokio_util::sync::CancellationToken;

/// One poll per server frame at 40 frames per second keeps the output close to real time without a busy loop.
pub const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// When the output is colored; `ql_rcon` and `ql_stats` take the same values on the command line and in the server file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorChoice {
    /// Only when the output goes to a terminal and `NO_COLOR` is not set.
    Auto,
    /// Always, with ANSI escape sequences.
    Always,
    /// Never.
    Never,
}

impl ColorChoice {
    /// Whether the output is colored now.
    #[must_use]
    pub fn enabled(self) -> bool {
        match self {
            Self::Always => true,
            Self::Never => false,
            Self::Auto => stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
        }
    }

    /// How rendered stats lines are colored now.
    #[must_use]
    pub fn coloring(self) -> stats_format::Coloring {
        if self.enabled() {
            stats_format::Coloring::Colored
        } else {
            stats_format::Coloring::Plain
        }
    }

    /// The name of the choice in a server file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Always => "always",
            Self::Never => "never",
        }
    }
}

/// Whether a switch is on: `--x` (`on`) and `--no-x` (`off`) win over `file`, `off` wins when both are set, and
/// without any of them the file decides, off by default.
#[must_use]
pub const fn switch(on: bool, off: bool, file: Option<bool>) -> bool {
    !off && (on || matches!(file, Some(true)))
}

/// Whether the local time of day is put before a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timestamp {
    /// The time comes first.
    Shown,
    /// The line stays as it is.
    Hidden,
}

impl From<bool> for Timestamp {
    fn from(shown: bool) -> Self {
        if shown { Self::Shown } else { Self::Hidden }
    }
}

/// `line` with the local time of day in front of it, or `line` itself when the timestamp is hidden.
#[must_use]
pub fn with_timestamp(line: String, timestamp: Timestamp) -> String {
    match timestamp {
        Timestamp::Shown => format!("{} {line}", ZonedDateTime::now().strftime("%H:%M:%S")),
        Timestamp::Hidden => line,
    }
}

/// A context for one monitored socket that never blocks on shutdown.
pub fn context(io_threads: i32) -> ZmqResult<Context> {
    ContextBuilder::default()
        .blocky(false)
        .max_sockets(10)
        .io_threads(io_threads)
        .build()
}

/// The events of a connection that are worth a message; `connected` adds the first connect of the socket.
#[must_use]
pub fn monitor_flags(connected: bool) -> MonitorFlags {
    let flags = MonitorFlags::HandshakeSucceeded
        | MonitorFlags::HandshakeFailedAuth
        | MonitorFlags::HandshakeFailedProtocol
        | MonitorFlags::HandshakeFailedNoDetail
        | MonitorFlags::MonitorStopped
        | MonitorFlags::Disconnected
        | MonitorFlags::Closed;
    if connected {
        flags | MonitorFlags::Connected
    } else {
        flags
    }
}

/// What happened to the connection to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEvent {
    /// The socket connected, the handshake is still to come.
    Connected,
    /// The server accepted the handshake.
    HandshakeSucceeded,
    /// The handshake failed or the monitor stopped, the connection is not usable.
    Failed(String),
    /// The connection was closed and has to be opened again.
    Lost,
    /// Progress of the connection that needs no message.
    Ignored,
    /// An event that the console does not expect.
    Other(String),
}

impl From<MonitorSocketEvent> for LinkEvent {
    fn from(event: MonitorSocketEvent) -> Self {
        match event {
            MonitorSocketEvent::Connected => Self::Connected,
            MonitorSocketEvent::HandshakeSucceeded => Self::HandshakeSucceeded,
            MonitorSocketEvent::HandshakeFailedAuth(_)
            | MonitorSocketEvent::HandshakeFailedProtocol(_)
            | MonitorSocketEvent::HandshakeFailedNoDetail(_)
            | MonitorSocketEvent::MonitorStopped => Self::Failed(format!("{event:?}")),
            MonitorSocketEvent::Disconnected | MonitorSocketEvent::Closed => Self::Lost,
            MonitorSocketEvent::ConnectDelayed | MonitorSocketEvent::ConnectRetried(_) => {
                Self::Ignored
            }
            event => Self::Other(format!("{event:?}")),
        }
    }
}

/// A connection that can be opened again after it was lost.
pub trait Reconnect {
    /// Connects to the endpoint once more.
    fn connect(&self, endpoint: &str) -> ZmqResult<()>;
}

/// The messages about the connection, which tell the first loss of a connection only once until it was up again.
#[derive(Debug, Clone, Copy)]
pub struct LinkState {
    announce_next_loss: bool,
}

impl Default for LinkState {
    fn default() -> Self {
        Self {
            announce_next_loss: true,
        }
    }
}

impl LinkState {
    /// Reports the event to `sender`, reconnects a lost connection and cancels `running` when it failed.
    ///
    /// Returns whether the event was a successful handshake, which the caller may answer with its own requests.
    /// Fails if nobody takes the messages any more.
    pub fn handle<L: Reconnect>(
        &mut self,
        event: LinkEvent,
        link: &L,
        sender: &UnboundedSender<String>,
        endpoint: &str,
        running: &CancellationToken,
    ) -> Result<bool, SendError<String>> {
        match event {
            LinkEvent::Connected => {
                if core::mem::take(&mut self.announce_next_loss) {
                    sender.send("ZMQ registering with the server.".to_string())?;
                }
            }

            LinkEvent::HandshakeSucceeded => {
                self.announce_next_loss = true;
                sender.send(format!("ZMQ connected to {endpoint}."))?;
                return Ok(true);
            }

            LinkEvent::Failed(description) => {
                sender.send(format!("ZMQ socket error: {description}"))?;
                running.cancel();
            }

            LinkEvent::Lost => {
                if core::mem::take(&mut self.announce_next_loss) {
                    sender.send("Reconnecting ZMQ...".to_string())?;
                }
                if let Err(e) = link.connect(endpoint) {
                    sender.send(format!("error reconnecting: {e}."))?;
                }
            }

            LinkEvent::Ignored => (),

            LinkEvent::Other(description) => {
                sender.send(format!("ZMQ socket error: {description}"))?;
            }
        }

        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use clap::ValueEnum;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
    use tokio_util::sync::CancellationToken;

    use super::{
        ColorChoice, LinkEvent, LinkState, MonitorSocketEvent, Reconnect, Timestamp, ZmqError,
        ZmqResult, switch, with_timestamp,
    };

    #[test]
    fn color_can_be_forced() {
        assert!(ColorChoice::Always.enabled());
        assert!(!ColorChoice::Never.enabled());
        assert_eq!(
            ColorChoice::Always.coloring(),
            super::stats_format::Coloring::Colored
        );
        assert_eq!(
            ColorChoice::Never.coloring(),
            super::stats_format::Coloring::Plain
        );
    }

    #[test]
    fn the_color_names_are_read_and_written_the_same_way() {
        for choice in [ColorChoice::Auto, ColorChoice::Always, ColorChoice::Never] {
            assert_eq!(ColorChoice::from_str(choice.name(), true), Ok(choice));
        }
        assert_eq!(
            ColorChoice::from_str("ALWAYS", true),
            Ok(ColorChoice::Always)
        );
        assert!(ColorChoice::from_str("always-ansi", true).is_err());
    }

    #[test]
    fn a_switch_is_decided_by_the_options_before_the_file() {
        assert!(!switch(false, false, None));
        assert!(!switch(false, false, Some(false)));
        assert!(switch(false, false, Some(true)));
        assert!(switch(true, false, Some(false)));
        assert!(!switch(false, true, Some(true)));
        assert!(!switch(true, true, None));
    }

    #[test]
    fn with_timestamp_puts_the_time_before_the_line() {
        let stamped = with_timestamp("line".to_string(), Timestamp::Shown);

        assert!(stamped.ends_with(" line"));
        assert_eq!(stamped.len(), "00:00:00 line".len());
        assert_eq!(
            with_timestamp("line".to_string(), Timestamp::Hidden),
            "line"
        );
    }

    #[derive(Default)]
    struct FakeLink {
        connected: Mutex<Vec<String>>,
        failing: bool,
    }

    impl Reconnect for FakeLink {
        fn connect(&self, endpoint: &str) -> ZmqResult<()> {
            self.connected
                .lock()
                .expect("the endpoints are not poisoned")
                .push(endpoint.to_string());
            if self.failing {
                return Err(ZmqError::ConnectionRefused);
            }
            Ok(())
        }
    }

    fn drained(receiver: &mut UnboundedReceiver<String>) -> Vec<String> {
        let mut lines = Vec::new();
        while let Ok(line) = receiver.try_recv() {
            lines.push(line);
        }
        lines
    }

    fn handle_all(
        events: impl IntoIterator<Item = LinkEvent>,
        link: &FakeLink,
        running: &CancellationToken,
    ) -> (Vec<String>, Vec<bool>) {
        let (sender, mut receiver) = unbounded_channel();
        let mut state = LinkState::default();
        let handshakes = events
            .into_iter()
            .map(|event| {
                state
                    .handle(event, link, &sender, "tcp://127.0.0.1:27961", running)
                    .expect("the event can be handled")
            })
            .collect();

        (drained(&mut receiver), handshakes)
    }

    #[test]
    fn a_handshake_is_reported_to_the_caller() {
        let running = CancellationToken::new();

        let (lines, handshakes) = handle_all(
            [LinkEvent::HandshakeSucceeded, LinkEvent::Ignored],
            &FakeLink::default(),
            &running,
        );

        assert_eq!(lines, ["ZMQ connected to tcp://127.0.0.1:27961."]);
        assert_eq!(handshakes, [true, false]);
        assert!(!running.is_cancelled());
    }

    #[test]
    fn the_first_connect_and_loss_are_announced_once_until_the_handshake_succeeded() {
        let link = FakeLink::default();

        let (lines, _) = handle_all(
            [
                LinkEvent::Connected,
                LinkEvent::Connected,
                LinkEvent::Lost,
                LinkEvent::Lost,
                LinkEvent::HandshakeSucceeded,
                LinkEvent::Lost,
            ],
            &link,
            &CancellationToken::new(),
        );

        assert_eq!(
            lines,
            [
                "ZMQ registering with the server.",
                "ZMQ connected to tcp://127.0.0.1:27961.",
                "Reconnecting ZMQ...",
            ]
        );
        assert_eq!(
            link.connected
                .lock()
                .expect("the endpoints are not poisoned")
                .len(),
            3
        );
    }

    #[test]
    fn a_failed_reconnect_is_reported() {
        let link = FakeLink {
            failing: true,
            ..FakeLink::default()
        };

        let (lines, _) = handle_all([LinkEvent::Lost], &link, &CancellationToken::new());

        assert_eq!(
            lines,
            [
                "Reconnecting ZMQ...",
                "error reconnecting: Connection refused."
            ]
        );
    }

    #[test]
    fn a_failed_handshake_stops_the_run() {
        let running = CancellationToken::new();

        let (lines, _) = handle_all(
            [LinkEvent::Failed("MonitorStopped".to_string())],
            &FakeLink::default(),
            &running,
        );

        assert_eq!(lines, ["ZMQ socket error: MonitorStopped"]);
        assert!(running.is_cancelled());
    }

    #[test]
    fn monitor_events_become_link_events() {
        assert!(matches!(
            LinkEvent::from(MonitorSocketEvent::Connected),
            LinkEvent::Connected
        ));
        assert!(matches!(
            LinkEvent::from(MonitorSocketEvent::Closed),
            LinkEvent::Lost
        ));
        assert!(matches!(
            LinkEvent::from(MonitorSocketEvent::ConnectDelayed),
            LinkEvent::Ignored
        ));
        assert!(matches!(
            LinkEvent::from(MonitorSocketEvent::MonitorStopped),
            LinkEvent::Failed(description) if description == "MonitorStopped"
        ));
        assert!(matches!(
            LinkEvent::from(MonitorSocketEvent::Accepted),
            LinkEvent::Other(description) if description == "Accepted"
        ));
    }

    #[test]
    fn ignored_events_say_nothing() {
        let running = CancellationToken::new();

        let (lines, _) = handle_all([LinkEvent::Ignored], &FakeLink::default(), &running);

        assert!(lines.is_empty());
    }

    #[test]
    fn other_events_are_reported_without_stopping() {
        let running = CancellationToken::new();

        let (lines, _) = handle_all(
            [LinkEvent::Other("Listening".to_string())],
            &FakeLink::default(),
            &running,
        );

        assert_eq!(lines, ["ZMQ socket error: Listening"]);
        assert!(!running.is_cancelled());
    }
}

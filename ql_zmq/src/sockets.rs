//! The monitored sockets of the rcon and the stats interface of a server.

use arzmq::{
    ZmqResult,
    prelude::{
        DealerBuilder, DealerSocket, Message, MonitorReceiver, MonitorSocket, Receiver, RecvFlags,
        SendFlags, Sender, Socket, SocketBuilder, SubscribeBuilder, SubscribeSocket,
    },
    security::SecurityMechanism,
};
use uuid::Uuid;

use crate::{LinkEvent, Reconnect, context, monitor_flags};

/// A reply of the rcon interface without line breaks and the marker Quake puts in front of some lines.
#[must_use]
pub fn trim_ql_msg(msg: &str) -> String {
    msg.replace("\n", "")
        .replace("\\n", "")
        .replace('\u{0019}', "")
}

/// The socket of the rcon interface together with the monitor of its connection. Nothing blocks.
pub struct MonitoredDealer {
    dealer: DealerSocket,
    monitor: MonitorSocket,
}

impl MonitoredDealer {
    /// A socket that is not configured yet.
    pub fn new() -> ZmqResult<Self> {
        let context = context(2)?;

        let dealer = Socket::from_context(&context)?;
        let monitor = dealer.monitor(monitor_flags(true))?;

        Ok(Self { dealer, monitor })
    }

    /// Sets the password, empty for a server without one, and the identity, empty for a random one. The
    /// socket registers with the server as soon as it is connected.
    pub fn configure(&self, password: &str, identity: &str) -> ZmqResult<()> {
        let identity_str = if identity.is_empty() {
            let identity = Uuid::new_v4();
            identity.to_string().replace("-", "")
        } else {
            identity.to_string()
        };

        let socket_builder = SocketBuilder::default()
            .immediate(true)
            .receive_timeout(0)
            .receive_highwater_mark(0)
            .send_timeout(0)
            .send_highwater_mark(0)
            .heartbeat_interval(600_000)
            .heartbeat_timeout(600_000);
        let socket_builder = if password.is_empty() {
            socket_builder
        } else {
            socket_builder
                .zap_domain("rcon")
                .security_mechanism(SecurityMechanism::Plain {
                    username: "rcon".into(),
                    password: password.into(),
                })
        };

        let dealer_config = DealerBuilder::default()
            .socket_builder(socket_builder)
            .routing_id(identity_str)
            .hello_message("register");

        dealer_config.apply(&self.dealer)?;

        Ok(())
    }

    /// Ends the connection.
    pub fn disconnect(&self) -> ZmqResult<()> {
        let last_endpoint = self.dealer.last_endpoint()?;
        self.dealer.disconnect(&last_endpoint)?;

        Ok(())
    }

    /// Sends a command, failing while there is no connection.
    pub fn send(&self, line: &str) -> ZmqResult<()> {
        self.dealer
            .send_msg(Message::from(line), SendFlags::DONT_WAIT)?;

        Ok(())
    }

    /// Sends a command; whether it left is not told.
    pub async fn send_async(&self, line: &str) {
        self.dealer
            .send_msg_async(Message::from(line), SendFlags::DONT_WAIT)
            .await;
    }

    /// A line of the server, if one is waiting.
    pub fn receive(&self) -> Option<String> {
        self.dealer
            .recv_msg(RecvFlags::DONT_WAIT)
            .ok()
            .map(|message| message.to_string())
    }

    /// A line of the server, if one is waiting.
    pub async fn receive_async(&self) -> Option<String> {
        self.dealer
            .recv_msg_async()
            .await
            .map(|message| message.to_string())
    }

    /// What happened to the connection, if something is waiting to be told.
    pub fn next_link_event(&self) -> Option<LinkEvent> {
        self.monitor.recv_monitor_event().ok().map(LinkEvent::from)
    }

    /// What happened to the connection, if something is waiting to be told.
    pub async fn next_link_event_async(&self) -> Option<LinkEvent> {
        self.monitor
            .recv_monitor_event_async()
            .await
            .map(LinkEvent::from)
    }
}

impl Reconnect for MonitoredDealer {
    fn connect(&self, endpoint: &str) -> ZmqResult<()> {
        self.dealer.connect(endpoint)?;

        Ok(())
    }
}

/// The socket of the stats interface together with the monitor of its connection. Nothing blocks.
pub struct MonitoredSubscriber {
    subscriber: SubscribeSocket,
    monitor: MonitorSocket,
}

impl MonitoredSubscriber {
    /// A socket that is not configured yet.
    pub fn new() -> ZmqResult<Self> {
        let context = context(1)?;

        let subscriber = Socket::from_context(&context)?;
        let monitor = subscriber.monitor(monitor_flags(false))?;

        Ok(Self {
            subscriber,
            monitor,
        })
    }

    /// Sets the password, empty for a server without one, and subscribes to all messages.
    pub fn configure(&self, password: &str) -> ZmqResult<()> {
        let socket_builder = SocketBuilder::default()
            .receive_timeout(0)
            .receive_highwater_mark(0)
            .send_timeout(0)
            .send_highwater_mark(0);
        let socket_builder = if password.is_empty() {
            socket_builder
        } else {
            socket_builder
                .zap_domain("stats")
                .security_mechanism(SecurityMechanism::Plain {
                    username: "stats".into(),
                    password: password.into(),
                })
        };

        let config = SubscribeBuilder::default()
            .socket_builder(socket_builder)
            .subscribe("");

        config.apply(&self.subscriber)?;

        Ok(())
    }

    /// Ends the connection.
    pub fn disconnect(&self) -> ZmqResult<()> {
        let last_endpoint = self.subscriber.last_endpoint()?;
        self.subscriber.disconnect(&last_endpoint)?;

        Ok(())
    }

    /// A message of the server, if one is waiting.
    pub fn receive(&self) -> Option<String> {
        self.subscriber
            .recv_msg(RecvFlags::DONT_WAIT)
            .ok()
            .map(|message| message.to_string())
    }

    /// A message of the server, if one is waiting.
    pub async fn receive_async(&self) -> Option<String> {
        self.subscriber
            .recv_msg_async()
            .await
            .map(|message| message.to_string())
    }

    /// What happened to the connection, if something is waiting to be told.
    pub fn next_link_event(&self) -> Option<LinkEvent> {
        self.monitor.recv_monitor_event().ok().map(LinkEvent::from)
    }

    /// What happened to the connection, if something is waiting to be told.
    pub async fn next_link_event_async(&self) -> Option<LinkEvent> {
        self.monitor
            .recv_monitor_event_async()
            .await
            .map(LinkEvent::from)
    }
}

impl Reconnect for MonitoredSubscriber {
    fn connect(&self, endpoint: &str) -> ZmqResult<()> {
        self.subscriber.connect(endpoint)?;

        Ok(())
    }
}

#[cfg(test)]
mod sockets_tests {
    use super::{MonitoredDealer, MonitoredSubscriber, trim_ql_msg};

    #[test]
    fn trim_ql_msg_removes_line_breaks_and_the_quake_marker() {
        assert_eq!(trim_ql_msg("a\nb"), "ab");
        assert_eq!(trim_ql_msg("a\\nb"), "ab");
        assert_eq!(trim_ql_msg("\u{19}hello"), "hello");
        assert_eq!(trim_ql_msg("unchanged"), "unchanged");
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn the_dealer_is_configured_with_and_without_password_and_identity() {
        for (password, identity) in [("", ""), ("secret", ""), ("secret", "tester")] {
            let dealer = MonitoredDealer::new().expect("the sockets can be created");

            assert!(dealer.configure(password, identity).is_ok());
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "calls into libzmq, which Miri cannot do")]
    fn the_subscriber_is_configured_with_and_without_a_password() {
        for password in ["secret", ""] {
            let subscriber = MonitoredSubscriber::new().expect("a subscriber can be created");

            assert!(subscriber.configure(password).is_ok());
        }
    }
}

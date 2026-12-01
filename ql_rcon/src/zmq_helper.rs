use anyhow::Result;
use ql_zmq::{
    LinkEvent, LinkState, POLL_INTERVAL, Reconnect,
    console::{CompletionStore, Dialogue, Typed},
    sockets::MonitoredDealer,
};
use tokio::{
    select,
    sync::mpsc::{UnboundedReceiver, UnboundedSender},
    time::{MissedTickBehavior, interval},
};
use tokio_util::sync::CancellationToken;

use crate::{cmd_line::CommandLineOptions, line_editor::session_files};

/// What the console needs from the connection to the server, so that the loop does not depend on ZMQ.
trait Transport: Reconnect {
    async fn send(&self, line: &str);
    async fn receive(&self) -> Option<String>;
    async fn next_link_event(&self) -> Option<LinkEvent>;
}

impl Transport for MonitoredDealer {
    async fn send(&self, line: &str) {
        self.send_async(line).await;
    }

    async fn receive(&self) -> Option<String> {
        self.receive_async().await
    }

    async fn next_link_event(&self) -> Option<LinkEvent> {
        self.next_link_event_async().await
    }
}

/// Handles all link events that are waiting and asks for the completion lists after a handshake.
async fn check_link<T: Transport>(
    transport: &T,
    sender: &UnboundedSender<String>,
    endpoint: &str,
    dialogue: &mut Dialogue,
    link: &mut LinkState,
    running: &CancellationToken,
) -> Result<()> {
    while let Some(event) = transport.next_link_event().await {
        if link.handle(event, transport, sender, endpoint, running)? {
            for command in dialogue.handshake() {
                transport.send(command).await;
            }
        }
    }

    Ok(())
}

/// Sends what the user typed to the server, unless the console answers it itself.
async fn handle_user_line<T: Transport>(
    line: &str,
    dialogue: &mut Dialogue,
    transport: &T,
    sender: &UnboundedSender<String>,
) -> Result<()> {
    match dialogue.typed(line) {
        Typed::Send => transport.send(line).await,
        Typed::Answered(help) => {
            for text in help {
                sender.send((*text).to_string())?;
            }
        }
    }

    Ok(())
}

async fn run_console<T: Transport, S: CompletionStore>(
    transport: &T,
    store: &S,
    endpoint: &str,
    fetch_completions: bool,
    zmq_receiver: &mut UnboundedReceiver<String>,
    display_sender: &UnboundedSender<String>,
    running: &CancellationToken,
) -> Result<()> {
    let mut dialogue = Dialogue::new(fetch_completions);
    let mut link = LinkState::default();

    let mut poll = interval(POLL_INTERVAL);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);

    while !running.is_cancelled() && !zmq_receiver.is_closed() {
        select!(
            biased;

            () = running.cancelled() => break,

            Some(line) = zmq_receiver.recv() => {
                handle_user_line(&line, &mut dialogue, transport, display_sender).await?;
            },

            _ = poll.tick() => {
                while let Some(message) = transport.receive().await {
                    for line in dialogue.received(&message, store) {
                        display_sender.send(line)?;
                    }
                }

                for line in dialogue.expired(store) {
                    display_sender.send(line)?;
                }

                check_link(transport, display_sender, endpoint, &mut dialogue, &mut link, running).await?;
            }
        );
    }

    Ok(())
}

pub(crate) async fn run_zmq(
    args: CommandLineOptions,
    mut zmq_receiver: UnboundedReceiver<String>,
    display_sender: UnboundedSender<String>,
    running: &CancellationToken,
) -> Result<()> {
    display_sender.send(format!("ZMQ connecting to {}...", args.host))?;

    let monitored_dealer = MonitoredDealer::new()?;
    monitored_dealer.configure(&args.password, &args.identity)?;
    monitored_dealer.connect(&args.host)?;

    let result = run_console(
        &monitored_dealer,
        &session_files(&args),
        &args.host,
        args.fetch_completions,
        &mut zmq_receiver,
        &display_sender,
        running,
    )
    .await;

    drop(zmq_receiver);

    monitored_dealer.disconnect()?;

    drop(display_sender);

    result
}

#[cfg(test)]
mod zmq_helper_tests {
    use alloc::collections::VecDeque;
    use core::time::Duration;
    use std::{
        io,
        path::PathBuf,
        sync::{Mutex, MutexGuard},
    };

    use arzmq::prelude::{ContextBuilder, RouterSocket, Socket};
    use ql_zmq::{
        ColorChoice, ZmqResult,
        console::{CompletionStore, Dialogue, Fetched, Learned},
    };
    use tokio::{
        sync::mpsc::{UnboundedReceiver, unbounded_channel},
        time::{sleep, timeout},
    };
    use tokio_util::sync::CancellationToken;

    use super::{
        CommandLineOptions, LinkEvent, LinkState, Reconnect, Transport, check_link,
        handle_user_line, run_console, run_zmq,
    };

    fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().expect("the recorded values are not poisoned")
    }

    #[derive(Default)]
    struct FakeTransport {
        sent: Mutex<Vec<String>>,
        connected: Mutex<Vec<String>>,
        events: Mutex<VecDeque<LinkEvent>>,
        replies: Mutex<VecDeque<String>>,
    }

    impl Transport for FakeTransport {
        async fn send(&self, line: &str) {
            locked(&self.sent).push(line.to_string());
        }

        async fn receive(&self) -> Option<String> {
            locked(&self.replies).pop_front()
        }

        async fn next_link_event(&self) -> Option<LinkEvent> {
            locked(&self.events).pop_front()
        }
    }

    impl Reconnect for FakeTransport {
        fn connect(&self, endpoint: &str) -> ZmqResult<()> {
            locked(&self.connected).push(endpoint.to_string());
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeStore {
        remembered: Mutex<Vec<String>>,
        saved: Mutex<Vec<Fetched>>,
    }

    impl CompletionStore for FakeStore {
        fn remember(&self, learned: &Learned) -> io::Result<()> {
            locked(&self.remembered).push(format!("{learned:?}"));
            Ok(())
        }

        fn save_completions(&self, fetched: &Fetched) -> io::Result<PathBuf> {
            locked(&self.saved).push(Fetched {
                names: fetched.names.clone(),
                maps: fetched.maps.clone(),
                plugin_commands: fetched.plugin_commands.clone(),
                flags: fetched.flags.clone(),
            });
            Ok(PathBuf::from("completions.txt"))
        }
    }

    fn drained(receiver: &mut UnboundedReceiver<String>) -> Vec<String> {
        let mut lines = Vec::new();
        while let Ok(line) = receiver.try_recv() {
            lines.push(line);
        }
        lines
    }

    #[tokio::test(flavor = "current_thread")]
    async fn help_cvarflags_is_answered_without_the_server() {
        let transport = FakeTransport::default();
        let (display_sender, mut display_receiver) = unbounded_channel();

        handle_user_line(
            "help cvarflags",
            &mut Dialogue::new(false),
            &transport,
            &display_sender,
        )
        .await
        .expect("the line can be handled");

        assert!(locked(&transport.sent).is_empty());
        assert!(
            drained(&mut display_receiver)
                .iter()
                .any(|line| line.contains("R  read-only"))
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_first_handshake_requests_the_lists_and_later_ones_do_not() {
        let transport = FakeTransport::default();
        locked(&transport.events)
            .extend([LinkEvent::HandshakeSucceeded, LinkEvent::HandshakeSucceeded]);
        let (sender, mut receiver) = unbounded_channel();

        check_link(
            &transport,
            &sender,
            "tcp://127.0.0.1:27961",
            &mut Dialogue::new(true),
            &mut LinkState::default(),
            &CancellationToken::new(),
        )
        .await
        .expect("the events can be handled");

        assert_eq!(
            locked(&transport.sent).as_slice(),
            Dialogue::new(true).fetch()
        );
        assert_eq!(
            drained(&mut receiver),
            ["ZMQ connected to tcp://127.0.0.1:27961."; 2]
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_lost_connection_is_connected_again() {
        let transport = FakeTransport::default();
        locked(&transport.events).push_back(LinkEvent::Lost);
        let (sender, mut receiver) = unbounded_channel();

        check_link(
            &transport,
            &sender,
            "tcp://127.0.0.1:27961",
            &mut Dialogue::new(false),
            &mut LinkState::default(),
            &CancellationToken::new(),
        )
        .await
        .expect("the events can be handled");

        assert_eq!(drained(&mut receiver), ["Reconnecting ZMQ..."]);
        assert_eq!(locked(&transport.connected).len(), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_typed_line_goes_to_the_server() {
        let transport = FakeTransport::default();
        let (display_sender, mut display_receiver) = unbounded_channel();

        handle_user_line(
            "map campgrounds",
            &mut Dialogue::new(false),
            &transport,
            &display_sender,
        )
        .await
        .expect("the line can be handled");

        assert_eq!(locked(&transport.sent).as_slice(), ["map campgrounds"]);
        assert!(drained(&mut display_receiver).is_empty());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_console_sends_typed_lines_and_shows_the_replies_of_the_server() {
        let transport = FakeTransport::default();
        locked(&transport.replies)
            .push_back("\u{19}usage: dir <directory> [extension]\n".to_string());
        let store = FakeStore::default();
        let running = CancellationToken::new();
        let (zmq_sender, mut zmq_receiver) = unbounded_channel();
        let (display_sender, mut display_receiver) = unbounded_channel();
        zmq_sender
            .send("map campgrounds".to_string())
            .expect("the console is listening");

        let (result, ()) = tokio::join!(
            run_console(
                &transport,
                &store,
                "tcp://127.0.0.1:27961",
                false,
                &mut zmq_receiver,
                &display_sender,
                &running,
            ),
            async {
                sleep(Duration::from_millis(150)).await;
                running.cancel();
            }
        );

        result.expect("the console ends cleanly");
        assert_eq!(locked(&transport.sent).as_slice(), ["map campgrounds"]);
        assert_eq!(
            drained(&mut display_receiver),
            ["usage: dir <directory> [extension]"]
        );
        assert_eq!(locked(&store.remembered).len(), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    #[cfg_attr(miri, ignore = "ZeroMQ is C code, which Miri cannot call")]
    async fn run_zmq_stops_when_the_server_does_not_speak_the_configured_security() {
        let context = ContextBuilder::default()
            .build()
            .expect("a context can be created");
        let router: RouterSocket = Socket::from_context(&context).expect("a router can be created");
        router
            .bind("tcp://127.0.0.1:*")
            .expect("a free port can be bound");
        let endpoint = router.last_endpoint().expect("the endpoint is known");

        let (_zmq_sender, zmq_receiver) = unbounded_channel();
        let (display_sender, mut display_receiver) = unbounded_channel();
        let running = CancellationToken::new();
        let task = run_zmq(
            CommandLineOptions {
                host: endpoint.clone(),
                password: "secret".to_string(),
                identity: "tester".to_string(),
                color: ColorChoice::Never,
                fetch_completions: false,
                timestamp: false,
                profile: None,
            },
            zmq_receiver,
            display_sender,
            &running,
        );

        let result = timeout(Duration::from_secs(10), task).await;

        assert!(
            matches!(result, Ok(Ok(()))),
            "run_zmq did not end cleanly: {result:?}"
        );
        assert!(running.is_cancelled());
        let lines = drained(&mut display_receiver);
        assert_eq!(
            lines.first(),
            Some(&format!("ZMQ connecting to {endpoint}..."))
        );
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("ZMQ socket error")),
            "{lines:?}"
        );
    }
}

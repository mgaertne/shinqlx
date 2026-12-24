use anyhow::Result;
use ql_zmq::sockets::MonitoredSubscriber;
use ql_zmq::stats_format::Renderer;
use ql_zmq::{LinkState, POLL_INTERVAL, Reconnect};
use tokio::select;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::{self, MissedTickBehavior};
use tokio_util::sync::CancellationToken;

use crate::cmd_line::CommandLineOptions;

/// Prints the stats messages of the server until the session is cancelled or the connection gives up.
pub(crate) async fn run_zmq(
    args: CommandLineOptions,
    display_sender: UnboundedSender<String>,
    running: &CancellationToken,
) -> Result<()> {
    display_sender.send(format!("ZMQ connecting to {}...", args.host()))?;

    let monitored_subscriber = MonitoredSubscriber::new()?;
    monitored_subscriber.configure(args.password())?;

    monitored_subscriber.connect(args.host())?;

    let renderer = Renderer::new(
        args.effective_format(),
        &args.types,
        &args.exclude,
        args.color().coloring(),
    );
    let mut link = LinkState::default();
    let mut poll = time::interval(POLL_INTERVAL);
    poll.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        select! {
            biased;
            () = running.cancelled() => break,
            _ = poll.tick() => {}
        }

        while let Some(zmq_str) = monitored_subscriber.receive_async().await {
            if let Some(line) = renderer.render(&zmq_str) {
                display_sender.send(ql_zmq::with_timestamp(line, args.timestamp.into()))?;
            }
        }

        while let Some(event) = monitored_subscriber.next_link_event_async().await {
            link.handle(
                event,
                &monitored_subscriber,
                &display_sender,
                args.host(),
                running,
            )?;
        }
    }

    monitored_subscriber.disconnect()?;

    Ok(())
}

#[cfg(test)]
mod zmq_helper_tests {
    use core::time::Duration;

    use arzmq::prelude::{ContextBuilder, Message, PublishSocket, SendFlags, Sender, Socket};
    use clap::Parser;
    use tokio::sync::mpsc;

    use super::*;

    #[tokio::test(flavor = "current_thread")]
    #[cfg_attr(miri, ignore = "ZeroMQ is C code, which Miri cannot call")]
    async fn run_zmq_prints_the_messages_of_a_server_without_password() {
        let context = ContextBuilder::default()
            .build()
            .expect("a context can be created");
        let publisher: PublishSocket =
            Socket::from_context(&context).expect("a publisher can be created");
        publisher
            .bind("tcp://127.0.0.1:*")
            .expect("a free port can be bound");
        let endpoint = publisher.last_endpoint().expect("the endpoint is known");
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let options = CommandLineOptions::try_parse_from([
            "ql_stats", "--host", &endpoint, "--format", "summary", "--color", "never",
        ])
        .expect("the options are valid");
        let running = CancellationToken::new();
        let message = r#"{"TYPE":"PLAYER_CONNECT","DATA":{"NAME":"Alice"}}"#;

        let drive = async {
            let mut lines = Vec::new();
            while lines
                .iter()
                .all(|line: &String| !line.ends_with("Alice connected"))
            {
                publisher
                    .send_msg(Message::from(message), SendFlags::DONT_WAIT)
                    .expect("the message can be published");
                time::sleep(Duration::from_millis(50)).await;
                while let Ok(line) = receiver.try_recv() {
                    lines.push(line);
                }
            }
            running.cancel();
            lines
        };
        let (result, lines) = time::timeout(Duration::from_secs(10), async {
            tokio::join!(run_zmq(options, sender, &running), drive)
        })
        .await
        .expect("the run ends in time");

        assert!(result.is_ok(), "{result:?}");
        assert!(
            lines
                .iter()
                .any(|line| line == "PLAYER_CONNECT     Alice connected"),
            "{lines:?}"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    #[cfg_attr(miri, ignore = "ZeroMQ is C code, which Miri cannot call")]
    async fn run_zmq_stops_when_the_server_does_not_speak_the_configured_security() {
        let context = ContextBuilder::default()
            .build()
            .expect("a context can be created");
        let publisher: PublishSocket =
            Socket::from_context(&context).expect("a publisher can be created");
        publisher
            .bind("tcp://127.0.0.1:*")
            .expect("a free port can be bound");
        let endpoint = publisher.last_endpoint().expect("the endpoint is known");

        let (sender, mut receiver) = mpsc::unbounded_channel();
        let options = CommandLineOptions::try_parse_from([
            "ql_stats",
            "--host",
            &endpoint,
            "--password",
            "secret",
        ])
        .expect("the options are valid");
        let running = CancellationToken::new();
        let task = run_zmq(options, sender, &running);

        let result = time::timeout(Duration::from_secs(10), task).await;

        assert!(
            matches!(result, Ok(Ok(()))),
            "run_zmq did not end cleanly: {result:?}"
        );
        assert!(running.is_cancelled());
        let mut lines = Vec::new();
        while let Ok(line) = receiver.try_recv() {
            lines.push(line);
        }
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

//! Prints the game statistics that a Quake Live server publishes over its ZMQ stats interface.
mod cmd_line;
mod zmq_helper;

use std::io::{self, Write};

use anyhow::Result;
use tokio::{
    sync::mpsc::{UnboundedReceiver, unbounded_channel},
    try_join,
};
use tokio_util::sync::CancellationToken;
use zmq_helper::run_zmq;

extern crate alloc;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args = cmd_line::parse()?;

    let (display_sender, display_receiver) = unbounded_channel();

    let cloned_args = args.clone();
    let running = CancellationToken::new();

    display_sender.send("Ctrl-C to exit zmq-stats session".to_string())?;

    try_join!(
        run_zmq(cloned_args, display_sender, &running),
        print_lines(display_receiver, io::stdout(), &running)
    )?;

    Ok(())
}

/// Prints the lines. A reader that has seen enough, like `head`, ends the session without an error.
async fn print_lines(
    mut receiver: UnboundedReceiver<String>,
    mut output: impl Write,
    running: &CancellationToken,
) -> Result<()> {
    let mut heard = true;
    while let Some(line) = receiver.recv().await {
        // Lines are still taken afterwards, so that nobody fails to send one.
        if heard && let Err(error) = writeln!(output, "{line}") {
            if error.kind() != io::ErrorKind::BrokenPipe {
                return Err(error.into());
            }
            heard = false;
            running.cancel();
        }
    }

    Ok(())
}

#[cfg(test)]
mod main_tests {
    use std::io::{self, Write};

    use rstest::rstest;
    use tokio::sync::mpsc::unbounded_channel;
    use tokio_util::sync::CancellationToken;

    use super::print_lines;

    struct Failing(io::ErrorKind);

    impl Write for Failing {
        fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
            Err(self.0.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn printing_ends_when_the_sender_is_dropped() {
        let (sender, receiver) = unbounded_channel();
        sender.send("line".to_string()).expect("receiver is alive");
        drop(sender);
        let mut output = Vec::new();

        let result = print_lines(receiver, &mut output, &CancellationToken::new()).await;

        assert!(result.is_ok());
        assert_eq!(output, b"line\n");
    }

    #[rstest]
    #[case::closed_pipe(io::ErrorKind::BrokenPipe, true)]
    #[case::other(io::ErrorKind::StorageFull, false)]
    #[tokio::test]
    async fn only_a_closed_pipe_ends_the_session_without_an_error(
        #[case] kind: io::ErrorKind,
        #[case] closed: bool,
    ) {
        let (sender, receiver) = unbounded_channel();
        for line in ["first", "second"] {
            sender.send(line.to_string()).expect("receiver is alive");
        }
        drop(sender);
        let running = CancellationToken::new();

        let result = print_lines(receiver, Failing(kind), &running).await;

        assert_eq!(result.is_ok(), closed);
        assert_eq!(running.is_cancelled(), closed);
    }
}

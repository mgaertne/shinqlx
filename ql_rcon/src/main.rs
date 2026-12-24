//! Remote console for Quake Live servers: sends the lines typed in the terminal to the ZMQ rcon interface and prints the
//! replies with the Quake color codes rendered.
mod cmd_line;
mod line_editor;
mod zmq_helper;

use anyhow::Result;
use tokio::sync::mpsc;
use tokio::try_join;
use tokio_util::sync::CancellationToken;

extern crate alloc;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args = cmd_line::parse()?;

    let (zmq_sender, zmq_receiver) = mpsc::unbounded_channel();
    let (display_sender, display_receiver) = mpsc::unbounded_channel();

    let running = CancellationToken::new();

    display_sender.send("Ctrl-C or 'exit' to exit rcon session".to_string())?;

    try_join!(
        zmq_helper::run_zmq(&args, zmq_receiver, display_sender, &running),
        line_editor::run_terminal(&args, zmq_sender, display_receiver, &running)
    )?;

    Ok(())
}

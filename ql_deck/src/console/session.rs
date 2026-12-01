//! A connection to the rcon or the stats interface on a thread of its own.

use alloc::{boxed::Box, format, string::String};
use std::{
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
};

use anyhow::Result;
use ql_zmq::{
    LinkEvent, LinkState, POLL_INTERVAL, Reconnect,
    sockets::{MonitoredDealer, MonitoredSubscriber},
};
use tokio::sync::mpsc::unbounded_channel;
use tokio_util::sync::CancellationToken;

use super::talk::{Console, Listening, Outcome, Request, Talk};
use crate::connections::ZmqTarget;

/// What a session reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Event {
    /// About the connection.
    Notice(String),
    /// A line or message of the server.
    Server(String),
    /// There is something new to complete.
    Learned,
    /// The connection came up.
    Up,
    /// The connection was lost and is being opened again.
    Down,
}

/// What to connect as.
pub(super) enum Role {
    /// The rcon console.
    Console(Box<Console>),
    /// A listener of the stats interface.
    Listening,
}

/// What the session needs from a socket of either interface.
trait Link: Reconnect {
    /// Sends a command; fails for a link that takes none.
    fn send(&self, _line: &str) -> Result<()> {
        anyhow::bail!("this interface takes no commands")
    }

    fn receive(&self) -> Option<String>;
    fn next_link_event(&self) -> Option<LinkEvent>;
}

impl Link for MonitoredDealer {
    fn send(&self, line: &str) -> Result<()> {
        Ok(MonitoredDealer::send(self, line)?)
    }

    fn receive(&self) -> Option<String> {
        MonitoredDealer::receive(self)
    }

    fn next_link_event(&self) -> Option<LinkEvent> {
        MonitoredDealer::next_link_event(self)
    }
}

impl Link for MonitoredSubscriber {
    fn receive(&self) -> Option<String> {
        MonitoredSubscriber::receive(self)
    }

    fn next_link_event(&self) -> Option<LinkEvent> {
        MonitoredSubscriber::next_link_event(self)
    }
}

/// A running connection. Dropping it ends the connection.
pub(super) struct Session {
    requests: Sender<Request>,
    events: Receiver<Event>,
    running: CancellationToken,
    thread: JoinHandle<()>,
}

impl Session {
    pub(super) fn start(role: Role, target: ZmqTarget) -> Self {
        let (requests, request_receiver) = mpsc::channel();
        let (event_sender, events) = mpsc::channel();
        let running = CancellationToken::new();
        let stop = running.clone();
        let thread = thread::spawn(move || {
            let outcome = connect(role, &target, &request_receiver, &event_sender, &stop);
            if let Err(error) = outcome {
                // Nobody listens any more if the tab was closed.
                drop(event_sender.send(Event::Notice(format!("{error:#}"))));
            }
        });
        Self {
            requests,
            events,
            running,
            thread,
        }
    }

    pub(super) fn request(&self, request: Request) {
        // The thread reports why it ended, so a failure needs no message here.
        drop(self.requests.send(request));
    }

    /// The next event that is waiting.
    pub(super) fn next_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }

    /// Whether the connection is given up, for example after a wrong password.
    pub(super) fn has_ended(&self) -> bool {
        self.thread.is_finished()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.running.cancel();
    }
}

fn connect(
    role: Role,
    target: &ZmqTarget,
    requests: &Receiver<Request>,
    events: &Sender<Event>,
    running: &CancellationToken,
) -> Result<()> {
    events.send(Event::Notice(format!(
        "ZMQ connecting to {}...",
        target.host
    )))?;
    match role {
        Role::Console(console) => {
            let dealer = MonitoredDealer::new()?;
            dealer.configure(&target.password, "")?;
            dealer.connect(&target.host)?;
            let talk = console;
            converse(&dealer, talk, &target.host, requests, events, running)
        }
        Role::Listening => {
            let subscriber = MonitoredSubscriber::new()?;
            subscriber.configure(&target.password)?;
            subscriber.connect(&target.host)?;
            let talk = Box::new(Listening);
            converse(&subscriber, talk, &target.host, requests, events, running)
        }
    }
}

fn converse<L: Link>(
    link: &L,
    mut talk: Box<dyn Talk>,
    endpoint: &str,
    requests: &Receiver<Request>,
    events: &Sender<Event>,
    running: &CancellationToken,
) -> Result<()> {
    let mut state = LinkState::default();
    let (notice_sender, mut notices) = unbounded_channel();
    let act = |outcome: Outcome| -> Result<()> {
        for line in outcome.show {
            events.send(Event::Server(line))?;
        }
        for command in outcome.send {
            if let Err(error) = link.send(&command) {
                events.send(Event::Notice(format!("not sent: {error}")))?;
            }
        }
        if outcome.learned {
            events.send(Event::Learned)?;
        }
        Ok(())
    };
    while !running.is_cancelled() {
        match requests.recv_timeout(POLL_INTERVAL) {
            Ok(request) => act(talk.requested(request))?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while let Some(message) = link.receive() {
            act(talk.received(message))?;
        }
        act(talk.idle())?;
        while let Some(event) = link.next_link_event() {
            if event == LinkEvent::Lost {
                events.send(Event::Down)?;
            }
            let connected = state.handle(event, link, &notice_sender, endpoint, running)?;
            while let Ok(notice) = notices.try_recv() {
                events.send(Event::Notice(notice))?;
            }
            if connected {
                events.send(Event::Up)?;
                act(talk.connected())?;
            }
        }
    }
    Ok(())
}

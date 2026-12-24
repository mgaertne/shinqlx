//! What a console shows.

use alloc::borrow::Cow;
use alloc::collections::VecDeque;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use ql_zmq::Timestamp;
use ql_zmq::stats_format::{Coloring, OutputFormat, Renderer};

/// Older events are forgotten, so that a console that runs for days stays small.
const MOST_EVENTS: usize = 5_000;

/// Where a line comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    /// About the connection.
    Notice,
    /// Typed by the user.
    Command,
    /// A line of the rcon interface.
    Reply,
    /// A message of the stats interface.
    Stats,
}

/// One line on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    pub(super) origin: Origin,
    pub(super) time: String,
    pub(super) text: String,
}

#[derive(Debug, Clone)]
struct Received {
    origin: Origin,
    time: String,
    text: String,
}

/// The events of a console and the lines they are shown as.
pub(super) struct Scrollback {
    format: OutputFormat,
    events: VecDeque<Received>,
    rows: VecDeque<Row>,
}

impl Scrollback {
    pub(super) fn new() -> Self {
        Self {
            format: OutputFormat::Summary,
            events: VecDeque::new(),
            rows: VecDeque::new(),
        }
    }

    pub(super) fn push(&mut self, origin: Origin, text: String) {
        let received = Received {
            origin,
            time: ql_zmq::with_timestamp(String::new(), Timestamp::Shown)
                .trim_end()
                .to_string(),
            text,
        };
        self.rows.extend(rows_of(&received, self.format));
        self.events.push_back(received);
        if self.events.len() > MOST_EVENTS
            && let Some(oldest) = self.events.pop_front()
        {
            let forgotten = rows_of(&oldest, self.format).count();
            self.rows.drain(..forgotten);
        }
    }

    pub(super) fn format(&self) -> OutputFormat {
        self.format
    }

    /// Writes the stats messages in another format, those already shown as well.
    pub(super) fn set_format(&mut self, format: OutputFormat) {
        self.format = format;
        self.rows = self
            .events
            .iter()
            .flat_map(|received| rows_of(received, format))
            .collect();
    }

    pub(super) fn clear(&mut self) {
        self.events.clear();
        self.rows.clear();
    }

    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    pub(super) fn row(&self, position: usize) -> Option<&Row> {
        self.rows.get(position)
    }

    pub(super) fn rows(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter()
    }
}

fn rows_of(received: &Received, format: OutputFormat) -> impl Iterator<Item = Row> {
    let text = if received.origin == Origin::Stats {
        Cow::Owned(
            Renderer::new(format, &[], &[], Coloring::Colored)
                .render(&received.text)
                .unwrap_or_default(),
        )
    } else {
        Cow::Borrowed(received.text.as_str())
    };
    let lines: Vec<String> = text.split('\n').map(ToString::to_string).collect();
    let origin = received.origin;
    let time = received.time.clone();
    lines.into_iter().map(move |text| Row {
        origin,
        time: time.clone(),
        text,
    })
}

#[cfg(test)]
mod scrollback_tests {
    use alloc::format;

    use pretty_assertions::assert_eq;

    use super::*;

    fn texts(scrollback: &Scrollback) -> Vec<&str> {
        scrollback.rows().map(|row| row.text.as_str()).collect()
    }

    #[test]
    fn a_new_format_rewrites_the_stats_messages() {
        let mut scrollback = Scrollback::new();
        scrollback.push(Origin::Notice, "connected".into());
        scrollback.push(Origin::Stats, r#"{"a":1}"#.into());
        assert_eq!(scrollback.len(), 2);

        scrollback.set_format(OutputFormat::Pretty);

        assert_eq!(scrollback.len(), 4);
        assert_eq!(texts(&scrollback)[0], "connected");
        scrollback.clear();
        assert_eq!(scrollback.len(), 0);
    }

    #[test]
    #[cfg_attr(miri, ignore = "takes minutes under Miri: fills the whole scrollback")]
    fn the_oldest_events_are_forgotten_with_all_their_lines() {
        let mut scrollback = Scrollback::new();
        scrollback.push(Origin::Reply, "first\nsecond".into());

        for number in 0..MOST_EVENTS {
            scrollback.push(Origin::Reply, format!("{number}"));
        }

        assert_eq!(scrollback.len(), MOST_EVENTS);
        assert_eq!(scrollback.row(0).map(|row| row.text.as_str()), Some("0"));
    }
}

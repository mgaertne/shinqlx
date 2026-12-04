//! How the list of recordings is sorted.

use alloc::string::String;
use core::cmp::Ordering;

use ql_sqx::sidecar::Sidecar;

use super::source::{Description, Recording};

/// A column of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    /// When the recording started.
    Start,
    /// The map.
    Map,
    /// The game type.
    Type,
    /// How long it lasted.
    Length,
    /// The size of the file.
    Size,
    /// Whether it is finished.
    State,
    /// Whether someone asked to keep it.
    Requested,
}

impl Column {
    /// All columns from left to right.
    pub const ALL: [Self; 7] = [
        Self::Start,
        Self::Map,
        Self::Type,
        Self::Length,
        Self::Size,
        Self::State,
        Self::Requested,
    ];

    /// The heading of the column.
    pub fn title(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::Map => "Map",
            Self::Type => "Type",
            Self::Length => "Length",
            Self::Size => "Size",
            Self::State => "State",
            Self::Requested => "Requested",
        }
    }

    /// Newest, longest, largest and requested recordings are usually the interesting ones.
    fn first_direction(self) -> Direction {
        match self {
            Self::Map | Self::Type | Self::State => Direction::Ascending,
            Self::Start | Self::Length | Self::Size | Self::Requested => Direction::Descending,
        }
    }
}

/// Which way a column is sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// From small to large, from A to Z.
    Ascending,
    /// From large to small, from Z to A.
    Descending,
}

/// The column the list is sorted by, and which way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    /// The deciding column.
    pub column: Column,
    /// Which way.
    pub direction: Direction,
}

impl Default for Order {
    fn default() -> Self {
        Self {
            column: Column::Start,
            direction: Direction::Descending,
        }
    }
}

impl Order {
    /// The order after the user picks a column: picking the same one again turns it around.
    pub fn picking(self, column: Column) -> Self {
        let direction = match (self.column == column, self.direction) {
            (false, _) => column.first_direction(),
            (true, Direction::Ascending) => Direction::Descending,
            (true, Direction::Descending) => Direction::Ascending,
        };
        Self { column, direction }
    }

    /// Compares two recordings. Those without a value come last either way; equal ones are ordered newest
    /// first.
    pub fn compare(self, left: &Recording, right: &Recording) -> Ordering {
        let compared = match self.column {
            Column::Start => self.by(left, right, start),
            Column::Map => self.by(left, right, |recording| text(recording, |it| &it.map)),
            Column::Type => self.by(left, right, |recording| text(recording, |it| &it.gametype)),
            Column::Length => self.by(left, right, length),
            Column::Size => self.by(left, right, |recording| Some(recording.bytes)),
            Column::State => self.by(left, right, |recording| Some(state(recording))),
            Column::Requested => self.by(left, right, |recording| {
                recording.sidecar().map(Sidecar::is_requested)
            }),
        };
        compared
            .then_with(|| start(right).cmp(&start(left)))
            .then_with(|| right.name.cmp(&left.name))
    }

    fn by<K: Ord>(
        self,
        left: &Recording,
        right: &Recording,
        key: impl Fn(&Recording) -> Option<K>,
    ) -> Ordering {
        match (key(left), key(right)) {
            (Some(left), Some(right)) => match self.direction {
                Direction::Ascending => left.cmp(&right),
                Direction::Descending => right.cmp(&left),
            },
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
    }
}

/// What the column "State" says.
pub(super) fn state(recording: &Recording) -> &'static str {
    match &recording.description {
        Description::Known(_) if recording.is_finished() => "finished",
        Description::Known(_) => "not finished",
        Description::Missing => "not described",
        Description::Unreadable(_) => "unreadable",
    }
}

fn start(recording: &Recording) -> Option<u64> {
    recording.sidecar().map(|sidecar| sidecar.started)
}

fn length(recording: &Recording) -> Option<u64> {
    let sidecar = recording.sidecar()?;
    Some(sidecar.ended?.saturating_sub(sidecar.started))
}

fn text(recording: &Recording, field: impl Fn(&Sidecar) -> &String) -> Option<String> {
    recording
        .sidecar()
        .map(|sidecar| field(sidecar).to_lowercase())
        .filter(|text| !text.is_empty())
}

#[cfg(test)]
mod order_tests {
    use alloc::vec::Vec;

    use pretty_assertions::assert_eq;
    use ql_sqx::sidecar::Request;
    use rstest::rstest;

    use super::*;

    fn described(name: &str, bytes: u64, sidecar: Sidecar) -> Recording {
        Recording {
            name: name.into(),
            bytes,
            description: Description::Known(Box::new(sidecar)),
        }
    }

    fn recordings() -> Vec<Recording> {
        Vec::from([
            described(
                "a",
                20,
                Sidecar {
                    map: "bloodrun".into(),
                    gametype: "duel".into(),
                    started: 10,
                    ended: Some(110),
                    ..Sidecar::default()
                },
            ),
            described(
                "b",
                30,
                Sidecar {
                    map: "Aerowalk".into(),
                    gametype: "ca".into(),
                    started: 20,
                    ended: Some(30),
                    requests: Vec::from([Request {
                        requested_by: None,
                        reason: "aim".into(),
                        time: 25,
                        source: ql_sqx::sidecar::RequestSource::Manual,
                    }]),
                    ..Sidecar::default()
                },
            ),
            described(
                "c",
                10,
                Sidecar {
                    map: "campgrounds".into(),
                    started: 30,
                    ..Sidecar::default()
                },
            ),
            Recording {
                name: "d".into(),
                bytes: 40,
                description: Description::Missing,
            },
        ])
    }

    fn sorted(order: Order) -> String {
        let mut recordings = recordings();
        recordings.sort_by(|left, right| order.compare(left, right));
        recordings
            .iter()
            .map(|recording| recording.name.as_str())
            .collect()
    }

    #[rstest]
    #[case::start(Column::Start, "cbad", "abcd")]
    #[case::map(Column::Map, "bacd", "cabd")]
    #[case::gametype(Column::Type, "bacd", "abcd")]
    #[case::length(Column::Length, "abcd", "bacd")]
    #[case::size(Column::Size, "dbac", "cabd")]
    #[case::state(Column::State, "badc", "cdba")]
    #[case::requested(Column::Requested, "bcad", "cabd")]
    fn each_column_sorts_both_ways(
        #[case] column: Column,
        #[case] first: &str,
        #[case] turned: &str,
    ) {
        let order = Order {
            column: Column::Start,
            direction: Direction::Ascending,
        };
        let order = order.picking(column);

        assert_eq!(sorted(order), first);
        assert_eq!(sorted(order.picking(column)), turned);
    }

    #[test]
    fn the_newest_come_first_without_a_choice() {
        assert_eq!(sorted(Order::default()), "cbad");
    }
}

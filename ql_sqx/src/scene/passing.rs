//! Finds the events of the game that begin in a frame, among those that last for several.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::{EntityKind, EntityState, Frame};

/// The events with one number, of which each is told once.
#[derive(Debug, Default)]
pub(crate) struct Passing<T> {
    /// Those of the last frame, by their entity.
    last: BTreeMap<u16, T>,
}

impl<T: Copy + PartialEq> Passing<T> {
    pub(crate) fn begun(
        &mut self,
        frame: &Frame,
        event: u32,
        read: fn(&EntityState) -> T,
    ) -> Vec<T> {
        let now: BTreeMap<u16, T> = frame
            .entities
            .iter()
            .filter(|entity| entity.state.kind() == EntityKind::Event(event))
            .map(|entity| (entity.state.number, read(&entity.state)))
            .collect();
        let begun = now
            .iter()
            .filter(|&(number, seen)| self.last.get(number) != Some(seen))
            .map(|(_, &seen)| seen)
            .collect();
        self.last = now;
        begun
    }
}

#[cfg(test)]
mod passing_tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::{CapturedEntity, Visibility, fields};

    fn entity(number: u16, detail: u32) -> CapturedEntity {
        let mut state = EntityState {
            number,
            ..EntityState::default()
        };
        state.fields[fields::entity_field("eType")] = 13 + 7;
        state.fields[fields::entity_field("eventParm")] = detail;
        CapturedEntity {
            state,
            visibility: Visibility::Everyone,
        }
    }

    #[test]
    fn an_event_is_told_once_while_its_entity_lasts() {
        let mut passing = Passing::default();
        let mut begun = |entities| {
            let frame = Frame {
                entities,
                ..Frame::default()
            };
            passing.begun(&frame, 7, EntityState::event_parameter)
        };

        let told = [
            begun(vec![entity(70, 1)]),
            begun(vec![entity(70, 1)]),
            begun(vec![entity(70, 2), entity(71, 1)]),
            begun(Vec::new()),
            begun(vec![entity(70, 2)]),
        ];

        assert_eq!(told, [vec![1], vec![], vec![2, 1], vec![], vec![2]]);
    }
}

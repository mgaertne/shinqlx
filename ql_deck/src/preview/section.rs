//! The part of a recording the user has marked.

use core::time::Duration;

/// A marked section. An end that is not marked is that of the recording.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Section {
    from: Option<Duration>,
    to: Option<Duration>,
}

impl Section {
    /// Begins the section here, giving up an end that does not come later.
    pub(super) fn begin_at(&mut self, time: Duration) {
        self.from = Some(time);
        self.to = self.to.filter(|&to| to > time);
    }

    /// Ends the section here, giving up a begin that does not come earlier.
    pub(super) fn end_at(&mut self, time: Duration) {
        self.to = Some(time);
        self.from = self.from.filter(|&from| from < time);
    }

    pub(super) fn is_marked(self) -> bool {
        self != Self::default()
    }

    /// Begin and end within a recording of this length.
    pub(super) fn within(self, length: Duration) -> (Duration, Duration) {
        let to = self.to.unwrap_or(length).min(length);
        (self.from.unwrap_or_default().min(to), to)
    }
}

#[cfg(test)]
mod section_tests {
    use pretty_assertions::assert_eq;

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn the_section_is_the_whole_recording_until_it_is_marked() {
        let length = SECOND * 100;
        let mut section = Section::default();
        assert_eq!(section.within(length), (Duration::ZERO, length));

        section.begin_at(SECOND * 10);
        section.end_at(SECOND * 20);
        assert_eq!(section.within(length), (SECOND * 10, SECOND * 20));

        section.begin_at(SECOND * 30);
        assert_eq!(section.within(length), (SECOND * 30, length));
        section.end_at(SECOND * 5);
        assert_eq!(section.within(length), (Duration::ZERO, SECOND * 5));
        assert!(section.is_marked());
    }
}

//! The order in which commands and event subscribers are tried.

/// The order in which commands and subscribers are tried, the highest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Priority {
    /// Tried first.
    Highest,
    /// Tried before the normal ones.
    High,
    /// The default.
    Normal,
    /// Tried after the normal ones.
    Low,
    /// Tried last.
    Lowest,
}

impl Priority {
    /// All priorities in the order in which they are tried.
    pub(crate) const ALL: [Self; 5] = [
        Self::Highest,
        Self::High,
        Self::Normal,
        Self::Low,
        Self::Lowest,
    ];

    /// The priority at the position of the Python priority levels, `None` beyond the lowest.
    pub(crate) fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
}

#[cfg(test)]
mod priority_tests {
    use pretty_assertions::assert_eq;

    use super::Priority;

    #[test]
    fn the_priorities_follow_the_python_levels() {
        assert_eq!(Priority::from_index(0), Some(Priority::Highest));
        assert_eq!(Priority::from_index(2), Some(Priority::Normal));
        assert_eq!(Priority::from_index(4), Some(Priority::Lowest));
        assert_eq!(Priority::from_index(5), None);
    }

    #[test]
    fn the_highest_priority_sorts_first() {
        let mut sorted = [Priority::Low, Priority::Highest, Priority::Normal];

        sorted.sort();

        assert_eq!(sorted, [Priority::Highest, Priority::Normal, Priority::Low]);
    }
}

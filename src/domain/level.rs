//! Port for the level the server is running.

/// A change that was asked of the level.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LevelCall {
    CallVote {
        vote: String,
        display: String,
        vote_time: Option<i32>,
    },
    SetTrainingMap(bool),
}

/// The running level. Without a level the reads return `None` and the changes do nothing.
pub(crate) trait Level: Send + Sync {
    /// The time the running vote started, `None` if no vote is running or there is no level.
    fn vote_time(&self) -> Option<i32>;

    /// The raw round state of the game, `None` if there is no level.
    fn round_state(&self) -> Option<i32>;

    /// Calls a vote as if started by the server and not a player.
    fn call_vote(&self, vote: &str, display: &str, vote_time: Option<i32>);

    /// Lets a game with a single player go on without forfeiting, or stops that.
    fn set_training_map(&self, allow: bool);
}

#[cfg(test)]
pub(crate) mod memory {
    use alloc::sync::Arc;

    use parking_lot::Mutex;

    use super::{Level, LevelCall};

    #[derive(Debug, Default)]
    struct State {
        running: bool,
        vote_time: Option<i32>,
        round_state: i32,
        calls: Vec<LevelCall>,
    }

    /// A level in memory, so tests need no engine structures.
    ///
    /// The default has no level; `running` starts one. Clones share their state.
    #[derive(Debug, Default, Clone)]
    pub(crate) struct MemoryLevel {
        state: Arc<Mutex<State>>,
    }

    impl MemoryLevel {
        pub(crate) fn running() -> Self {
            let level = Self::default();
            level.state.lock().running = true;
            level
        }

        pub(crate) fn with_vote_time(self, vote_time: i32) -> Self {
            self.state.lock().vote_time = Some(vote_time);
            self
        }

        pub(crate) fn with_round_state(self, round_state: i32) -> Self {
            self.state.lock().round_state = round_state;
            self
        }

        /// The changes in the order they were asked for.
        pub(crate) fn calls(&self) -> Vec<LevelCall> {
            self.state.lock().calls.clone()
        }

        fn record(&self, call: LevelCall) {
            let mut state = self.state.lock();
            if state.running {
                state.calls.push(call);
            }
        }
    }

    impl Level for MemoryLevel {
        fn vote_time(&self) -> Option<i32> {
            let state = self.state.lock();
            state.running.then_some(state.vote_time).flatten()
        }

        fn round_state(&self) -> Option<i32> {
            let state = self.state.lock();
            state.running.then_some(state.round_state)
        }

        fn call_vote(&self, vote: &str, display: &str, vote_time: Option<i32>) {
            self.record(LevelCall::CallVote {
                vote: vote.to_owned(),
                display: display.to_owned(),
                vote_time,
            });
        }

        fn set_training_map(&self, allow: bool) {
            self.record(LevelCall::SetTrainingMap(allow));
        }
    }
}

#[cfg(test)]
mod memory_level_tests {
    use pretty_assertions::assert_eq;

    use super::memory::MemoryLevel;
    use super::{Level, LevelCall};

    #[test]
    fn without_a_level_reads_are_empty_and_changes_do_nothing() {
        let level = MemoryLevel::default().with_vote_time(5);

        level.set_training_map(true);

        assert_eq!(level.vote_time(), None);
        assert_eq!(level.round_state(), None);
        assert_eq!(level.calls(), []);
    }

    #[test]
    fn a_running_level_answers_and_remembers_the_changes() {
        let level = MemoryLevel::running().with_vote_time(5).with_round_state(3);

        level.call_vote("map campgrounds", "Campgrounds", Some(10));
        level.set_training_map(false);

        assert_eq!(level.vote_time(), Some(5));
        assert_eq!(level.round_state(), Some(3));
        assert_eq!(
            level.calls(),
            [
                LevelCall::CallVote {
                    vote: "map campgrounds".to_owned(),
                    display: "Campgrounds".to_owned(),
                    vote_time: Some(10),
                },
                LevelCall::SetTrainingMap(false),
            ]
        );
    }
}

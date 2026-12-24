use crate::domain::level::Level;
use crate::engine::CurrentLevel;

/// Adapter of the level port: the current level of the running engine, looked up on each call.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct EngineLevel;

impl Level for EngineLevel {
    fn vote_time(&self) -> Option<i32> {
        CurrentLevel::try_get()
            .ok()
            .and_then(|level| level.get_vote_time())
    }

    fn round_state(&self) -> Option<i32> {
        CurrentLevel::try_get()
            .ok()
            .map(|level| level.get_round_state().0)
    }

    fn call_vote(&self, vote: &str, display: &str, vote_time: Option<i32>) {
        if let Ok(mut level) = CurrentLevel::try_get() {
            level.callvote(vote, display, vote_time);
        }
    }

    fn set_training_map(&self, allow: bool) {
        if let Ok(mut level) = CurrentLevel::try_get() {
            level.set_training_map(allow);
        }
    }
}

#[cfg(test)]
mod engine_level_tests {
    use pretty_assertions::assert_eq;

    use super::{EngineLevel, Level};
    use crate::engine::QuakeLiveEngineError;
    use crate::engine::types::roundStateState_t;
    use crate::test_prelude::*;

    #[test]
    #[serial]
    fn without_a_level_nothing_is_read_and_nothing_changes() {
        let try_get_ctx = MockCurrentLevel::try_get_context();
        try_get_ctx
            .expect()
            .returning(|| Err(QuakeLiveEngineError::MainEngineNotInitialized));

        assert_eq!(EngineLevel.vote_time(), None);
        assert_eq!(EngineLevel.round_state(), None);
        EngineLevel.call_vote("map campgrounds", "Campgrounds", None);
        EngineLevel.set_training_map(true);
    }

    #[test]
    #[serial]
    fn reads_and_changes_reach_the_current_level() {
        let try_get_ctx = MockCurrentLevel::try_get_context();
        try_get_ctx.expect().returning(|| {
            let mut mock_level = MockCurrentLevel::new();
            mock_level.expect_get_vote_time().return_const(21);
            mock_level
                .expect_get_round_state()
                .return_const(roundStateState_t::ROUND_BEGUN);
            mock_level
                .expect_callvote()
                .withf(|vote, display, time| {
                    vote == "map campgrounds" && display == "Campgrounds" && *time == Some(10)
                })
                .times(..=1);
            mock_level
                .expect_set_training_map()
                .withf(|allow| *allow)
                .times(..=1);
            Ok(mock_level)
        });

        assert_eq!(EngineLevel.vote_time(), Some(21));
        assert_eq!(
            EngineLevel.round_state(),
            Some(roundStateState_t::ROUND_BEGUN.0)
        );
        EngineLevel.call_vote("map campgrounds", "Campgrounds", Some(10));
        EngineLevel.set_training_map(true);
    }
}

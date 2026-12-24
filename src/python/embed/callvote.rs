use crate::composition;
use crate::python::prelude::*;

/// Calls a vote as if started by the server and not a player.
#[pyfunction(name = "callvote", signature = (vote, vote_disp, vote_time=None), text_signature = "(vote, vote_disp, vote_time=None)")]
pub(crate) fn pyshinqlx_callvote(
    py: Python<'_>,
    vote: &str,
    vote_disp: &str,
    vote_time: Option<i32>,
) {
    py.detach(|| {
        composition::level().call_vote(vote, vote_disp, vote_time);
    })
}

#[cfg(test)]
mod callvote_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_callvote;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn callvote_with_no_current_level(_pyshinqlx_setup: ()) {
        let level = MemoryLevel::default();
        let _level = replace_level(level.clone());

        Python::attach(|py| pyshinqlx_callvote(py, "map thunderstruck", "map thunderstruck", None));

        assert_eq!(level.calls(), []);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn callvote_with_current_level_calls_vote(_pyshinqlx_setup: ()) {
        let level = MemoryLevel::running();
        let _level = replace_level(level.clone());

        Python::attach(|py| {
            pyshinqlx_callvote(py, "map theatreofpain", "map Theatre of Pain", Some(10))
        });

        assert_eq!(
            level.calls(),
            [LevelCall::CallVote {
                vote: "map theatreofpain".to_owned(),
                display: "map Theatre of Pain".to_owned(),
                vote_time: Some(10),
            }]
        );
    }
}

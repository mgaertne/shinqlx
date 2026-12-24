use crate::composition;
use crate::python::prelude::*;

/// Allows or disallows a game with a single player to go on without forfeiting, e.g. for race.
#[pyfunction]
#[pyo3(name = "allow_single_player")]
pub(crate) fn pyshinqlx_allow_single_player(py: Python<'_>, allow: bool) {
    py.detach(|| {
        composition::level().set_training_map(allow);
    });
}

#[cfg(test)]
mod allow_single_player_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_allow_single_player;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn allow_single_player_with_no_current_level(_pyshinqlx_setup: ()) {
        let level = MemoryLevel::default();
        let _level = replace_level(level.clone());

        Python::attach(|py| pyshinqlx_allow_single_player(py, true));

        assert_eq!(level.calls(), []);
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn allow_single_player_sets_training_map(_pyshinqlx_setup: ()) {
        let level = MemoryLevel::running();
        let _level = replace_level(level.clone());

        Python::attach(|py| pyshinqlx_allow_single_player(py, true));

        assert_eq!(level.calls(), [LevelCall::SetTrainingMap(true)]);
    }
}

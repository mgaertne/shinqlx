use crate::composition;
use crate::python::prelude::*;

/// Removes all current kamikaze timers.
#[pyfunction]
#[pyo3(name = "destroy_kamikaze_timers")]
pub(crate) fn pyshinqlx_destroy_kamikaze_timers(py: Python<'_>) -> PyResult<bool> {
    py.detach(|| composition::entity_control().destroy_kamikaze_timers());

    Ok(true)
}

#[cfg(test)]
mod destroy_kamikaze_timers_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_destroy_kamikaze_timers;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn destroy_kamikaze_timers_asks_the_entity_control(_pyshinqlx_setup: ()) {
        let control = MemoryEntityControl::default();
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(pyshinqlx_destroy_kamikaze_timers);

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(control.calls(), [EntityCall::DestroyKamikazeTimers]);
    }
}

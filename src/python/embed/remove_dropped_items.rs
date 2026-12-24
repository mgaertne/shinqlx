use crate::composition;
use crate::python::prelude::*;

/// Removes all dropped items.
#[pyfunction]
#[pyo3(name = "remove_dropped_items")]
pub(crate) fn pyshinqlx_remove_dropped_items(py: Python<'_>) -> PyResult<bool> {
    py.detach(|| composition::entity_control().remove_dropped_items());

    Ok(true)
}

#[cfg(test)]
mod remove_dropped_items_tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use crate::python::embed::pyshinqlx_remove_dropped_items;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn remove_dropped_items_asks_the_entity_control(_pyshinqlx_setup: ()) {
        let control = MemoryEntityControl::default();
        let _control = replace_entity_control(control.clone());

        let result = Python::attach(pyshinqlx_remove_dropped_items);

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(control.calls(), [EntityCall::RemoveDroppedItems]);
    }
}

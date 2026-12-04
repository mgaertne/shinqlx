use crate::{
    engine::SetCVarLimit,
    python::{prelude::*, with_main_engine},
};

/// Sets a cvar with minimum and maximum values.
#[pyfunction]
#[pyo3(name = "set_cvar_limit")]
#[pyo3(signature = (cvar, value, min, max, flags=None), text_signature = "(cvar, value, min, max, flags=None)")]
pub(crate) fn pyshinqlx_set_cvar_limit(
    py: Python<'_>,
    cvar: &str,
    value: &str,
    min: &str,
    max: &str,
    flags: Option<i32>,
) -> PyResult<()> {
    py.detach(|| {
        with_main_engine(|main_engine| {
            main_engine.set_cvar_limit(cvar, value, min, max, flags);

            Ok(())
        })
    })
}

#[cfg(test)]
mod set_cvar_limit_tests {
    use mockall::predicate;
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::{
        engine::types::cvar_flags,
        python::{embed::pyshinqlx_set_cvar_limit, prelude::*},
        test_prelude::*,
    };

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_limit_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        Python::attach(|py| {
            let result = pyshinqlx_set_cvar_limit(py, "sv_maxclients", "64", "1", "64", None);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_cvar_limit_forwards_parameters_to_main_engine_call(_pyshinqlx_setup: ()) {
        MockEngineBuilder::default()
            .configure(|mock_engine| {
                mock_engine
                    .expect_set_cvar_limit()
                    .with(
                        predicate::eq("sv_maxclients"),
                        predicate::eq("64"),
                        predicate::eq("1"),
                        predicate::eq("64"),
                        predicate::eq(Some(cvar_flags::CVAR_CHEAT as i32)),
                    )
                    .times(1);
            })
            .run(|| {
                let result = Python::attach(|py| {
                    pyshinqlx_set_cvar_limit(
                        py,
                        "sv_maxclients",
                        "64",
                        "1",
                        "64",
                        Some(cvar_flags::CVAR_CHEAT as i32),
                    )
                });
                assert!(result.is_ok());
            });
    }
}

use super::validate_client_id;
use crate::composition;
use crate::domain::player_control::PlayerChange;
use crate::python::Flight;
use crate::python::prelude::*;

/// Sets a player's flight parameters, such as current fuel, max fuel and so on.
#[pyfunction]
#[pyo3(name = "set_flight")]
pub(crate) fn pyshinqlx_set_flight(
    py: Python<'_>,
    client_id: i32,
    flight: &Flight,
) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        Ok(composition::player_control()
            .apply(client_id, PlayerChange::Flight((*flight).into()))
            .is_ok())
    })
}

#[cfg(test)]
mod set_flight_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::python::Flight;
    use crate::python::embed::pyshinqlx_set_flight;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_flight_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        let flight = Flight(0, 0, 0, 0);

        Python::attach(|py| {
            let result = pyshinqlx_set_flight(py, 21, &flight);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_flight_for_client_id_too_small(_pyshinqlx_setup: ()) {
        let flight = Flight(0, 0, 0, 0);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_set_flight(py, -1, &flight);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_flight_for_client_id_too_large(_pyshinqlx_setup: ()) {
        let flight = Flight(0, 0, 0, 0);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_set_flight(py, 666, &flight);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_flight_for_existing_game_client(_pyshinqlx_setup: ()) {
        let flight = Flight(12, 34, 56, 78);

        let control = MemoryPlayerControl::default().with_player(2);
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_set_flight(py, 2, &flight));
        assert_eq!(result.expect("result was not OK"), true);

        assert_eq!(
            control.applied(),
            [(2, PlayerChange::Flight([12, 34, 56, 78]))]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_flight_for_entity_with_no_game_client(_pyshinqlx_setup: ()) {
        let flight = Flight(12, 34, 56, 78);

        let control = MemoryPlayerControl::default();
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_set_flight(py, 2, &flight));
        assert_eq!(result.expect("result was not OK"), false);

        assert_eq!(control.applied(), []);
    }
}

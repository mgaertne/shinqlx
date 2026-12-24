use super::validate_client_id;
use crate::composition;
use crate::domain::player_control::PlayerChange;
use crate::python::Weapons;
use crate::python::prelude::*;

/// Sets a player's weapons.
#[pyfunction]
#[pyo3(name = "set_weapons")]
pub(crate) fn pyshinqlx_set_weapons(
    py: Python<'_>,
    client_id: i32,
    weapons: &Weapons,
) -> PyResult<bool> {
    py.detach(|| {
        validate_client_id(client_id)?;

        Ok(
            composition::player_control()
                .apply(client_id, PlayerChange::Weapons((*weapons).into())),
        )
    })
}

#[cfg(test)]
mod set_weapons_tests {

    use pretty_assertions::assert_eq;
    use pyo3::exceptions::{PyEnvironmentError, PyValueError};
    use rstest::rstest;

    use crate::python::Weapons;
    use crate::python::embed::pyshinqlx_set_weapons;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_weapons_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        let weapons = Weapons(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);

        Python::attach(|py| {
            let result = pyshinqlx_set_weapons(py, 21, &weapons);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_weapons_for_client_id_too_small(_pyshinqlx_setup: ()) {
        let weapons = Weapons(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_set_weapons(py, -1, &weapons);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_weapons_for_client_id_too_large(_pyshinqlx_setup: ()) {
        let weapons = Weapons(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        Python::attach(|py| {
            let result = pyshinqlx_set_weapons(py, 666, &weapons);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_weapons_for_existing_game_client(_pyshinqlx_setup: ()) {
        let weapons = Weapons(1, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 1);

        let control = MemoryPlayerControl::default().with_player(2);
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_set_weapons(py, 2, &weapons));
        assert_eq!(result.expect("result was not OK"), true);

        assert_eq!(
            control.applied(),
            [(
                2,
                PlayerChange::Weapons([1, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 1])
            )]
        );
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn set_weapons_for_entity_with_no_game_client(_pyshinqlx_setup: ()) {
        let weapons = Weapons(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);

        let control = MemoryPlayerControl::default();
        let _control = replace_player_control(control.clone());

        let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
        let result = Python::attach(|py| pyshinqlx_set_weapons(py, 2, &weapons));
        assert_eq!(result.expect("result was not OK"), false);

        assert_eq!(control.applied(), []);
    }
}

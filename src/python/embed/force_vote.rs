use crate::composition;
use crate::domain::player_control::PlayerChange;
use crate::python::prelude::*;

/// Forces the current vote to either fail or pass.
#[pyfunction]
#[pyo3(name = "force_vote", signature = (_pass))]
pub(crate) fn pyshinqlx_force_vote(py: Python<'_>, _pass: bool) -> PyResult<bool> {
    py.detach(|| {
        if composition::level().vote_time().is_none() {
            return Ok(false);
        }

        let players = composition::players();
        let maxclients = players.max_clients()?;
        let control = composition::player_control();
        for client_id in 0..maxclients {
            if players
                .client(client_id)
                .is_some_and(|client| client.is_active())
            {
                let _ = control.apply(client_id, PlayerChange::Vote(_pass));
            }
        }
        Ok(true)
    })
}

#[cfg(test)]
mod force_vote_tests {
    use pretty_assertions::assert_eq;
    use pyo3::exceptions::PyEnvironmentError;
    use rstest::rstest;

    use crate::domain::players::CLIENT_ACTIVE;
    use crate::python::embed::pyshinqlx_force_vote;
    use crate::python::prelude::*;
    use crate::test_prelude::*;

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
        let _level = replace_level(MemoryLevel::running().with_vote_time(21));
        let _players = replace_players(MemoryPlayers::default());

        Python::attach(|py| {
            let result = pyshinqlx_force_vote(py, true);
            assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
        });
    }

    #[rstest]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_when_no_vote_is_running(_pyshinqlx_setup: ()) {
        let _level = replace_level(MemoryLevel::running());
        let control = MemoryPlayerControl::default().with_player(0);
        let _control = replace_player_control(control.clone());

        let result = Python::attach(|py| pyshinqlx_force_vote(py, true));

        assert_eq!(result.expect("result was not OK"), false);
        assert_eq!(control.applied(), []);
    }

    #[rstest]
    #[case(0)]
    #[case(1)]
    #[case(2)]
    #[case(3)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_for_non_active_client(#[case] clientstate: i32, _pyshinqlx_setup: ()) {
        let _level = replace_level(MemoryLevel::running().with_vote_time(21));
        let _players = replace_players(MemoryPlayers::default().with_max_clients(1).with_client(
            0,
            clientstate,
            "",
            0,
        ));
        let control = MemoryPlayerControl::default().with_player(0);
        let _control = replace_player_control(control.clone());

        let result = Python::attach(|py| pyshinqlx_force_vote(py, true));

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(control.applied(), []);
    }

    #[rstest]
    #[case(true)]
    #[case(false)]
    #[cfg_attr(miri, ignore)]
    #[serial]
    fn force_vote_for_active_clients_forces_the_vote(#[case] pass: bool, _pyshinqlx_setup: ()) {
        let _level = replace_level(MemoryLevel::running().with_vote_time(21));
        let _players = replace_players(
            MemoryPlayers::default()
                .with_max_clients(3)
                .with_client(0, CLIENT_ACTIVE, "", 0)
                .with_client(1, 0, "", 0)
                .with_client(2, CLIENT_ACTIVE, "", 0),
        );
        let control = MemoryPlayerControl::default()
            .with_player(0)
            .with_player(1)
            .with_player(2);
        let _control = replace_player_control(control.clone());

        let result = Python::attach(|py| pyshinqlx_force_vote(py, pass));

        assert_eq!(result.expect("result was not OK"), true);
        assert_eq!(
            control.applied(),
            [(0, PlayerChange::Vote(pass)), (2, PlayerChange::Vote(pass))]
        );
    }
}

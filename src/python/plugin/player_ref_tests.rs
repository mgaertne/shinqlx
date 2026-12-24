use core::ffi::CStr;

use pyo3::types::{PyDict, PyList};
use rstest::rstest;

use super::Plugin;
use crate::engine::types::team_t;
use crate::python::prelude::*;
use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
use crate::python::{PlayerInfo, pyshinqlx_test_support};
use crate::test_prelude::*;

fn player(id: i32, steam_id: i64, name: &str, team: team_t) -> Player {
    Player {
        id,
        steam_id,
        name: name.to_string().into(),
        player_info: PlayerInfo {
            client_id: id,
            steam_id,
            name: name.into(),
            team: team.0,
            ..pyshinqlx_test_support::default_test_player_info()
        }
        .into(),
        ..pyshinqlx_test_support::default_test_player()
    }
}

/// Runs `code` with `Plugin`, the list `players` and its members `ada`, `ada2`, `bob`, `cy` and
/// `seven`, a player whose name is a number.
fn run_with_lobby(code: &CStr) {
    Python::attach(|py| {
        let lobby = [
            ("ada", player(1, 76_001, "^1Ada", team_t::TEAM_RED)),
            ("ada2", player(2, 76_002, "Ada2", team_t::TEAM_BLUE)),
            ("bob", player(3, 1234, "Bob", team_t::TEAM_RED)),
            ("cy", player(10, 76_010, "Cy 3", team_t::TEAM_SPECTATOR)),
            ("seven", player(11, 76_011, "7", team_t::TEAM_FREE)),
        ];
        let globals = PyDict::new(py);
        globals
            .set_item("Plugin", py.get_type::<Plugin>())
            .expect("Plugin was not set");
        let players = PyList::empty(py);
        for (name, lobby_player) in lobby {
            let bound = Bound::new(py, lobby_player).expect("player was not created");
            players.append(&bound).expect("player was not added");
            globals
                .set_item(name, bound)
                .expect("player name was not set");
        }
        globals
            .set_item("players", players)
            .expect("players were not set");
        if let Err(error) = py.run(code, Some(&globals), None) {
            panic!("{error}");
        }
    });
}

#[rstest]
#[case(c"assert Plugin.player(bob, players)._id == 3")]
#[case(c"assert Plugin.player(1234, players)._id == 3")]
#[case(c"assert Plugin.player(4321, players) is None")]
#[case(c"assert Plugin.player('Bob', players)._id == 3")]
#[case(c"assert Plugin.player('^2BOB', players)._id == 3")]
#[case(c"assert Plugin.player('3', players)._id == 3")]
#[case(c"assert Plugin.player('1234', players)._id == 3")]
#[case(c"assert Plugin.player('Bo', players) is None")]
#[case(c"assert Plugin.player('nobody', players) is None")]
#[case(c"assert Plugin.player(None, players) is None")]
#[case(c"assert Plugin.player(3.0, players) is None")]
#[case(c"assert Plugin.player('Bob', []) is None")]
#[case(c"assert Plugin.player('Bob', tuple(players))._id == 3")]
#[cfg_attr(miri, ignore)]
#[serial]
fn player_finds_by_player_steam_id_client_id_and_name(_pyshinqlx_setup: (), #[case] code: &CStr) {
    run_with_lobby(code);
}

#[rstest]
#[case(c"assert Plugin.client_id(5, players) == 5")]
#[case(c"assert Plugin.client_id('5', players) == 5")]
#[case(c"assert Plugin.client_id(bob, players) == 3")]
#[case(c"assert Plugin.client_id(1234, players) == 3")]
#[case(c"assert Plugin.client_id('1234', players) == 3")]
#[case(c"assert Plugin.client_id(4321, players) is None")]
#[case(c"assert Plugin.client_id('bob', players) == 3")]
#[case(c"assert Plugin.client_id('^3Cy 3', players) == 10")]
#[case(c"assert Plugin.client_id('nobody', players) is None")]
#[case(c"assert Plugin.client_id(None, players) is None")]
#[case(c"assert Plugin.client_id(3.5, players) is None")]
#[case(c"assert Plugin.client_id(-1, players) is None")]
#[cfg_attr(miri, ignore)]
#[serial]
fn client_id_finds_by_player_steam_id_client_id_and_name(
    _pyshinqlx_setup: (),
    #[case] code: &CStr,
) {
    run_with_lobby(code);
}

#[rstest]
#[case(c"assert Plugin.colored_name(ada, players) == '^1Ada'")]
#[case(c"assert Plugin.colored_name('ada', players) == '^1Ada'")]
#[case(c"assert Plugin.colored_name('^5ADA', players) == '^1Ada'")]
#[case(c"assert Plugin.colored_name('nobody', players) is None")]
#[case(c"assert Plugin.colored_name(7, players) == '7'")]
#[case(c"assert Plugin.colored_name('Ada', []) is None")]
#[cfg_attr(miri, ignore)]
#[serial]
fn colored_name_finds_the_colored_name(_pyshinqlx_setup: (), #[case] code: &CStr) {
    run_with_lobby(code);
}

#[rstest]
#[case(c"assert [p._id for p in Plugin.find_player('ad', players)] == [1, 2]")]
#[case(c"assert [p._id for p in Plugin.find_player('', players)] == [1, 2, 3, 10, 11]")]
#[case(c"assert Plugin.find_player('nobody', players) == []")]
#[case(c"assert Plugin.find_player('ad', []) == []")]
#[case(c"assert [p._id for p in Plugin.find_player('cy', tuple(players))] == [10]")]
#[cfg_attr(miri, ignore)]
#[serial]
fn find_player_finds_by_part_of_the_name(_pyshinqlx_setup: (), #[case] code: &CStr) {
    run_with_lobby(code);
}

#[rstest]
#[case(c"assert Plugin.find_by_name_or_id(None, 'bob', players)._id == 3")]
#[case(c"assert Plugin.find_by_name_or_id(None, '10', players)._id == 10")]
#[case(c"assert Plugin.find_by_name_or_id(None, 'ada', players) is None")]
#[case(c"assert Plugin.find_by_name_or_id(None, 'nobody', players) is None")]
#[cfg_attr(miri, ignore)]
#[serial]
fn find_by_name_or_id_finds_exactly_one_player(_pyshinqlx_setup: (), #[case] code: &CStr) {
    run_with_lobby(code);
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn teams_sorts_the_players_by_team(_pyshinqlx_setup: ()) {
    run_with_lobby(
        c"teams = Plugin.teams(players)
assert {team: [p._id for p in members] for team, members in teams.items()} == {
    'free': [11], 'red': [1, 3], 'blue': [2], 'spectator': [10]
}",
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_player_named_like_a_client_id_keeps_its_own_client_id(_pyshinqlx_setup: ()) {
    run_with_lobby(c"assert Plugin.client_id(seven, players) == 11");
}

#[rstest]
#[case(c"assert Plugin.player(bob, players) is bob")]
#[case(c"assert Plugin.player(1234, players) is bob")]
#[case(c"assert Plugin.player('bob', players) is bob")]
#[case(c"assert Plugin.find_player('bob', players)[0] is bob")]
#[case(c"assert Plugin.find_by_name_or_id(None, 'bob', players) is bob")]
#[case(c"assert Plugin.teams(players)['red'][1] is bob")]
#[cfg_attr(miri, ignore)]
#[serial]
fn found_players_are_the_given_objects(_pyshinqlx_setup: (), #[case] code: &CStr) {
    run_with_lobby(code);
}

#[rstest]
#[case(c"assert Plugin.player('bob', iter(players)) is bob")]
#[case(c"assert Plugin.find_player('bob', (p for p in players)) == [bob]")]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_player_list_may_be_any_iterable(_pyshinqlx_setup: (), #[case] code: &CStr) {
    run_with_lobby(code);
}

#[rstest]
#[case(c"Plugin.player('bob', ['bob'])")]
#[case(c"Plugin.find_player('bob', 3)")]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_player_list_with_something_else_than_players_is_rejected(
    _pyshinqlx_setup: (),
    #[case] code: &CStr,
) {
    Python::attach(|py| {
        let globals = PyDict::new(py);
        globals
            .set_item("Plugin", py.get_type::<Plugin>())
            .expect("Plugin was not set");
        let error = py
            .run(code, Some(&globals), None)
            .expect_err("the player list was accepted");
        assert!(
            error.is_instance_of::<pyo3::exceptions::PyTypeError>(py),
            "{error}"
        );
    });
}

use rstest::rstest;

use super::lookup::TargetLookup;
use super::{Plugin, lookup};
use crate::python::prelude::*;
use crate::python::pyshinqlx_setup_fixture::pyshinqlx_setup;
use crate::python::pyshinqlx_test_support::default_test_player;
use crate::python::{PlayerList, pyshinqlx_test_support};
use crate::test_prelude::*;

fn player_named<'py>(py: Python<'py>, id: i32, name: &str) -> Bound<'py, Player> {
    Bound::new(
        py,
        Player {
            id,
            name: name.to_string().into(),
            ..default_test_player()
        },
    )
    .expect("could not create the player")
}

fn lobby(py: Python<'_>) -> Vec<Bound<'_, Player>> {
    vec![
        player_named(py, 1, "^1Ada"),
        player_named(py, 2, "Ada2"),
        player_named(py, 3, "Bob"),
        player_named(py, 10, "Cy 3"),
    ]
}

fn found_id(lookup: TargetLookup<'_>) -> Option<i32> {
    match lookup {
        TargetLookup::Found(player) => Some(player.get().id),
        _ => None,
    }
}

#[rstest]
#[case("3", Some(3))]
#[case("id:3", Some(3))]
#[case("id=3", Some(3))]
#[case("10", Some(10))]
#[case("bob", Some(3))]
#[case("^2BOB", Some(3))]
#[case("ada2", Some(2))]
#[case("cy", Some(10))]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_unique_player_is_found(
    _pyshinqlx_setup: (),
    #[case] target: &str,
    #[case] expected: Option<i32>,
) {
    Python::attach(|py| {
        assert_eq!(found_id(lookup::lookup_target(lobby(py), target)), expected);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_valid_id_wins_over_a_name_that_contains_it(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        assert_eq!(found_id(lookup::lookup_target(lobby(py), "3")), Some(3));
    });
}

#[rstest]
#[case("zzz")]
#[case("id:9")]
#[case("9")]
#[case("100")]
#[case("id:100")]
#[cfg_attr(miri, ignore)]
#[serial]
fn an_unknown_target_is_not_found(_pyshinqlx_setup: (), #[case] target: &str) {
    Python::attach(|py| {
        assert!(matches!(
            lookup::lookup_target(lobby(py), target),
            TargetLookup::NotFound
        ));
    });
}

#[rstest]
#[case("ada", 2)]
#[case("a", 2)]
#[case("", 4)]
#[cfg_attr(miri, ignore)]
#[serial]
fn several_matching_names_are_ambiguous(
    _pyshinqlx_setup: (),
    #[case] target: &str,
    #[case] count: usize,
) {
    Python::attach(|py| {
        assert!(matches!(
            lookup::lookup_target(lobby(py), target),
            TargetLookup::Ambiguous(matches) if matches.len() == count
        ));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn a_number_that_is_no_connected_client_is_matched_against_names(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let players = vec![
            player_named(py, 4, "Player 007"),
            player_named(py, 5, "Eve"),
        ];

        assert_eq!(found_id(lookup::lookup_target(players, "007")), Some(4));
    });
}

fn recording_caller(py: Python<'_>) -> Bound<'_, PyAny> {
    PyModule::from_code(
        py,
        c"
class Caller:
    def __init__(self):
        self.told = []

    def tell(self, message):
        self.told.append(message)
",
        c"",
        c"",
    )
    .and_then(|module| module.getattr("Caller"))
    .and_then(|caller| caller.call0())
    .expect("could not create the caller")
}

fn told(caller: &Bound<'_, PyAny>) -> Vec<String> {
    caller
        .getattr("told")
        .and_then(|told| told.extract())
        .expect("could not get the messages")
}

fn given_lobby(py: Python<'_>) -> Option<PlayerList<'_>> {
    Some(PlayerList::from(lobby(py)))
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn the_class_method_returns_the_found_player_without_telling_anyone(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let caller = recording_caller(py);

        let result =
            Plugin::find_by_name_or_id(&py.get_type::<Plugin>(), &caller, "bob", given_lobby(py));

        assert!(result.is_ok_and(|player| player.is_some_and(|player| player.get().id == 3)));
        assert!(told(&caller).is_empty());
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn the_class_method_tells_the_caller_when_nobody_matches(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let caller = recording_caller(py);

        let result =
            Plugin::find_by_name_or_id(&py.get_type::<Plugin>(), &caller, "zzz", given_lobby(py));

        assert!(result.is_ok_and(|player| player.is_none()));
        assert_eq!(
            told(&caller),
            ["Sorry, but no players matched your tokens: zzz."]
        );
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn the_class_method_lists_the_candidates_when_several_match(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let caller = recording_caller(py);

        let result =
            Plugin::find_by_name_or_id(&py.get_type::<Plugin>(), &caller, "ada", given_lobby(py));

        assert!(result.is_ok_and(|player| player.is_none()));
        assert_eq!(
            told(&caller),
            [
                "A total of ^62^7 players matched for ada:",
                "  1^6:^7 ^1Ada\n  2^6:^7 Ada2"
            ]
        );
    });
}

#[rstest]
#[case("bob", Some(2))]
#[case("2", Some(2))]
#[case("id:0", Some(0))]
#[case("^1ADA", Some(0))]
#[case("zzz", None)]
#[case("1", None)]
#[cfg_attr(miri, ignore)]
#[serial]
fn the_class_method_searches_the_connected_players_of_the_engine(
    _pyshinqlx_setup: (),
    #[case] target: &str,
    #[case] expected: Option<i32>,
) {
    pyshinqlx_test_support::with_connected_players(
        MemoryCvars::default(),
        &[(0, "Ada"), (2, "Bob")],
        || {
            Python::attach(|py| {
                let caller = recording_caller(py);

                let result =
                    Plugin::find_by_name_or_id(&py.get_type::<Plugin>(), &caller, target, None)
                        .expect("could not look the player up");

                assert_eq!(result.map(|player| player.get().id), expected);
                assert_eq!(told(&caller).len(), usize::from(expected.is_none()));
            });
        },
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn the_class_method_lists_the_connected_candidates_of_the_engine(_pyshinqlx_setup: ()) {
    pyshinqlx_test_support::with_connected_players(
        MemoryCvars::default(),
        &[(0, "Bob"), (1, "Bobby"), (3, "Ann")],
        || {
            Python::attach(|py| {
                let caller = recording_caller(py);

                let result =
                    Plugin::find_by_name_or_id(&py.get_type::<Plugin>(), &caller, "bob", None)
                        .expect("could not look the player up");

                assert!(result.is_none());
                assert_eq!(
                    told(&caller),
                    [
                        "A total of ^62^7 players matched for bob:",
                        "  0^6:^7 Bob\n  1^6:^7 Bobby"
                    ]
                );
            });
        },
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn the_class_method_works_without_a_caller_to_tell(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let result = Plugin::find_by_name_or_id(
            &py.get_type::<Plugin>(),
            py.None().bind(py),
            "zzz",
            given_lobby(py),
        );

        assert!(result.is_ok_and(|player| player.is_none()));
    });
}

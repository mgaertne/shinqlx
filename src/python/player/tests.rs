use core::sync::atomic::Ordering;

use pretty_assertions::assert_eq;
use pyo3::exceptions::{PyEnvironmentError, PyKeyError, PyTypeError, PyValueError};
use pyo3::types::{IntoPyDict, PyBool, PyInt, PyString};
use pyo3::{IntoPyObjectExt, intern};
use rstest::rstest;

use super::{NonexistentPlayerError, PlayerMethods};
use crate::composition;
use crate::domain::entity_control::EntityChange;
use crate::domain::entity_control::memory::EntityCall;
use crate::domain::permission_levels::memory::MemoryPermissionLevels;
use crate::domain::player_control::PlayerChange;
use crate::domain::players::{PlayerCondition, PlayerStateView, PlayerStatsView, Weapon};
use crate::engine::types::{
    CS_PLAYERS, clientState_t, meansOfDeath_t, privileges_t, team_t, weapon_t,
};
use crate::python::prelude::*;
use crate::python::{
    Flight, Holdable, PlayerInfo, PlayerState, PlayerStats, Powerups, Vector3, Weapons,
    pyshinqlx_test_support,
};
use crate::test_prelude::*;

#[test]
#[serial]
fn pyconstructor_with_empty_playerinfo() {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, clientState_t::CS_CONNECTED.0, "", 1234567890)
            .with_entity(
                2,
                "UnnamedPlayer",
                team_t::TEAM_SPECTATOR.0,
                privileges_t::PRIV_NONE.0,
            ),
    );
    let result = Player::py_new(2, None);
    assert_eq!(
        result.expect("result was not OK"),
        Player {
            name: "UnnamedPlayer".to_string().into(),
            player_info: PlayerInfo {
                name: "UnnamedPlayer".to_string(),
                ..pyshinqlx_test_support::default_test_player_info()
            }
            .into(),
            ..pyshinqlx_test_support::default_test_player()
        }
    );
}

#[test]
fn player_from_player_info_with_empty_name_uses_the_userinfo_name() {
    let player = Player::from(PlayerInfo {
        userinfo: r"\name\UnnamedPlayer".to_string(),
        ..pyshinqlx_test_support::default_test_player_info()
    });

    assert_eq!(*player.name.read(), "UnnamedPlayer");
    assert_eq!(
        player.id,
        pyshinqlx_test_support::default_test_player_info().client_id
    );
}

#[test]
fn pyconstructor_with_empty_name() {
    let result = Player::py_new(
        2,
        Some(PlayerInfo {
            userinfo: r"\name\UnnamedPlayer".to_string(),
            ..pyshinqlx_test_support::default_test_player_info()
        }),
    );
    assert_eq!(
        result.expect("result was not OK"),
        Player {
            player_info: PlayerInfo {
                userinfo: r"\name\UnnamedPlayer".to_string(),
                ..pyshinqlx_test_support::default_test_player_info()
            }
            .into(),
            user_info: r"\name\UnnamedPlayer".to_string(),
            name: "UnnamedPlayer".to_string().into(),
            ..pyshinqlx_test_support::default_test_player()
        }
    );
}

#[test]
fn pyconstructor_with_empty_name_and_no_name_in_userinfo() {
    let result = Player::py_new(2, Some(pyshinqlx_test_support::default_test_player_info()));
    assert_eq!(
        result.expect("result was not OK"),
        pyshinqlx_test_support::default_test_player()
    );
}

#[test]
fn pyconstructor_with_nonempty_playerinfo() {
    let result = Player::py_new(
        2,
        Some(PlayerInfo {
            name: "UnnamedPlayer".to_string(),
            ..pyshinqlx_test_support::default_test_player_info()
        }),
    );
    assert_eq!(
        result.expect("result was not OK"),
        Player {
            name: "UnnamedPlayer".to_string().into(),
            player_info: PlayerInfo {
                name: "UnnamedPlayer".to_string(),
                ..pyshinqlx_test_support::default_test_player_info()
            }
            .into(),
            ..pyshinqlx_test_support::default_test_player()
        }
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn repr_with_all_values_set(_pyshinqlx_setup: ()) {
    let result = Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    name: "UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                name: "UnnamedPlayer".to_string().into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");
        Player::__repr__(&player)
    });
    assert_eq!(result, "Player(2:'UnnamedPlayer':1234567890)");
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn repr_with_an_invalidated_player(_pyshinqlx_setup: ()) {
    let result = Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    name: "UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                name: "UnnamedPlayer".to_string().into(),
                valid: false.into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");
        Player::__repr__(&player)
    });
    assert_eq!(result, "Player(INVALID:'UnnamedPlayer':1234567890)");
}

#[test]
fn str_returns_player_name() {
    let player = Player {
        player_info: PlayerInfo {
            name: "^1Unnamed^2Player".to_string(),
            ..pyshinqlx_test_support::default_test_player_info()
        }
        .into(),
        name: "^1Unnamed^2Player".to_string().into(),
        ..pyshinqlx_test_support::default_test_player()
    };
    assert_eq!(format!("{}", player), "^1Unnamed^2Player");
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn contains_with_invalid_player(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                valid: false.into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.contains("asdf");
        assert!(result.is_err_and(|err| err.is_instance_of::<NonexistentPlayerError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn contains_where_value_is_part_of_userinfo(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    userinfo: r"\asdf\some value".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                user_info: r"\asdf\some value".to_string(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.contains("asdf");
        assert_eq!(result.expect("result was not OK"), true);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn contains_where_value_is_not_in_userinfo(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    userinfo: r"\name\^1Unnamed^2Player".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                user_info: r"\name\^1Unnamed^2Player".to_string(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.contains("asdf");
        assert_eq!(result.expect("result was not OK"), false);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn getitem_with_invalid_player(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                valid: false.into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_item(intern!(py, "asdf"));
        assert!(result.is_err_and(|err| err.is_instance_of::<NonexistentPlayerError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn getitem_where_value_is_part_of_userinfo(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    userinfo: r"\asdf\some value".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                user_info: r"\asdf\some value".to_string(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_item(intern!(py, "asdf"));
        assert_eq!(result.expect("result was not OK").to_string(), "some value");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn getitem_where_value_is_not_in_userinfo(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    userinfo: r"\name\^1Unnamed^2Player".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                user_info: r"\name\^1Unnamed^2Player".to_string(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_item(intern!(py, "asdf"));
        assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)))
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn cvars_with_invalid_player(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                valid: false.into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_cvars();
        assert!(result.is_err_and(|err| err.is_instance_of::<NonexistentPlayerError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn cvars_where_value_is_part_of_userinfo(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    userinfo: r"\asdf\some value".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                user_info: r"\asdf\some value".to_string(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_cvars();
        assert!(
            result
                .expect("result was not OK")
                .get_item(intern!(py, "asdf"))
                .is_ok_and(|opt_value| opt_value.is_some_and(|value| value
                    .extract::<String>()
                    .expect("this should not happen")
                    == "some value"))
        )
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn player_can_be_compared_for_equality_with_other_player_in_python(_pyshinqlx_setup: ()) {
    let player_info = PlayerInfo {
        client_id: 42,
        steam_id: 1234567890,
        ..pyshinqlx_test_support::default_test_player_info()
    };
    let player_info2 = PlayerInfo {
        client_id: 42,
        steam_id: 41,
        ..pyshinqlx_test_support::default_test_player_info()
    };
    let result = Python::attach(|py| {
        py.run(
            cr#"
import shinqlx
assert(shinqlx.Player(42, player_info) == shinqlx.Player(42, player_info))
assert((shinqlx.Player(42, player_info) == shinqlx.Player(41, player_info2)) == False)
            "#,
            None,
            Some(
                &[
                    ("player_info", player_info.into_bound_py_any(py)?),
                    ("player_info2", player_info2.into_bound_py_any(py)?),
                ]
                .into_py_dict(py)?,
            ),
        )
    });
    assert!(result.is_ok());
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn player_can_be_compared_for_equality_with_steam_id_in_python(_pyshinqlx_setup: ()) {
    let player_info = PlayerInfo {
        client_id: 42,
        steam_id: 1234567890,
        ..pyshinqlx_test_support::default_test_player_info()
    };
    let result = Python::attach(|py| {
        py.run(
            cr#"
import shinqlx
assert(shinqlx.Player(42, player_info) == 1234567890)
assert((shinqlx.Player(42, player_info) == 1234567891) == False)
assert((shinqlx.Player(42, player_info) == "asdf") == False)
            "#,
            None,
            Some(&[("player_info", player_info.into_bound_py_any(py)?)].into_py_dict(py)?),
        )
    });
    assert!(result.is_ok());
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn player_can_be_compared_for_inequality_with_other_player_in_python(_pyshinqlx_setup: ()) {
    let player_info = PlayerInfo {
        client_id: 42,
        steam_id: 1234567890,
        ..pyshinqlx_test_support::default_test_player_info()
    };
    let player_info2 = PlayerInfo {
        client_id: 42,
        steam_id: 42,
        ..pyshinqlx_test_support::default_test_player_info()
    };
    let result = Python::attach(|py| {
        py.run(
            cr#"
import shinqlx
assert((shinqlx.Player(42, player_info) != shinqlx.Player(42, player_info)) == False)
assert(shinqlx.Player(42, player_info) != shinqlx.Player(41, player_info2))
            "#,
            None,
            Some(
                &[
                    ("player_info", player_info.into_bound_py_any(py)?),
                    ("player_info2", player_info2.into_bound_py_any(py)?),
                ]
                .into_py_dict(py)?,
            ),
        )
    });
    assert!(result.is_ok());
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn player_can_be_compared_for_inequality_with_steam_id_in_python(_pyshinqlx_setup: ()) {
    let player_info = PlayerInfo {
        client_id: 42,
        steam_id: 1234567890,
        ..pyshinqlx_test_support::default_test_player_info()
    };
    let result = Python::attach(|py| {
        py.run(
            cr#"
import shinqlx
assert((shinqlx.Player(42, player_info) != 1234567890) == False)
assert(shinqlx.Player(42, player_info) != 1234567891)
assert(shinqlx.Player(42, player_info) != "asdf")
            "#,
            None,
            Some(&[("player_info", player_info.into_bound_py_any(py)?)].into_py_dict(py)?),
        )
    });
    assert!(result.is_ok());
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn player_can_not_be_compared_for_larger_than(_pyshinqlx_setup: ()) {
    let player_info = PlayerInfo {
        client_id: 42,
        steam_id: 1234567890,
        ..pyshinqlx_test_support::default_test_player_info()
    };
    let player_info2 = PlayerInfo {
        client_id: 42,
        steam_id: 41,
        ..pyshinqlx_test_support::default_test_player_info()
    };

    Python::attach(|py| {
        let result = py.run(
            cr#"
import shinqlx
shinqlx.Player(42, player_info) < shinqlx.Player(42, player_info)
            "#,
            None,
            Some(
                &[
                    (
                        "player_info",
                        player_info
                            .into_bound_py_any(py)
                            .expect("this should not happen"),
                    ),
                    (
                        "player_info2",
                        player_info2
                            .into_bound_py_any(py)
                            .expect("this should not happen"),
                    ),
                ]
                .into_py_dict(py)
                .expect("this should not happen"),
            ),
        );
        assert!(result.is_err_and(|err| err.is_instance_of::<PyTypeError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn update_with_different_steam_id(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, clientState_t::CS_CONNECTED.0, "", 1234567891)
            .with_entity(
                2,
                "UnnamedPlayer",
                team_t::TEAM_SPECTATOR.0,
                privileges_t::PRIV_NONE.0,
            ),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                steam_id: 1234567890,
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.update();
        assert!(result.is_err_and(|err| err.is_instance_of::<NonexistentPlayerError>(py)));
        assert_eq!(player.get().valid.load(Ordering::Acquire), false);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn update_can_be_called_from_python(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, clientState_t::CS_CONNECTED.0, "", 1234567890)
            .with_entity(
                2,
                "UnnamedPlayer",
                team_t::TEAM_SPECTATOR.0,
                privileges_t::PRIV_NONE.0,
            ),
    );
    let player = Player {
        steam_id: 1234567890,
        ..pyshinqlx_test_support::default_test_player()
    };
    let result = Python::attach(|py| {
        py.run(
            cr#"
player.update()
assert(player._valid)
            "#,
            None,
            Some(&[("player", Bound::new(py, player)?)].into_py_dict(py)?),
        )
    });
    assert!(result.is_ok());
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn update_updates_new_player_name(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, clientState_t::CS_CONNECTED.0, "", 1234567890)
            .with_entity(
                2,
                "NewUnnamedPlayer",
                team_t::TEAM_SPECTATOR.0,
                privileges_t::PRIV_NONE.0,
            ),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                steam_id: 1234567890,
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        player.update().expect("this should not happen");
        assert_eq!(player.get().valid.load(Ordering::Acquire), true);
        assert_eq!(&*player.get().name.read(), "NewUnnamedPlayer");
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn update_updates_new_player_name_from_userinfo(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(
                2,
                clientState_t::CS_CONNECTED.0,
                r"\name\NewUnnamedPlayer",
                1234567890,
            )
            .with_entity(2, "", team_t::TEAM_SPECTATOR.0, privileges_t::PRIV_NONE.0),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                steam_id: 1234567890,
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        player.update().expect("this should not happen");
        assert_eq!(player.get().valid.load(Ordering::Acquire), true);
        assert_eq!(&*player.get().name.read(), "NewUnnamedPlayer");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn invalidate_invalidates_player(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");
        let result = player.invalidate("invalid player");
        assert_eq!(player.get().valid.load(Ordering::Acquire), false);
        assert!(result.is_err_and(|err| err.is_instance_of::<NonexistentPlayerError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_cvars_sets_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_cvars(
            &[("asdf", "qwertz"), ("name", "UnnamedPlayer")]
                .into_py_dict(py)
                .expect("this should not happen"),
        );
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_ip_where_no_ip_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_ip(), "");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_ip_for_ip_with_no_port(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\ip\127.0.0.1".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\ip\127.0.0.1".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_ip(), "127.0.0.1");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_ip_for_ip_with_port(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\ip\127.0.0.1:27666".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\ip\127.0.0.1:27666".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_ip(), "127.0.0.1");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_clan_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");
        let result = player.get_clan();
        assert_eq!(result, "");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_clan_with_no_clan_set(_pyshinqlx_setup: ()) {
    let _configstrings =
        replace_configstrings(MemoryConfigstrings::default().with((CS_PLAYERS + 2) as u16, ""));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");
        let result = player.get_clan();
        assert_eq!(result, "");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_clan_with_clan_set(_pyshinqlx_setup: ()) {
    let _configstrings = replace_configstrings(
        MemoryConfigstrings::default().with((CS_PLAYERS + 2) as u16, r"\cn\asdf"),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");
        let result = player.get_clan();
        assert_eq!(result, "asdf");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_clan_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        player.set_clan("asdf")
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_clan_with_no_clan_set(_pyshinqlx_setup: ()) {
    let configstrings = MemoryConfigstrings::default().with((CS_PLAYERS + 2) as u16, "");
    let _guard = replace_configstrings(configstrings.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        player.set_clan("clan")
    });

    let written = configstrings
        .get((CS_PLAYERS + 2) as u16)
        .expect("memory configstrings never fail");
    assert!(
        written.contains(r"\cn\clan") && written.contains(r"\xcn\clan"),
        "{written}"
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_clan_with_clan_set(_pyshinqlx_setup: ()) {
    let configstrings =
        MemoryConfigstrings::default().with((CS_PLAYERS + 2) as u16, r"\xcn\asdf\cn\asdf");
    let _guard = replace_configstrings(configstrings.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        player.set_clan("clan")
    });

    let written = configstrings
        .get((CS_PLAYERS + 2) as u16)
        .expect("memory configstrings never fail");
    assert!(
        written.contains(r"\cn\clan")
            && written.contains(r"\xcn\clan")
            && !written.contains(r"\cn\asdf")
            && !written.contains(r"\xcn\asdf"),
        "{written}"
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_name_for_color_terminated_name(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                name: "UnnamedPlayer^7".to_string().into(),
                player_info: PlayerInfo {
                    name: "UnnamedPlayer^7".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_name(), "UnnamedPlayer^7");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_name_for_color_unterminated_name(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                name: "UnnamedPlayer".to_string().into(),
                player_info: PlayerInfo {
                    name: "UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_name(), "UnnamedPlayer^7");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_name_updated_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_name("^1Unnamed^2Player");
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\^1Unnamed^2Player""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_clean_name_returns_cleaned_name(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                name: "^7^1S^3hi^4N^10^7".to_string().into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_clean_name();
        assert_eq!(result, "ShiN0");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_qport_where_no_port_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_qport(), -1);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_qport_for_port_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\qport\27666".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\qport\27666".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_qport(), 27666);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_qport_for_invalid_port_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\qport\asdf".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\qport\asdf".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_qport(), -1);
    });
}

#[rstest]
#[case(team_t::TEAM_FREE, "free")]
#[case(team_t::TEAM_RED, "red")]
#[case(team_t::TEAM_BLUE, "blue")]
#[case(team_t::TEAM_SPECTATOR, "spectator")]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_team_for_team_t_values(
    _pyshinqlx_setup: (),
    #[case] team: team_t,
    #[case] return_value: &str,
) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    team: team.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_team().expect("result was not OK"), return_value)
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_team_for_invalid_team(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    team: 42,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert!(
            player
                .get_team()
                .is_err_and(|err| err.is_instance_of::<PyValueError>(py))
        );
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_team_with_invalid_team(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let result = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen")
            .set_team("invalid team");
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[case("red")]
#[case("RED")]
#[case("free")]
#[case("blue")]
#[case("spectator")]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_team_puts_player_on_a_specific_team(_pyshinqlx_setup: (), #[case] new_team: &str) {
    let _console = replace_console(
        MemoryConsole::default().expecting(format!("put 2 {}", new_team.to_lowercase()), 1),
    );
    Python::attach(|py| {
        let result = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen")
            .set_team(new_team);
        assert!(result.is_ok());
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_colors_where_no_colors_are_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_colors(), (0.0, 0.0));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_colors_for_colors_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\color1\42\color2\21".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\color1\42\colors2\21".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_colors(), (42.0, 21.0));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_colors_for_invalid_color1_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\color1\asdf\color2\42".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\color1\asdf\color2\42".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_colors(), (0.0, 42.0));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_colors_for_invalid_color2_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\color1\42\color2\asdf".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\color1\42\color2\asdf".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_colors(), (42.0, 0.0));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_colors_updates_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\color1\7.0\color2\5\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\color1\7.0\color2\5\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_colors((0, 3));
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer\color1\0\color2\3""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_model_when_no_model_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_model();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_model_when_model_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\model\asdf".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\model\asdf".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_model();
        assert_eq!(result.expect("result was not OK"), "asdf");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_model_updates_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\model\Anarki\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\model\Anarki\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_model("Uriel");
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer\model\Uriel""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_headmodel_when_no_headmodel_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_headmodel();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_headmodel_when_headmodel_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\headmodel\asdf".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\headmodel\asdf".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_headmodel();
        assert_eq!(result.expect("result was not OK"), "asdf");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_headmodel_updates_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\headmodel\Anarki\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\headmodel\Anarki\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_headmodel("Uriel");
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer\headmodel\Uriel""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_handicap_when_no_handicap_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_handicap();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_handicap_when_handicap_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\handicap\42".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\handicap\42".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_handicap();
        assert_eq!(result.expect("result was not OK"), "42");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_handicap_updates_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\handicap\100\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\handicap\100\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_handicap(PyString::intern(py, "50").as_any());
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer\handicap\50""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_handicap_for_unparseable_value(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\handicap\100\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\handicap\100\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_handicap(PyString::intern(py, "asdf").as_any());
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_autohop_when_no_autohop_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_autohop();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_autohop_when_autohop_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\autohop\1".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\autohop\1".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_autohop();
        assert_eq!(result.expect("result was not OK"), 1);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_autohop_when_autohop_is_disabled(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\autohop\0".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\autohop\0".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_autohop();
        assert_eq!(result.expect("result was not OK"), 0);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_autohop_when_autohop_cannot_be_parsed(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\autohop\asdf".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\autohop\asdf".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_autohop();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_autohop_updates_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\autohop\1\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\autohop\1\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_autohop(PyInt::new(py, 0i32).as_any());
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer\autohop\0""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_autohop_for_unparseable_value(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\autohop\1\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\autohop\1\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_autohop(PyString::intern(py, "asdf").as_any());
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_autoaction_when_no_autoaction_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_autoaction();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_autoaction_when_autohop_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\autoaction\1".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\autoaction\1".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_autoaction();
        assert_eq!(result.expect("result was not OK"), 1);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_autoaction_when_autoaction_is_disabled(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\autoaction\0".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\autoaction\0".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_autoaction();
        assert_eq!(result.expect("result was not OK"), 0);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_autoaction_when_autoaction_cannot_be_parsed(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\autoaction\asdf".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\autoaction\asdf".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_autoaction();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_autoaction_updates_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\autoaction\1\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\autoaction\1\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_autoaction(PyInt::new(py, 0i32).as_any());
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer\autoaction\0""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_autoaction_with_unparseable_value(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\autoaction\1\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\autoaction\1\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_autoaction(PyString::intern(py, "asdf").as_any());
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_predictitems_when_no_predictitems_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: "".to_string(),
                player_info: PlayerInfo {
                    userinfo: "".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_predictitems();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyKeyError>(py)));
    })
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_predictitems_when_predictitems_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\cg_predictitems\1".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\cg_predictitems\1".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_predictitems();
        assert_eq!(result.expect("result was not OK"), 1);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_predititems_when_predictitems_is_disabled(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\cg_predictitems\0".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\cg_predictitems\0".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_predictitems();
        assert_eq!(result.expect("result was not OK"), 0);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_predititems_when_predictitems_is_unparseable(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\cg_predictitems\asdf".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\cg_predictitems\asdf".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_predictitems();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_predictitems_updates_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\cg_predictitems\1\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\cg_predictitems\1\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_predictitems(PyInt::new(py, 0i32).as_any());
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer\cg_predictitems\0""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_predictitems_with_unparseable_value(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\cg_predictitems\1\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\cg_predictitems\1\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_predictitems(PyString::intern(py, "asdf").as_any());
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[case(clientState_t::CS_FREE, "free")]
#[case(clientState_t::CS_ZOMBIE, "zombie")]
#[case(clientState_t::CS_CONNECTED, "connected")]
#[case(clientState_t::CS_PRIMED, "primed")]
#[case(clientState_t::CS_ACTIVE, "active")]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_connection_state_for_valid_values(
    _pyshinqlx_setup: (),
    #[case] client_state: clientState_t,
    #[case] expected_value: &str,
) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    connection_state: client_state.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_connection_state();
        assert_eq!(result.expect("result was not Ok"), expected_value);
    })
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_connection_state_for_invalid_value(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    connection_state: 42,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_connection_state();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_state_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_state();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_state_for_client_without_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_state();
        assert_eq!(result.expect("result was not OK"), None);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_state_transforms_from_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_state();
        assert_eq!(
            result.expect("result was not OK"),
            Some(PlayerState {
                is_alive: true,
                position: Vector3(1, 2, 3),
                velocity: Vector3(4, 5, 6),
                health: 123,
                armor: 456,
                noclip: true,
                weapon: weapon_t::WP_NAILGUN.into(),
                weapons: Weapons(1, 1, 1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 1),
                ammo: Weapons(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15),
                powerups: Powerups(12, 34, 56, 78, 90, 24),
                holdable: Holdable::Kamikaze,
                flight: Flight(12, 34, 56, 78),
                is_chatting: true,
                is_frozen: true,
            })
        );
    });
}

#[rstest]
#[case(privileges_t::PRIV_MOD.0, Some("mod"))]
#[case(privileges_t::PRIV_ADMIN.0, Some("admin"))]
#[case(privileges_t::PRIV_ROOT.0, Some("root"))]
#[case(privileges_t::PRIV_BANNED.0, Some("banned"))]
#[case(privileges_t::PRIV_NONE.0, None)]
#[case(42, None)]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_privileges_various_values(
    _pyshinqlx_setup: (),
    #[case] privileges: i32,
    #[case] expected_value: Option<&str>,
) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    privileges,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_privileges();
        assert_eq!(result.as_deref(), expected_value);
    });
}

#[rstest]
#[case(None, & privileges_t::PRIV_NONE)]
#[case(Some("none"), & privileges_t::PRIV_NONE)]
#[case(Some("mod"), & privileges_t::PRIV_MOD)]
#[case(Some("admin"), & privileges_t::PRIV_ADMIN)]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_privileges_for_valid_values(
    _pyshinqlx_setup: (),
    #[case] opt_priv: Option<&str>,
    #[case] privileges: &'static privileges_t,
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_privileges(opt_priv);
        assert!(result.is_ok());
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Privileges(privileges.0))]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_privileges_for_invalid_string(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_privileges(Some("root"));
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_country_when_country_is_set(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\country\de".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\country\de".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.get_country();
        assert_eq!(result.expect("result was not OK"), "de");
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_country_updates_client_cvars(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, 2, "", 1234),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                user_info: r"\asdf\qwertz\country\de\name\UnnamedPlayer".to_string(),
                player_info: PlayerInfo {
                    userinfo: r"\asdf\qwertz\country\de\name\UnnamedPlayer".to_string(),
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.set_country("uk");
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Execute {
            client_id: 2,
            command: r#"userinfo "\asdf\qwertz\name\UnnamedPlayer\country\uk""#.to_owned()
        }]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_valid_for_valid_player(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                valid: true.into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_valid(), true);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_valid_for_invalid_player(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                valid: false.into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        assert_eq!(player.get_valid(), false);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_stats_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_stats();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_stats_for_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_stats(2, pyshinqlx_test_support::default_player_stats_view()),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_stats();

        assert_eq!(
            result
                .expect("result was not OK")
                .expect("result was not Some"),
            PlayerStats {
                score: 42,
                kills: 7,
                deaths: 9,
                damage_dealt: 5000,
                damage_taken: 4200,
                time: 123,
                ping: 9,
            }
        );
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_stats_for_game_entiy_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_stats();

        assert_eq!(result.expect("result was not OK"), None);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_ping_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_ping();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_ping_for_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_stats(
        2,
        PlayerStatsView {
            ping: 42,
            ..pyshinqlx_test_support::default_player_stats_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_ping();

        assert_eq!(result.expect("result was not OK"), 42);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_ping_for_game_entiy_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_ping();

        assert_eq!(result.expect("result was not OK"), 999);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn position_gathers_players_position_with_no_kwargs(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.position(false, None);
        assert!(result.is_ok_and(|value| {
            value.current().expect("result was not a Vector3") == Vector3(1, 2, 3)
        }));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn position_sets_players_position_when_provided(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            holdable: Holdable::Flight.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.position(
            false,
            Some(
                &[("x", 4), ("y", 5), ("z", 6)]
                    .into_py_dict(py)
                    .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Position([4.0, 5.0, 6.0]))]
    );
}

#[rstest]
#[case([("x", 42)], (42.0, 0.0, 0.0))]
#[case([("y", 42)], (0.0, 42.0, 0.0))]
#[case([("z", 42)], (0.0, 0.0, 42.0))]
#[cfg_attr(miri, ignore)]
#[serial]
fn position_resets_players_position_with_single_value(
    _pyshinqlx_setup: (),
    #[case] position: [(&str, i32); 1],
    #[case] expected_position: (f32, f32, f32),
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.position(
            true,
            Some(&position.into_py_dict(py).expect("this should not happen")),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(
            2,
            PlayerChange::Position([
                expected_position.0,
                expected_position.1,
                expected_position.2
            ])
        )]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn position_sets_players_position_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let _control = replace_player_control(MemoryPlayerControl::default());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.position(
            false,
            Some(
                &[("x", 4), ("y", 5), ("z", 6)]
                    .into_py_dict(py)
                    .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            false
        );
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn velocity_gathers_players_velocity_with_no_kwargs(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            velocity: (1.0, 2.0, 3.0),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.velocity(false, None);
        assert!(result.is_ok_and(|value| {
            value.current().expect("result was not a Vector3") == Vector3(1, 2, 3)
        }));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn velocity_sets_players_velocity_when_provided(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            holdable: Holdable::Flight.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.velocity(
            false,
            Some(
                &[("x", 4), ("y", 5), ("z", 6)]
                    .into_py_dict(py)
                    .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Velocity([4.0, 5.0, 6.0]))]
    );
}

#[rstest]
#[case([("x", 42)], (42.0, 0.0, 0.0))]
#[case([("y", 42)], (0.0, 42.0, 0.0))]
#[case([("z", 42)], (0.0, 0.0, 42.0))]
#[cfg_attr(miri, ignore)]
#[serial]
fn velocity_resets_players_veloity_with_single_value(
    _pyshinqlx_setup: (),
    #[case] velocity: [(&str, i32); 1],
    #[case] expected_velocity: (f32, f32, f32),
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.velocity(
            true,
            Some(&velocity.into_py_dict(py).expect("this should not happen")),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(
            2,
            PlayerChange::Velocity([
                expected_velocity.0,
                expected_velocity.1,
                expected_velocity.2
            ])
        )]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn velocity_sets_players_velocity_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let _control = replace_player_control(MemoryPlayerControl::default());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.velocity(
            false,
            Some(
                &[("x", 4), ("y", 5), ("z", 6)]
                    .into_py_dict(py)
                    .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            false
        );
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapons_gathers_players_weapons_with_no_kwargs(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            weapons: [1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1],
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapons(false, None);
        assert!(result.is_ok_and(|value| {
            value.current().expect("result was not Weapons")
                == Weapons(1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1)
        }));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapons_sets_players_weapons_when_provided(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            holdable: Holdable::Flight.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapons(
            false,
            Some(
                &[
                    ("g", true),
                    ("mg", false),
                    ("sg", true),
                    ("gl", false),
                    ("rl", true),
                    ("lg", false),
                    ("rg", true),
                    ("pg", false),
                    ("bfg", true),
                    ("gh", false),
                    ("ng", true),
                    ("pl", false),
                    ("cg", true),
                    ("hmg", false),
                    ("hands", true),
                ]
                .into_py_dict(py)
                .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(
            2,
            PlayerChange::Weapons([1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1])
        )]
    );
}

#[rstest]
#[case([("g", 1)], [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("mg", 1)], [0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("sg", 1)], [0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("gl", 1)], [0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("rl", 1)], [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("lg", 1)], [0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("rg", 1)], [0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("pg", 1)], [0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0])]
#[case([("bfg", 1)], [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0])]
#[case([("gh", 1)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0])]
#[case([("ng", 1)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0])]
#[case([("pl", 1)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0])]
#[case([("cg", 1)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0])]
#[case([("hmg", 1)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0])]
#[case([("hands", 1)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapons_resets_players_weapons_with_single_value(
    _pyshinqlx_setup: (),
    #[case] weapons: [(&str, i32); 1],
    #[case] expected_weapons: [i32; 15],
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapons(
            true,
            Some(&weapons.into_py_dict(py).expect("this should not happen")),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Weapons(expected_weapons))]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapons_sets_players_weapons_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let _control = replace_player_control(MemoryPlayerControl::default());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapons(
            false,
            Some(
                &[
                    ("g", true),
                    ("mg", false),
                    ("sg", true),
                    ("gl", false),
                    ("rl", true),
                    ("lg", false),
                    ("rg", true),
                    ("pg", false),
                    ("bfg", true),
                    ("gh", false),
                    ("ng", true),
                    ("pl", false),
                    ("cg", true),
                    ("hmg", false),
                    ("hands", true),
                ]
                .into_py_dict(py)
                .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            false
        );
    });
}

#[rstest]
#[case(weapon_t::WP_GAUNTLET)]
#[case(weapon_t::WP_MACHINEGUN)]
#[case(weapon_t::WP_SHOTGUN)]
#[case(weapon_t::WP_GRENADE_LAUNCHER)]
#[case(weapon_t::WP_ROCKET_LAUNCHER)]
#[case(weapon_t::WP_LIGHTNING)]
#[case(weapon_t::WP_RAILGUN)]
#[case(weapon_t::WP_PLASMAGUN)]
#[case(weapon_t::WP_BFG)]
#[case(weapon_t::WP_GRAPPLING_HOOK)]
#[case(weapon_t::WP_NAILGUN)]
#[case(weapon_t::WP_PROX_LAUNCHER)]
#[case(weapon_t::WP_CHAINGUN)]
#[case(weapon_t::WP_HMG)]
#[case(weapon_t::WP_HANDS)]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapon_gets_currently_held_weapon(_pyshinqlx_setup: (), #[case] weapon: weapon_t) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            weapon: Weapon::from_code(weapon.into()),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapon(None);
        assert_eq!(
            result
                .expect("result was not Ok")
                .current()
                .expect("result was not an integer"),
            weapon as i32
        )
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapon_gets_currently_held_weapon_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapon(None);
        assert_eq!(
            result
                .expect("result was not Ok")
                .current()
                .expect("result was not an integer"),
            weapon_t::WP_HANDS as i32
        )
    });
}

#[rstest]
#[case("g", weapon_t::WP_GAUNTLET)]
#[case("mg", weapon_t::WP_MACHINEGUN)]
#[case("sg", weapon_t::WP_SHOTGUN)]
#[case("gl", weapon_t::WP_GRENADE_LAUNCHER)]
#[case("rl", weapon_t::WP_ROCKET_LAUNCHER)]
#[case("lg", weapon_t::WP_LIGHTNING)]
#[case("rg", weapon_t::WP_RAILGUN)]
#[case("pg", weapon_t::WP_PLASMAGUN)]
#[case("bfg", weapon_t::WP_BFG)]
#[case("gh", weapon_t::WP_GRAPPLING_HOOK)]
#[case("ng", weapon_t::WP_NAILGUN)]
#[case("pl", weapon_t::WP_PROX_LAUNCHER)]
#[case("cg", weapon_t::WP_CHAINGUN)]
#[case("hmg", weapon_t::WP_HMG)]
#[case("hands", weapon_t::WP_HANDS)]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapon_sets_players_weapon_from_str(
    _pyshinqlx_setup: (),
    #[case] weapon_str: &str,
    #[case] expected_weapon: weapon_t,
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapon(Some(PyString::intern(py, weapon_str).into_any()));
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Weapon(expected_weapon as i32))]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapon_sets_players_weapon_from_invalid_str(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapon(Some(PyString::intern(py, "invalid weapon").into_any()));
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[case(1, weapon_t::WP_GAUNTLET)]
#[case(2, weapon_t::WP_MACHINEGUN)]
#[case(3, weapon_t::WP_SHOTGUN)]
#[case(4, weapon_t::WP_GRENADE_LAUNCHER)]
#[case(5, weapon_t::WP_ROCKET_LAUNCHER)]
#[case(6, weapon_t::WP_LIGHTNING)]
#[case(7, weapon_t::WP_RAILGUN)]
#[case(8, weapon_t::WP_PLASMAGUN)]
#[case(9, weapon_t::WP_BFG)]
#[case(10, weapon_t::WP_GRAPPLING_HOOK)]
#[case(11, weapon_t::WP_NAILGUN)]
#[case(12, weapon_t::WP_PROX_LAUNCHER)]
#[case(13, weapon_t::WP_CHAINGUN)]
#[case(14, weapon_t::WP_HMG)]
#[case(15, weapon_t::WP_HANDS)]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapon_sets_players_weapon_from_int(
    _pyshinqlx_setup: (),
    #[case] weapon_index: i32,
    #[case] expected_weapon: weapon_t,
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapon(Some(PyInt::new(py, weapon_index).into_any()));
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Weapon(expected_weapon as i32))]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn weapon_sets_players_weapon_from_invalid_int(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.weapon(Some(PyInt::new(py, 42i32).into_any()));
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn ammo_gathers_players_ammo_with_no_kwargs(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.ammo(false, None);
        assert!(result.is_ok_and(|value| {
            value.current().expect("result was not Weapons")
                == Weapons(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15)
        }));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn ammo_sets_players_ammo_when_provided(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            holdable: Holdable::Flight.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.ammo(
            false,
            Some(
                &[
                    ("g", 1),
                    ("mg", 2),
                    ("sg", 3),
                    ("gl", 4),
                    ("rl", 5),
                    ("lg", 6),
                    ("rg", 7),
                    ("pg", 8),
                    ("bfg", 9),
                    ("gh", 10),
                    ("ng", 11),
                    ("pl", 12),
                    ("cg", 13),
                    ("hmg", 14),
                    ("hands", 15),
                ]
                .into_py_dict(py)
                .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(
            2,
            PlayerChange::Ammos([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15])
        )]
    );
}

#[rstest]
#[case([("g", 42)], [42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("mg", 42)], [0, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("sg", 42)], [0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("gl", 42)], [0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("rl", 42)], [0, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("lg", 42)], [0, 0, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("rg", 42)], [0, 0, 0, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 0])]
#[case([("pg", 42)], [0, 0, 0, 0, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0])]
#[case([("bfg", 42)], [0, 0, 0, 0, 0, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0])]
#[case([("gh", 42)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 42, 0, 0, 0, 0, 0])]
#[case([("ng", 42)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 42, 0, 0, 0, 0])]
#[case([("pl", 42)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 42, 0, 0, 0])]
#[case([("cg", 42)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 42, 0, 0])]
#[case([("hmg", 42)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 42, 0])]
#[case([("hands", 42)], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 42])]
#[cfg_attr(miri, ignore)]
#[serial]
fn ammo_resets_players_ammos_with_single_value(
    _pyshinqlx_setup: (),
    #[case] ammos: [(&str, i32); 1],
    #[case] expected_ammos: [i32; 15],
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.ammo(
            true,
            Some(&ammos.into_py_dict(py).expect("this should not happen")),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Ammos(expected_ammos))]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn ammo_sets_players_ammo_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let _control = replace_player_control(MemoryPlayerControl::default());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.ammo(
            false,
            Some(
                &[
                    ("g", 1),
                    ("mg", 2),
                    ("sg", 3),
                    ("gl", 4),
                    ("rl", 5),
                    ("lg", 6),
                    ("rg", 7),
                    ("pg", 8),
                    ("bfg", 9),
                    ("gh", 10),
                    ("ng", 11),
                    ("pl", 12),
                    ("cg", 13),
                    ("hmg", 14),
                    ("hands", 15),
                ]
                .into_py_dict(py)
                .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            false
        );
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn powerups_gathers_players_powerups_with_no_kwargs(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            powerups: [1000, 2000, 3000, 4000, 5000, 6000],
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.powerups(false, None);
        assert!(result.is_ok_and(|value| {
            value.current().expect("result was not a Powerups")
                == Powerups(1000, 2000, 3000, 4000, 5000, 6000)
        }));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn powerups_sets_players_powerups_when_provided(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            holdable: Holdable::Flight.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.powerups(
            false,
            Some(
                &[
                    ("quad", 6.5),
                    ("battlesuit", 5.0),
                    ("haste", 4.25),
                    ("invisibility", 3.0),
                    ("regeneration", 2.125),
                    ("invulnerability", 1.0),
                ]
                .into_py_dict(py)
                .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(
            2,
            PlayerChange::Powerups([6500, 5000, 4250, 3000, 2125, 1000])
        )]
    );
}

#[rstest]
#[case([("quad", 42)], [42000, 0, 0, 0, 0, 0])]
#[case([("battlesuit", 42)], [0, 42000, 0, 0, 0, 0])]
#[case([("haste", 42)], [0, 0, 42000, 0, 0, 0])]
#[case([("invisibility", 42)], [0, 0, 0, 42000, 0, 0])]
#[case([("regeneration", 42)], [0, 0, 0, 0, 42000, 0])]
#[case([("invulnerability", 42)], [0, 0, 0, 0, 0, 42000])]
#[cfg_attr(miri, ignore)]
#[serial]
fn powerups_resets_players_powerups_with_single_value(
    _pyshinqlx_setup: (),
    #[case] powerups: [(&str, i32); 1],
    #[case] expected_powerups: [i32; 6],
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.powerups(
            true,
            Some(&powerups.into_py_dict(py).expect("this should not happen")),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Powerups(expected_powerups))]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn powerups_sets_players_powerups_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let _control = replace_player_control(MemoryPlayerControl::default());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.powerups(
            false,
            Some(
                &[
                    ("quad", 6),
                    ("battlesuit", 5),
                    ("haste", 4),
                    ("invisibility", 3),
                    ("regeneration", 2),
                    ("invulnerability", 1),
                ]
                .into_py_dict(py)
                .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            false
        );
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_holdable_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_holdable();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[case(Holdable::None, None)]
#[case(Holdable::Teleporter, Some("teleporter"))]
#[case(Holdable::MedKit, Some("medkit"))]
#[case(Holdable::Flight, Some("flight"))]
#[case(Holdable::Kamikaze, Some("kamikaze"))]
#[case(Holdable::Portal, Some("portal"))]
#[case(Holdable::Invulnerability, Some("invulnerability"))]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_holdable_with_various_values(
    _pyshinqlx_setup: (),
    #[case] holdable: Holdable,
    #[case] expected_result: Option<&str>,
) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            holdable: holdable.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_holdable();
        assert_eq!(
            result.expect("result was not Ok").as_deref(),
            expected_result
        );
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_holdable_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_holdable(Some("kamikaze"));
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)))
    });
}

#[rstest]
#[case("unknown")]
#[case("asdf")]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_holdable_for_unknown_values(_pyshinqlx_setup: (), #[case] invalid_str: &str) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_holdable(Some(invalid_str));
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)))
    });
}

#[rstest]
#[case(None, Holdable::None)]
#[case(Some("none"), Holdable::None)]
#[case(Some("teleporter"), Holdable::Teleporter)]
#[case(Some("medkit"), Holdable::MedKit)]
#[case(Some("kamikaze"), Holdable::Kamikaze)]
#[case(Some("portal"), Holdable::Portal)]
#[case(Some("invulnerability"), Holdable::Invulnerability)]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_holdable_for_various_values(
    _pyshinqlx_setup: (),
    #[case] new_holdable: Option<&str>,
    #[case] expected_holdable: Holdable,
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_holdable(new_holdable);
        assert!(result.is_ok());
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Holdable(i32::from(expected_holdable)))]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_holdable_for_flight(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_holdable(Some("flight"));
        assert!(result.is_ok());
    });
    assert_eq!(
        control.applied(),
        [
            (2, PlayerChange::Holdable(i32::from(Holdable::Flight))),
            (2, PlayerChange::Flight([16_000, 16_000, 1_200, 0]))
        ]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn drop_holdable_when_player_holds_one(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.drop_holdable();
        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), [(2, PlayerChange::DropHoldable)]);
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn flight_gathers_players_flight_parameters_with_no_kwargs(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            flight_fuel: 1,
            flight_max_fuel: 2,
            flight_thrust: 3,
            flight_refuel: 4,
            holdable: Holdable::Flight.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.flight(false, None);
        assert!(result.is_ok_and(|value| {
            value.current().expect("result was not a Flight") == Flight(1, 2, 3, 4)
        }));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn flight_sets_players_flight_when_provided(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            holdable: Holdable::Flight.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.flight(
            false,
            Some(
                &[("fuel", 5), ("max_fuel", 6), ("thrust", 7), ("refuel", 8)]
                    .into_py_dict(py)
                    .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(control.applied(), [(2, PlayerChange::Flight([5, 6, 7, 8]))]);
}

#[rstest]
#[case([("fuel", 42)], Flight(42, 16_000, 1_200, 0))]
#[case([("max_fuel", 42)], Flight(16_000, 42, 1_200, 0))]
#[case([("thrust", 42)], Flight(16_000, 16_000, 42, 0))]
#[case([("refuel", 42)], Flight(16_000, 16_000, 1_200, 42))]
#[cfg_attr(miri, ignore)]
#[serial]
fn flight_resets_players_flight_with_single_value(
    _pyshinqlx_setup: (),
    #[case] flight_opts: [(&str, i32); 1],
    #[case] expected_flight: Flight,
) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            holdable: Holdable::Flight.into(),
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.flight(
            true,
            Some(
                &flight_opts
                    .into_py_dict(py)
                    .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            true
        );
    });
    assert_eq!(
        control.applied(),
        [(
            2,
            PlayerChange::Flight([
                expected_flight.0,
                expected_flight.1,
                expected_flight.2,
                expected_flight.3
            ])
        )]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn flight_sets_players_flight_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let _control = replace_player_control(MemoryPlayerControl::default());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.flight(
            false,
            Some(
                &[("fuel", 5), ("max_fuel", 6), ("refuel", 8), ("thrust", 7)]
                    .into_py_dict(py)
                    .expect("this should not happen"),
            ),
        );
        assert_eq!(
            result
                .expect("result was not Ok")
                .written()
                .expect("result was not a bool value"),
            false
        );
    });
}

#[rstest]
#[case(true)]
#[case(false)]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_noclip_returns_players_noclip_state(_pyshinqlx_setup: (), #[case] noclip_state: bool) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        pyshinqlx_test_support::player_state_view_with(PlayerCondition::NOCLIP, noclip_state),
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_noclip();
        assert_eq!(result.expect("result was not Ok"), noclip_state.to_owned());
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_noclip_for_player_without_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_noclip();
        assert_eq!(result.expect("result was not Ok"), false);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_noclip_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_noclip();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[case(true)]
#[case(false)]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_noclip_set_players_noclip_value_by_bool(_pyshinqlx_setup: (), #[case] noclip_value: bool) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_noclip(PyBool::new(py, noclip_value).to_owned().as_any());

        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), [(2, PlayerChange::Noclip(noclip_value))]);
}

#[rstest]
#[case(42, true)]
#[case(0, false)]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_noclip_set_players_noclip_value_by_integer(
    _pyshinqlx_setup: (),
    #[case] noclip_value: i32,
    #[case] expected_noclip: bool,
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_noclip(PyInt::new(py, noclip_value).as_any());

        assert!(result.is_ok());
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Noclip(expected_noclip))]
    );
}

#[rstest]
#[case("asdf", true)]
#[case("", false)]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_noclip_set_players_noclip_value_by_string(
    _pyshinqlx_setup: (),
    #[case] noclip_value: &'static str,
    #[case] expected_noclip: bool,
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_noclip(PyString::intern(py, noclip_value).as_any());

        assert!(result.is_ok());
    });
    assert_eq!(
        control.applied(),
        [(2, PlayerChange::Noclip(expected_noclip))]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_noclip_set_players_noclip_value_by_none(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_noclip(py.None().bind(py));

        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), [(2, PlayerChange::Noclip(false))]);
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_health_returns_players_health_state(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            health: 42,
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_health();
        assert_eq!(result.expect("result was not Ok"), 42);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_health_for_player_without_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_health();
        assert_eq!(result.expect("result was not Ok"), 0);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_health_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_health();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_health_set_players_health(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_health(666);
        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), [(2, PlayerChange::Health(666))]);
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_armor_returns_players_armor_state(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        PlayerStateView {
            armor: 42,
            ..pyshinqlx_test_support::default_player_state_view()
        },
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_armor();
        assert_eq!(result.expect("result was not Ok"), 42);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_armor_for_player_without_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_health();
        assert_eq!(result.expect("result was not Ok"), 0);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_armor_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_armor();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_armor_set_players_armor(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_armor(666);

        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), [(2, PlayerChange::Armor(666))]);
}

#[rstest]
#[case(true)]
#[case(false)]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_alive_returns_players_is_alive_state(_pyshinqlx_setup: (), #[case] is_alive: bool) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        pyshinqlx_test_support::player_state_view_with(PlayerCondition::ALIVE, is_alive),
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_alive();
        assert_eq!(result.expect("result was not Ok"), is_alive);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_alive_for_player_without_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_alive();
        assert_eq!(result.expect("result was not Ok"), false);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_alive_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_alive();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_is_alive_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_alive();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_is_alive_for_alive_player_with_false(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        pyshinqlx_test_support::player_state_view_with(PlayerCondition::ALIVE, true),
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_is_alive(false);
        assert!(result.is_ok());
    });
    assert_eq!(
        control.applied(),
        [
            (2, PlayerChange::Health(0)),
            (2, PlayerChange::Event(PlayerEvent::Death)),
        ]
    );
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_is_alive_for_dead_player_with_false(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        pyshinqlx_test_support::player_state_view_with(PlayerCondition::ALIVE, false),
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_is_alive(false);
        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), []);
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_is_alive_for_alive_player_with_true(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        pyshinqlx_test_support::player_state_view_with(PlayerCondition::ALIVE, true),
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_is_alive(true);
        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), []);
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_is_alive_for_dead_player_with_true(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        pyshinqlx_test_support::player_state_view_with(PlayerCondition::ALIVE, false),
    ));
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_is_alive(true);
        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), [(2, PlayerChange::Spawn)]);
}

#[rstest]
#[case(true)]
#[case(false)]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_frozen_returns_players_is_frozen_state(_pyshinqlx_setup: (), #[case] is_frozen: bool) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        pyshinqlx_test_support::player_state_view_with(PlayerCondition::FROZEN, is_frozen),
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_frozen();
        assert_eq!(result.expect("result was not Ok"), is_frozen);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_frozen_for_player_without_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_frozen();
        assert_eq!(result.expect("result was not Ok"), false);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_frozen_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_frozen();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[case(true)]
#[case(false)]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_chatting_returns_players_is_chatting_state(
    _pyshinqlx_setup: (),
    #[case] is_chatting: bool,
) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_state(
        2,
        pyshinqlx_test_support::player_state_view_with(PlayerCondition::CHATTING, is_chatting),
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_chatting();
        assert_eq!(result.expect("result was not Ok"), is_chatting);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_chatting_for_player_without_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_chatting();
        assert_eq!(result.expect("result was not Ok"), false);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_is_chatting_with_no_main_engine(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_is_chatting();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_score_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_score();
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_score_for_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_stats(2, pyshinqlx_test_support::default_player_stats_view()),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_score();
        assert_eq!(result.expect("result was not OK"), 42);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_score_for_game_entiy_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_score();
        assert_eq!(result.expect("result was not OK"), 0);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_score_when_main_engine_not_initialized(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_score(42);
        assert!(result.is_err_and(|err| err.is_instance_of::<PyEnvironmentError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_score_for_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_score(42);
        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), [(2, PlayerChange::Score(42))]);
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_score_for_game_entiy_with_no_game_client(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let control = MemoryPlayerControl::default();
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.set_score(42);
        assert!(result.is_ok());
    });
    assert_eq!(control.applied(), []);
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_channel_returns_tell_channel(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.get_channel();
        assert!(result.is_some());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn center_print_sends_center_print_server_command(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.center_print("asdf");
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::ServerCommand {
            client_id: Some(2),
            command: "cp \"asdf\"".to_owned()
        }]
    );
}

#[rstest]
#[case("play_sound", "sound/vo/midair.ogg", "playSound sound/vo/midair.ogg")]
#[case("play_music", "music/sonic1.ogg", "playMusic music/sonic1.ogg")]
#[serial]
#[cfg_attr(miri, ignore)]
fn a_player_plays_a_sound_or_music_to_itself(
    _pyshinqlx_setup: (),
    #[case] method: &str,
    #[case] path: &str,
    #[case] expected: &str,
) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let played = match method {
            "play_sound" => Player::play_sound(&player, path),
            _ => Player::play_music(&player, path),
        };
        assert!(played.is_ok_and(|value| value));
        assert!(!Player::play_sound(&player, "").expect("the empty path is not played"));
        assert!(!Player::play_music(&player, "").expect("the empty path is not played"));
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::ServerCommand {
            client_id: Some(2),
            command: expected.to_owned()
        }]
    );
}

#[rstest]
#[case("stop_sound", "clearSounds")]
#[case("stop_music", "stopMusic")]
#[serial]
#[cfg_attr(miri, ignore)]
fn a_player_stops_the_sound_or_music_it_hears(
    _pyshinqlx_setup: (),
    #[case] method: &str,
    #[case] expected: &str,
) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let stopped = match method {
            "stop_sound" => Player::stop_sound(&player),
            _ => Player::stop_music(&player),
        };
        assert!(stopped.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::ServerCommand {
            client_id: Some(2),
            command: expected.to_owned()
        }]
    );
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
fn a_bot_says_so(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_client(2, crate::domain::players::CLIENT_ACTIVE, "", 1234)
            .with_bot(2),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        assert!(Player::get_is_bot(&player).is_ok_and(|is_bot| is_bot));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
fn a_player_over_the_network_is_no_bot(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        assert!(Player::get_is_bot(&player).is_ok_and(|is_bot| !is_bot));
    });
}

#[rstest]
#[case(1_234_567_890, 5)]
#[case(1, 3)]
#[serial]
#[cfg_attr(miri, ignore)]
fn the_permission_is_the_level_of_the_owner_or_of_the_database(
    _pyshinqlx_setup: (),
    #[case] owner: i64,
    #[case] expected: i32,
) {
    let _levels = composition::replace_permission_levels(
        MemoryPermissionLevels::default()
            .with_owner(owner)
            .with_level(1_234_567_890, 3),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        assert_eq!(Player::get_permission(&player), expected);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
fn a_player_that_nobody_gave_a_level_has_none(_pyshinqlx_setup: ()) {
    let _levels = composition::replace_permission_levels(MemoryPermissionLevels::default());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        assert_eq!(Player::get_permission(&player), 0);
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn tell_with_no_keywords(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.tell("asdf", None);
        assert!(result.is_ok());

        let _ = pyshinqlx_test_support::run_all_frame_tasks(py);
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::ServerCommand {
            client_id: Some(2),
            command: "print \"asdf\n\"\n".to_owned()
        }]
    );
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn tell_can_be_called_from_python(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.call_method1("tell", ("asdf",));
        assert!(result.is_ok());

        let _ = pyshinqlx_test_support::run_all_frame_tasks(py);
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::ServerCommand {
            client_id: Some(2),
            command: "print \"asdf\n\"\n".to_owned()
        }]
    );
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn tell_with_limit_keyword(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    connection_state: clientState_t::CS_ACTIVE.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.tell(
            "These are four lines",
            Some(
                &[("limit", 5)]
                    .into_py_dict(py)
                    .expect("this should not happen"),
            ),
        );
        assert!(result.is_ok());

        let _ = pyshinqlx_test_support::run_all_frame_tasks(py);
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::ServerCommand {
            client_id: Some(2),
            command: "print \"These \nare \nfour \nlines\n\"\n".to_owned()
        }]
    );
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn tell_with_delimiter_keyword(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    connection_state: clientState_t::CS_ACTIVE.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.tell(
            "These_are_four_lines",
            Some(
                &[
                    ("limit", PyInt::new(py, 5i32).into_any()),
                    ("delimiter", PyString::intern(py, "_").into_any()),
                ]
                .into_py_dict(py)
                .expect("this should not happen"),
            ),
        );
        assert!(result.is_ok());

        let _ = pyshinqlx_test_support::run_all_frame_tasks(py);
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::ServerCommand {
            client_id: Some(2),
            command: "print \"These_\nare_\nfour_\nlines\n\"\n".to_owned()
        }]
    );
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn kick_kicks_player(_pyshinqlx_setup: ()) {
    let clients = MemoryClientCommands::default().with_client(2);
    let _clients = replace_client_commands(clients.clone());
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16).with_client(
        2,
        crate::domain::players::CLIENT_ACTIVE,
        "",
        1234,
    ));
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                player_info: PlayerInfo {
                    connection_state: clientState_t::CS_ACTIVE.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.kick("you stink, go away!");
        assert!(result.is_ok());
    });
    assert_eq!(
        clients.calls(),
        [crate::domain::client_commands::ClientCall::Drop {
            client_id: 2,
            reason: "you stink, go away!".to_owned()
        }]
    );
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn ban_bans_player(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("ban 2", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.ban();
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn tempban_tempbans_player(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("tempban 2", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.tempban();
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn addadmin_adds_player_to_admins(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("addadmin 2", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.addadmin();
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn addmod_adds_player_to_mods(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("addmod 2", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.addmod();
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn demote_demotes_player(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("demote 2", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.demote();
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn mute_mutes_player(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("mute 2", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.mute();
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn unmute_unmutes_player(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("unmute 2", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.unmute();
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn put_with_invalid_team(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.put("invalid team");
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[case("red")]
#[case("RED")]
#[case("free")]
#[case("blue")]
#[case("spectator")]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn put_put_player_on_a_specific_team(_pyshinqlx_setup: (), #[case] new_team: &str) {
    let _console = replace_console(
        MemoryConsole::default().expecting(format!("put 2 {}", new_team.to_lowercase()), 1),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.put(new_team);
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn addscore_adds_score_to_player(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("addscore 2 42", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.addscore(42);
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn switch_with_player_on_same_team(_pyshinqlx_setup: ()) {
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                id: 2,
                player_info: PlayerInfo {
                    team: team_t::TEAM_SPECTATOR.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");
        let other_player = Bound::new(
            py,
            Player {
                id: 1,
                player_info: PlayerInfo {
                    team: team_t::TEAM_SPECTATOR.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.switch(&other_player);
        assert!(result.is_err_and(|err| err.is_instance_of::<PyValueError>(py)));
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn switch_with_player_on_different_team(_pyshinqlx_setup: ()) {
    let _console = replace_console(
        MemoryConsole::default()
            .expecting("put 2 blue", 1)
            .expecting("put 1 red", 1),
    );
    Python::attach(|py| {
        let player = Bound::new(
            py,
            Player {
                id: 2,
                player_info: PlayerInfo {
                    team: team_t::TEAM_RED.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");
        let other_player = Bound::new(
            py,
            Player {
                id: 1,
                player_info: PlayerInfo {
                    team: team_t::TEAM_BLUE.0,
                    ..pyshinqlx_test_support::default_test_player_info()
                }
                .into(),
                ..pyshinqlx_test_support::default_test_player()
            },
        )
        .expect("this should not happen");

        let result = player.switch(&other_player);
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn slap_slaps_player(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("slap 2 42", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.slap(42);
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn slay_slays_player(_pyshinqlx_setup: ()) {
    let _console = replace_console(MemoryConsole::default().expecting("slay 2", 1));
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.slay();
        assert!(result.is_ok());
    });
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn slay_with_mod_slays_with_mod(_pyshinqlx_setup: ()) {
    let _players = replace_players(MemoryPlayers::default().with_max_clients(16));
    let control = MemoryEntityControl::default().with_entity(2);
    let _control = replace_entity_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = player.slay_with_mod(meansOfDeath_t::MOD_PROXIMITY_MINE as i32);
        assert!(result.is_ok());
    });
    assert_eq!(
        control.calls(),
        [EntityCall::Change(
            2,
            EntityChange::Slay(meansOfDeath_t::MOD_PROXIMITY_MINE as i32)
        )]
    );
}

#[rstest]
#[serial]
#[cfg_attr(miri, ignore)]
#[serial]
fn all_players_for_existing_clients(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(3)
            .with_client(0, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
            .with_client(1, crate::domain::players::CLIENT_FREE, "asdf", 1234)
            .with_client(2, crate::domain::players::CLIENT_ACTIVE, "asdf", 1234)
            .with_entity(0, "Mocked Player", team_t::TEAM_RED.0, 0)
            .with_entity(1, "Mocked Player", team_t::TEAM_RED.0, 0)
            .with_entity(2, "Mocked Player", team_t::TEAM_RED.0, 0),
    );
    let all_players = Python::attach(|py| Player::all_players(&py.get_type::<Player>()));
    assert_eq!(
        all_players.expect("result was not ok"),
        vec![
            Player {
                valid: true.into(),
                id: 0,
                player_info: PlayerInfo {
                    client_id: 0,
                    name: "Mocked Player".to_string(),
                    connection_state: clientState_t::CS_ACTIVE.0,
                    userinfo: "asdf".to_string(),
                    steam_id: 1234,
                    team: team_t::TEAM_RED.0,
                    privileges: 0,
                }
                .into(),
                name: "Mocked Player".to_string().into(),
                steam_id: 1234,
                user_info: "asdf".to_string(),
            },
            Player {
                valid: true.into(),
                id: 2,
                player_info: PlayerInfo {
                    client_id: 2,
                    name: "Mocked Player".to_string(),
                    connection_state: clientState_t::CS_ACTIVE.0,
                    userinfo: "asdf".to_string(),
                    steam_id: 1234,
                    team: team_t::TEAM_RED.0,
                    privileges: 0,
                }
                .into(),
                name: "Mocked Player".to_string().into(),
                steam_id: 1234,
                user_info: "asdf".to_string(),
            },
        ]
    );
}

#[rstest]
#[case::location(true, Vector3(1, 2, 3))]
#[case::speed(false, Vector3(4, 5, 6))]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_location_and_get_speed_return_the_vectors_of_the_state(
    _pyshinqlx_setup: (),
    #[case] location: bool,
    #[case] expected: Vector3,
) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = if location {
            player.get_location()
        } else {
            player.get_speed()
        };
        assert_eq!(result.expect("result was not Ok"), expected);
    });
}

#[rstest]
#[cfg_attr(miri, ignore)]
#[serial]
fn get_flight_state_returns_the_flight_of_the_state(_pyshinqlx_setup: ()) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        assert_eq!(
            player.get_flight_state().expect("result was not Ok"),
            Flight(12, 34, 56, 78)
        );
    });
}

#[rstest]
#[case::location(true)]
#[case::speed(false)]
#[cfg_attr(miri, ignore)]
#[serial]
fn set_location_and_set_speed_write_the_vectors(_pyshinqlx_setup: (), #[case] location: bool) {
    let _players = replace_players(
        MemoryPlayers::default()
            .with_max_clients(16)
            .with_state(2, pyshinqlx_test_support::default_player_state_view()),
    );
    let control = MemoryPlayerControl::default().with_player(2);
    let _control = replace_player_control(control.clone());
    Python::attach(|py| {
        let player = Bound::new(py, pyshinqlx_test_support::default_test_player())
            .expect("this should not happen");

        let result = if location {
            player.set_location(&Vector3(7, 8, 9))
        } else {
            player.set_speed(&Vector3(7, 8, 9))
        };
        assert!(result.is_ok_and(|ok| ok));
    });
    let expected = if location {
        PlayerChange::Position([7.0, 8.0, 9.0])
    } else {
        PlayerChange::Velocity([7.0, 8.0, 9.0])
    };
    assert_eq!(control.applied(), [(2, expected)]);
}

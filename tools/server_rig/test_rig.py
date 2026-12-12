"""Tests of the profile handling of the rig."""

import pathlib

import rig

PLUGINS_CFG = 'set qlx_pluginsPath "/x"\nset qlx_plugins "r!plugin_manager, balance , r!demos"\n'


def make_rig(tmp_path: pathlib.Path) -> rig.Rig:
    return rig.Rig("example", 27991, "3.14", tmp_path / "libshinqlx.so")


def test_expected_plugins_drop_the_native_marker_and_blanks() -> None:
    assert rig.expected_plugins(PLUGINS_CFG) == ["plugin_manager", "balance", "demos"]


def test_expected_plugins_of_a_cfg_without_the_cvar_are_empty() -> None:
    assert rig.expected_plugins('set sv_hostname "x"\n') == []


def test_the_requirements_leave_out_what_the_rig_does_not_install() -> None:
    freeze = "Python 3.13.5\naiohttp==3.14.5\ndiscord.py==2.7.1\nopenai==3.60.0\nredis==8.1.0\nshinqlx==0.9.1\n"

    assert rig.pinned_requirements(freeze) == ["aiohttp==3.14.5", "redis==8.1.0"]


def test_the_overrides_come_last_so_they_win(tmp_path: pathlib.Path) -> None:
    cfg = rig.render_server_cfg(make_rig(tmp_path), 'set sv_master "1"\nset qlx_redisAddress "/var/run/redis.sock"\n')

    assert cfg.index('set sv_master "1"') < cfg.index('set sv_master "0"')
    assert cfg.rindex("qlx_redisAddress") > cfg.index("// rig overrides")


def test_the_rig_points_redis_at_the_loopback_with_its_own_port(tmp_path: pathlib.Path) -> None:
    cfg = rig.render_server_cfg(make_rig(tmp_path), "")

    assert 'set qlx_redisAddress "127.0.0.1:31991"' in cfg
    assert 'set qlx_redisUnixSocket "0"' in cfg

"""Tests of the profile handling of the rig."""

import pathlib

import pytest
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


def test_the_attempts_of_the_netblock_log_split_into_redirected_and_blocked() -> None:
    lines = [
        "1.0 redirect ratings.example.invalid",
        "2.0 connect ('192.0.2.7', 80)",
        "3.0 dns other.example.invalid",
        "4.0 redirect ratings.example.invalid",
    ]

    assert rig.attempts_of(lines, "redirect") == ["ratings.example.invalid"]
    assert rig.attempts_of(lines, "blocked") == ["('192.0.2.7', 80)", "other.example.invalid"]


def test_the_redirect_hosts_come_from_the_profile_without_comments(
    tmp_path: pathlib.Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(rig, "RIGS_ROOT", tmp_path)
    (tmp_path / "example").mkdir()
    (tmp_path / "example" / "redirects.txt").write_text(
        "ratings.example.invalid  # the rating service\n\n# nothing\n192.0.2.7\n", encoding="utf-8"
    )

    assert rig.redirect_hosts(make_rig(tmp_path)) == ["ratings.example.invalid", "192.0.2.7"]


def test_a_profile_without_redirects_has_none(tmp_path: pathlib.Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(rig, "RIGS_ROOT", tmp_path)

    assert rig.redirect_hosts(make_rig(tmp_path)) == []


def test_the_engine_pool_is_replaced_by_maps_that_exist(
    tmp_path: pathlib.Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    (tmp_path / "baseq3").mkdir()
    (tmp_path / "baseq3" / "mappool_ca.txt").write_text(
        "# comment\nfirst|ca\nsecond|ca\nthird|ca\nfourth|ca\n", encoding="utf-8"
    )
    monkeypatch.setattr(rig, "QLDS", tmp_path)
    target = tmp_path / "out"
    target.mkdir()

    rig.write_rotation('set sv_mapPoolFile "rotation.txt"  // pool\n', target)

    assert (target / "rotation.txt").read_text(encoding="utf-8") == "first|ca\nsecond|ca\nthird|ca\n"


def test_a_cfg_without_a_pool_file_writes_no_rotation(tmp_path: pathlib.Path) -> None:
    rig.write_rotation('set sv_hostname "x"\n', tmp_path)

    assert list(tmp_path.iterdir()) == []


def test_the_start_up_command_does_not_name_a_workshop_factory(tmp_path: pathlib.Path) -> None:
    cfg = rig.render_server_cfg(make_rig(tmp_path), 'set serverstartup "map example ws_factory"\n')

    assert cfg.rindex('set serverstartup "map thunderstruck ca"') > cfg.index("ws_factory")


def test_a_profile_with_its_own_factories_keeps_its_start_up_command(
    tmp_path: pathlib.Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(rig, "RIGS_ROOT", tmp_path)
    (tmp_path / "example" / "scripts").mkdir(parents=True)

    cfg = rig.render_server_cfg(make_rig(tmp_path), 'set serverstartup "map example ca8"\n')

    assert rig.brings_factories(make_rig(tmp_path))
    assert cfg.count("serverstartup") == 1


def test_the_probe_plugin_is_added_to_the_plugin_list(tmp_path: pathlib.Path) -> None:
    cfg = rig.render_server_cfg(make_rig(tmp_path), 'set qlx_plugins "r!essentials, balance"\n')

    assert 'set qlx_plugins "r!essentials, balance, rig_probe"' in cfg
    assert cfg.index('set qlx_plugins "r!essentials, balance"') < cfg.index("rig_probe")


def test_a_cfg_without_a_plugin_list_gets_no_probe(tmp_path: pathlib.Path) -> None:
    assert "rig_probe" not in rig.render_server_cfg(make_rig(tmp_path), 'set sv_hostname "x"\n')


def test_the_rig_points_redis_at_the_loopback_with_its_own_port(tmp_path: pathlib.Path) -> None:
    cfg = rig.render_server_cfg(make_rig(tmp_path), "")

    assert 'set qlx_redisAddress "127.0.0.1:31991"' in cfg
    assert 'set qlx_redisUnixSocket "0"' in cfg

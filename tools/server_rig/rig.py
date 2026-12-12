#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.13"
# dependencies = ["pyzmq"]
# ///
"""Starts a local Quake Live server that mirrors a profile of a real server.

A profile is a directory `~/ql_rigs/<profile>/` with the `server.cfg`, the `plugins/` and the
`pip-freeze.txt` of the real server, kept outside of the repository. The rig copies it into
`<profile>/run/`, replaces everything that would reach beyond the machine (Redis, master servers, the
network of the Python plugins) and starts `qzeroded` with the local build of shinqlx preloaded.

Usage: `rig.py PROFILE start|stop|rcon|smoke|report [...]`.
"""

import argparse
import dataclasses
import os
import pathlib
import re
import shutil
import signal
import subprocess
import sys
import time
import typing
import uuid

import log_summary
import zmq

RIGS_ROOT = pathlib.Path(os.environ.get("QL_RIGS", pathlib.Path.home() / "ql_rigs"))
QLDS = pathlib.Path(os.environ.get("QLDS", pathlib.Path.home() / "qlds"))
TOOL_DIR = pathlib.Path(__file__).resolve().parent
REPO = TOOL_DIR.parents[1]
RCON_PASSWORD = "rigpass"
START_UP_DONE = "We're good to go!"
ROTATION_MAPS = 3
PROBE_PLUGIN = "rig_probe"
NOT_INSTALLED = frozenset(
    {"discord", "discord.py", "openai", "tiktoken", "shinqlx", "maturin", "supervisor_checks", "zmq", "audioop-lts"}
)
BOTS = ("sarge", "visor", "keel", "ranger", "anarki", "bitterman")


@dataclasses.dataclass(frozen=True, slots=True)
class Rig:
    """One running or runnable copy of a profile."""

    profile: str
    port: int
    python: str
    library: pathlib.Path

    @property
    def run_dir(self) -> pathlib.Path:
        return RIGS_ROOT / self.profile / "run"

    @property
    def home(self) -> pathlib.Path:
        return self.run_dir / "home"

    @property
    def venv_python(self) -> pathlib.Path:
        return self.run_dir / "venv" / "bin" / "python"

    @property
    def rcon_port(self) -> int:
        return self.port + 1000

    @property
    def redis_port(self) -> int:
        return self.port + 4000

    @property
    def ratings_port(self) -> int:
        return self.port + 5000


def run_checked(command: list[str], **kwargs) -> None:
    subprocess.run(command, check=True, **kwargs)


def expected_plugins(config: str) -> list[str]:
    """Names in the `qlx_plugins` cvar of a `server.cfg`, without the `r!` marker of native plugins."""
    match = re.search(r'^set qlx_plugins "([^"]*)"', config, re.MULTILINE)
    if match is None:
        return []
    return [name.strip().removeprefix("r!") for name in match.group(1).split(",") if name.strip()]


def with_probe(config: str) -> str | None:
    """The `qlx_plugins` value of a `server.cfg` with the probe plugin added, or `None` without that cvar."""
    match = re.search(r'^set qlx_plugins "([^"]*)"', config, re.MULTILINE)
    if match is None:
        return None
    return f"{match.group(1).strip()}, {PROBE_PLUGIN}"


def pinned_requirements(freeze: str) -> list[str]:
    """The `name==version` lines of a `pip freeze` that the rig environment can and should install."""
    lines = [line.strip() for line in freeze.splitlines() if "==" in line]
    return [line for line in lines if line.split("==")[0].lower() not in NOT_INSTALLED]


def brings_factories(rig: Rig) -> bool:
    """Whether the profile has a `scripts/` directory with the factories and bots of the real server."""
    return (RIGS_ROOT / rig.profile / "scripts").is_dir()


def render_server_cfg(rig: Rig, profile_cfg: str) -> str:
    """The cfg of the real server with the settings of the rig appended, which win as the last `set`."""
    overrides = {
        "sv_master": "0",
        "sv_idleExit": "0",
        "sv_hostname": f"rig-{rig.profile}",
        "bot_enable": "1",
        "qlx_pluginsPath": str(rig.run_dir / "plugins"),
        "qlx_redisAddress": f"127.0.0.1:{rig.redis_port}",
        "qlx_redisUnixSocket": "0",
    }
    if not brings_factories(rig):
        overrides["serverstartup"] = "map thunderstruck ca"
    plugins = with_probe(profile_cfg)
    if plugins is not None:
        overrides["qlx_plugins"] = plugins
    lines = [f'set {name} "{value}"' for name, value in overrides.items()]
    return profile_cfg.rstrip("\n") + "\n\n// rig overrides\n" + "\n".join(lines) + "\n"


def prepare_files(rig: Rig) -> None:
    profile_dir = RIGS_ROOT / rig.profile
    baseq3 = rig.home / "baseq3"
    baseq3.mkdir(parents=True, exist_ok=True)
    for old_log in [*rig.home.glob("shinqlx.log*"), rig.run_dir / "netblock.log"]:
        old_log.unlink(missing_ok=True)
    cfg = (profile_dir / "server.cfg").read_text(encoding="utf-8")
    (baseq3 / "server.cfg").write_text(render_server_cfg(rig, cfg), encoding="utf-8")
    for pool in profile_dir.glob("*pool*.txt"):
        shutil.copy2(pool, baseq3 / pool.name)
    if brings_factories(rig):
        shutil.copytree(profile_dir / "scripts", baseq3 / "scripts", dirs_exist_ok=True)
    else:
        write_rotation(cfg, baseq3)
    plugins = rig.run_dir / "plugins"
    shutil.rmtree(plugins, ignore_errors=True)
    shutil.copytree(profile_dir / "plugins", plugins, ignore=shutil.ignore_patterns("__pycache__"))
    shutil.copy2(TOOL_DIR / "probe" / f"{PROBE_PLUGIN}.py", plugins)
    shutil.copytree(TOOL_DIR / "netblock", rig.run_dir / "netblock", dirs_exist_ok=True)
    link_minqlx(rig)


def write_rotation(config: str, baseq3: pathlib.Path) -> None:
    """Replaces the map pool of the engine by maps that exist here.

    The real pool names factories that come with workshop items, which the rig does not have; without a valid
    entry the engine starts no map and shinqlx never loads.
    """
    match = re.search(r'^set sv_mapPoolFile "([^"]+)"', config, re.MULTILINE)
    if match is not None:
        (baseq3 / match.group(1)).write_text(
            "".join(f"{name}|ca\n" for name in ca_maps(ROTATION_MAPS)), encoding="utf-8"
        )


def link_minqlx(rig: Rig) -> None:
    """Makes the redirect package `minqlx` of this checkout importable, as the pip package does on a real server."""
    shim = rig.run_dir / "shim"
    shim.mkdir(exist_ok=True)
    link = shim / "minqlx"
    link.unlink(missing_ok=True)
    link.symlink_to(REPO / "python" / "minqlx")


def prepare_venv(rig: Rig) -> None:
    freeze = RIGS_ROOT / rig.profile / "pip-freeze.txt"
    marker = rig.run_dir / "venv" / ".installed"
    if marker.exists() and marker.stat().st_mtime > freeze.stat().st_mtime:
        return
    run_checked(["uv", "venv", "--python", rig.python, "--clear", str(rig.run_dir / "venv")])
    requirements = [*pinned_requirements(freeze.read_text(encoding="utf-8")), "fakeredis"]
    run_checked(["uv", "pip", "install", "--python", str(rig.venv_python), *requirements])
    marker.touch()


def redirect_hosts(rig: Rig) -> list[str]:
    """The hosts of the rating services that plugins ask, from `redirects.txt` of the profile (one per line)."""
    path = RIGS_ROOT / rig.profile / "redirects.txt"
    if not path.exists():
        return []
    lines = (line.split("#")[0].strip() for line in path.read_text(encoding="utf-8").splitlines())
    return [line for line in lines if line]


def site_packages(rig: Rig) -> pathlib.Path:
    return next((rig.run_dir / "venv" / "lib").glob("python*/site-packages"))


def server_environment(rig: Rig) -> dict[str, str]:
    return dict(
        os.environ,
        LD_PRELOAD=str(rig.library),
        LD_LIBRARY_PATH=str(QLDS / "linux64"),
        PYTHONPATH=f"{site_packages(rig)}:{rig.run_dir / 'shim'}:{rig.run_dir / 'netblock'}",
        RIG_NETBLOCK_LOG=str(rig.run_dir / "netblock.log"),
        RIG_REDIRECT_HOSTS=",".join(redirect_hosts(rig)),
        RIG_REDIRECT_PORT=str(rig.ratings_port),
    )


def server_arguments(rig: Rig) -> list[str]:
    settings = {
        "fs_basepath": str(QLDS),
        "fs_homepath": str(rig.home),
        "net_port": str(rig.port),
        "zmq_rcon_enable": "1",
        "zmq_rcon_port": str(rig.rcon_port),
        "zmq_rcon_password": RCON_PASSWORD,
        "zmq_stats_enable": "1",
        "zmq_stats_port": str(rig.port),
        "sv_master": "0",
        "bot_enable": "1",
    }
    return [str(QLDS / "qzeroded.x64")] + [token for name, value in settings.items() for token in ("+set", name, value)]


def pid_alive(pid_file: pathlib.Path, needle: str) -> bool:
    try:
        pid = int(pid_file.read_text(encoding="utf-8"))
        return needle in pathlib.Path(f"/proc/{pid}/cmdline").read_text(encoding="utf-8")
    except (OSError, ValueError):
        return False


def spawn(rig: Rig, name: str, command: list[str], env: dict[str, str], cwd: pathlib.Path) -> None:
    log = (rig.run_dir / f"{name}.log").open("wb")
    process = subprocess.Popen(
        command,
        env=env,
        cwd=cwd,
        stdin=subprocess.DEVNULL,
        stdout=log,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    (rig.run_dir / f"{name}.pid").write_text(str(process.pid), encoding="utf-8")


class Rcon:
    """The ZMQ rcon connection of a rig server."""

    def __init__(self, rig: Rig) -> None:
        self._context = zmq.Context()
        self._socket = self._context.socket(zmq.DEALER)
        self._socket.setsockopt_string(zmq.PLAIN_USERNAME, "rcon")
        self._socket.setsockopt_string(zmq.PLAIN_PASSWORD, RCON_PASSWORD)
        self._socket.setsockopt_string(zmq.ZAP_DOMAIN, "rcon")
        self._socket.setsockopt_string(zmq.IDENTITY, str(uuid.uuid4()))
        self._socket.connect(f"tcp://127.0.0.1:{rig.rcon_port}")
        self._socket.send_string("register")

    def __enter__(self) -> typing.Self:
        return self

    def __exit__(self, *_exc: object) -> None:
        self._socket.close(linger=0)
        self._context.term()

    def run(self, command: str, wait: float = 1.0) -> list[str]:
        """Sends the command and returns the lines that arrive within `wait` seconds of quiet."""
        self._socket.send_string(command)
        lines: list[str] = []
        deadline = time.monotonic() + wait
        while time.monotonic() < deadline:
            if self._socket.poll(200):
                lines.extend(self._socket.recv_string().splitlines())
                deadline = time.monotonic() + wait
        return lines


def wait_until_ready(rig: Rig, timeout: float) -> bool:
    """Waits for the end of the start-up in the log, then asks one rcon connection for `status` until it answers."""
    deadline = time.monotonic() + timeout
    log = rig.run_dir / "server.log"
    while time.monotonic() < deadline:
        if log.exists() and START_UP_DONE in log.read_text(encoding="utf-8", errors="replace"):
            break
        time.sleep(1.0)
    else:
        return False
    with Rcon(rig) as rcon:
        while time.monotonic() < deadline:
            if any(line.startswith("map:") for line in rcon.run("status", wait=5.0)):
                return True
    return False


def start(rig: Rig, timeout: float) -> bool:
    if pid_alive(rig.run_dir / "server.pid", "qzeroded"):
        print("the rig server is already running", file=sys.stderr)
        return False
    prepare_files(rig)
    prepare_venv(rig)
    env = server_environment(rig)
    spawn(rig, "redis", [str(rig.venv_python), str(TOOL_DIR / "fake_redis.py"), str(rig.redis_port)], env, rig.run_dir)
    spawn(
        rig,
        "ratings",
        [str(rig.venv_python), str(TOOL_DIR / "fake_ratings.py"), str(rig.ratings_port)],
        env,
        rig.run_dir,
    )
    time.sleep(1.0)
    spawn(rig, "server", server_arguments(rig), env, QLDS)
    ready = wait_until_ready(rig, timeout)
    print("ready" if ready else f"not ready after {timeout:.0f} s, see {rig.run_dir / 'server.log'}")
    return ready


def terminate(pid_file: pathlib.Path, needle: str, grace: float) -> None:
    deadline = time.monotonic() + grace
    while pid_alive(pid_file, needle) and time.monotonic() < deadline:
        time.sleep(0.5)
    if pid_alive(pid_file, needle):
        os.kill(int(pid_file.read_text(encoding="utf-8")), signal.SIGTERM)


def stop(rig: Rig) -> None:
    if pid_alive(rig.run_dir / "server.pid", "qzeroded"):
        with Rcon(rig) as rcon:
            rcon.run("quit", wait=1.0)
        terminate(rig.run_dir / "server.pid", "qzeroded", grace=40.0)
    for name in ("redis", "ratings"):
        if pid_alive(rig.run_dir / f"{name}.pid", f"fake_{name}"):
            terminate(rig.run_dir / f"{name}.pid", f"fake_{name}", grace=0.0)


def ca_maps(count: int) -> list[str]:
    lines = (QLDS / "baseq3" / "mappool_ca.txt").read_text(encoding="utf-8").splitlines()
    return [line.split("|")[0] for line in lines if "|" in line and not line.startswith("#")][:count]


def drive_matches(rig: Rig, bots: int, maps: int, seconds: float) -> None:
    with Rcon(rig) as rcon:
        for name in BOTS[:bots]:
            rcon.run(f"addbot {name} 3", wait=0.5)
        for name in ca_maps(maps):
            rcon.run(f"map {name} ca", wait=1.0)
            time.sleep(seconds)


def attempts_of(log_lines: list[str], kind: str) -> list[str]:
    """The distinct targets of the netblock log lines of one kind; `blocked` is every kind but `redirect`."""
    entries = [line.split(maxsplit=2)[1:] for line in log_lines if len(line.split(maxsplit=2)) == 3]
    return sorted({target for what, target in entries if (what == "redirect") == (kind == "redirect")})


def report(rig: Rig) -> int:
    """Prints what the logs of the run say and returns the number of findings."""
    log = rig.home / "shinqlx.log"
    summary = log_summary.summarize(log.read_text(encoding="utf-8", errors="replace") if log.exists() else "")
    blocked = rig.run_dir / "netblock.log"
    lines = blocked.read_text(encoding="utf-8").splitlines() if blocked.exists() else []
    print("\n".join(log_summary.describe(summary)))
    for kind, title in (("redirect", "answered by the fake rating service"), ("blocked", "blocked network attempts")):
        print(f"{title}: {attempts_of(lines, kind) or 'none'}")
    return summary.findings


def parse_arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("profile")
    parser.add_argument("action", choices=["start", "stop", "rcon", "smoke", "report"])
    parser.add_argument("command", nargs="*", help="rcon command")
    parser.add_argument("--port", type=int, default=27991)
    parser.add_argument("--python", default="3.14", help="must match the libpython the shinqlx build links")
    parser.add_argument("--library", type=pathlib.Path, default=REPO / "target" / "debug" / "libshinqlx.so")
    parser.add_argument("--timeout", type=float, default=120.0)
    parser.add_argument("--bots", type=int, default=4)
    parser.add_argument("--maps", type=int, default=3)
    parser.add_argument("--seconds", type=float, default=20.0, help="time on each map during smoke")
    return parser.parse_args()


def main() -> int:
    args = parse_arguments()
    rig = Rig(args.profile, args.port, args.python, args.library.resolve())
    if args.action == "start":
        return 0 if start(rig, args.timeout) else 1
    if args.action == "stop":
        stop(rig)
        return 0
    if args.action == "rcon":
        with Rcon(rig) as rcon:
            print(*rcon.run(" ".join(args.command), wait=2.0), sep="\n")
        return 0
    if args.action == "report":
        return min(report(rig), 1)
    if not start(rig, args.timeout):
        stop(rig)
        return 1
    drive_matches(rig, args.bots, args.maps, args.seconds)
    stop(rig)
    return min(report(rig), 1)


if __name__ == "__main__":
    sys.exit(main())

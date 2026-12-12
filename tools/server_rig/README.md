# Server rig

Starts a local Quake Live server that mirrors the configuration and the plugins of a real server, with the
local build of shinqlx preloaded. It is meant to find out whether a change breaks a plugin set that is used in
production, before the change is deployed.

## Profile

A profile is a directory `~/ql_rigs/<profile>/` (set `QL_RIGS` to use another place) that stays outside of the
repository, because it holds the real configuration:

| File | Content |
|---|---|
| `server.cfg` | the `server.cfg` of the real server, with `qlx_plugins` and without secrets |
| `plugins/` | the plugin directory of the real server |
| `pip-freeze.txt` | `pip freeze` of the virtual environment of the real server |
| `*pool*.txt` | map pool files from `<fs_homepath>/baseq3/` (optional) |

Leave out everything that talks to the outside world (Discord, OpenAI, passwords, tokens). When filtering the
`server.cfg` by line, never drop the `qlx_plugins` line; remove single plugin names from it instead.

## Use

```
uv run --script tools/server_rig/rig.py <profile> start    # prepare and start, waits until rcon answers
uv run --script tools/server_rig/rig.py <profile> rcon status
uv run --script tools/server_rig/rig.py <profile> stop
uv run --script tools/server_rig/rig.py <profile> smoke    # start, bots on three maps, stop, report
uv run --script tools/server_rig/rig.py <profile> report   # evaluate the log of the last run
```

`smoke` exits with 1 when the log holds findings: a traceback that the network block did not cause, a plugin
that could not be loaded, or another error line. `--library` takes another shinqlx build to compare releases, for
example `target/release/libshinqlx.so`. `--python` must match the libpython that the build links (3.14 now).

## What the rig changes

Everything is written to `<profile>/run/`; the profile itself is never modified.

- `sv_master 0`, `sv_idleExit 0`, a rig hostname and its own ports (`--port`, default 27991; rcon is +1000, Redis
  +4000) are appended to the `server.cfg` and win as the last `set`.
- Redis is an in-memory `fakeredis` on the loopback interface, empty at every start.
- The Python plugins run with `netblock/sitecustomize.py`: every connection and name lookup beyond the machine
  fails and is written to `run/netblock.log`, which shows what a plugin tried to reach. The engine itself and
  Steam are not blocked, the server needs Steam to start.
- `python/minqlx` of this checkout is linked into the `PYTHONPATH`, as the pip package provides it on a real
  server.
- The Python environment is built from `pip-freeze.txt` with `uv`, without `discord`, `openai`, `tiktoken`,
  `shinqlx` and the supervisor packages.

## Limits

No real players and no real network: plugins that depend on a rating service or on players behave as they do
when the service is down. Redis starts empty, so permissions, ratings and map logs are not there.

## Tests

```
uv run --no-project --with pytest --with pyzmq python -m pytest tools/server_rig
```

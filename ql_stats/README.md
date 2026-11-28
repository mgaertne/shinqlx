# ql_stats

Prints the statistics that a Quake Live server publishes over its ZMQ stats interface (`zmq_stats_enable 1`). Ctrl-C
ends it.

```
ql_stats --host tcp://192.0.2.1:27960 --password secret
ql_stats crimson-arena --format summary
```

## Options

| Option | Meaning |
|---|---|
| `<server>` | Name of a server file, see below. |
| `--host <uri>` | ZMQ URI, `tcp://127.0.0.1:27961` by default; `host:port` is taken as `tcp://host:port`. |
| `--password <text>` | The ZMQ stats password, none by default. |
| `--format <json\|pretty\|summary>` | `json` (compact, the default), `pretty` (indented) or `summary`. `--pretty-print` works as `--format pretty`. |
| `--type <A,B>` | Only shows these message types, for example `PLAYER_DEATH,ROUND_OVER`. |
| `--exclude <A,B>` | Hides these message types. |
| `--color <auto\|always\|never>` | Color output, `auto` by default: only on a terminal and without `NO_COLOR`. |
| `--timestamp`, `--no-timestamp` | Puts the time of receipt (`HH:MM:SS`) before every message, or not; the second form overrides `timestamp = true` of the server file. |
| `--save-server <name>` | Saves host and password in the server file `<name>` and connects. |

`summary` prints one readable line for `PLAYER_DEATH`, `PLAYER_KILL`, `PLAYER_MEDAL`, `PLAYER_SWITCHTEAM`,
`PLAYER_CONNECT`, `PLAYER_DISCONNECT`, `PLAYER_STATS`, `ROUND_OVER`, `FLAG_STATUS`, `MATCH_STARTED` and
`MATCH_REPORT`; other types stay json. With color, the player names appear in their colors of the game; without color
the color codes are removed.

## Server files

`ql_stats crimson-arena` reads the table `[stats]` of `servers/crimson-arena.toml` in the config directory
(`~/.config/ql_zmq/` on Linux), the same file that [`ql_rcon`](../ql_rcon/README.md) uses. Options on the command line
win over the file, the file wins over the defaults.

```toml
[stats]
host = "tcp://192.0.2.1:27960"
password = "stats-secret"
format = "summary"
exclude = ["PLAYER_STATS"]
```

The keys are `host`, `port`, `password`, `format`, `color`, `timestamp`, `types` and `exclude`. Instead of `host` you
may give only `port`, which takes the host of the table `[rcon]` with that port.
[`ql_zmq/servers.example.toml`](../ql_zmq/servers.example.toml) explains every key. A value of the wrong type or an
unknown `format` or `color` stops the start with a message that names the key.

**The password is stored as plain text, so keep the file private.** `--save-server` creates it readable for the owner
only, and `ql_stats` warns at the start if a server file with a password can be read by other users.

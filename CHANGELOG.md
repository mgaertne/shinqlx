# Changelog

## Unreleased

Changes since 0.9.3.

### shinqlx

* **Commands of the Rust plugins can return a `Result`.** The closure of a command may return a
  `Result<CommandOutcome, E>` (`IntoCommandOutcome`) next to the `CommandOutcome`, so a command uses `?` on the calls of
  the host. If it fails, the caller is told what went wrong, privately and as a sentence, and the command ends with
  `StopAll`. The built-in plugins use it instead of their own handling of a database that does not answer. That answer
  now goes to the caller only, where `ban`, `silence`, `permission`, `sounds`, `seen` and `db` answered in the channel
  of the command, and `clan` and `motd` end the command with `StopAll` instead of `StopEvent` then. `HostExt` of the
  built-in plugins has `tell_quietly`, and `MemoryHost` has `with_players` and `with_command_prefix`. SemVer: additive
  for the plugin API; a closure whose return type cannot be inferred may need a type.
* **The Rust examples use the short forms.** `shinqlx_example_plugin` and `shinqlx_example_library` read the cvar with
  `cvar_or`, log with `LogExt`, take the name of the type, and `!kills` takes a player by id, name or Steam ID through
  `context.args()`; the plugin example in `docs/rust_plugins.rst` shrinks the same way.
* **Python helpers for the Rust plugins.** `PlayerInfo::clean_name()` is the name without color codes, and `host.teams()`
  (`PlayerHandleExt`) groups the players by team like `Plugin.teams()`.
* **Player handle for the Rust plugins.** `host.handle(client_id)?` (`PlayerHandleExt`) gives a `PlayerHandle` with `tell`,
  `center_print`, `kick`, `put`, `change`, `play_sound`, `play_music`, `stop_sound` and `stop_music` for one player, so a
  plugin does not hand the slot to every call. `Timers::background` has an example now.
* **Logging for the Rust plugins.** `Host::log` and the methods `error`, `warn`, `info` and `debug` of `LogExt` write a line
  to the log of the server, led by the name of the plugin, through the same log configuration as the Python plugins
  (`MemoryHost::logged` in a test). It uses the log entry that the library table has had all along, so the ABI does not
  change.
* **Names for the Rust plugins.** `Team`, `Weapon` and `Holdable` have `name()`, `Display` and `FromStr`: `"rg".parse::<Weapon>()`,
  `"Rocket Launcher"`, `"spec".parse::<Team>()`, with the new error `ParseNameError`. `Plugin::name` has a default, the
  name of the type, so a plugin does not need to write it (SemVer: additive).
* **Bots for the Rust plugins.** `PlayerInfo` has `is_bot`, so a plugin tells a bot of the server from a player on the
  network, as `Player.is_bot` does in Python. `ABI_VERSION` is 6 now, because `PlayerRecord` has a new field: a plugin
  library has to be built again against this version.
* **Typed words for the commands of the Rust plugins.** `context.args()` reads the words of a command as values, with
  `required`, `optional` and `rest`, for a `String`, numbers, a `Target` or a `PlayerInfo`, and the new error type
  `Failure` (usage, reported, invalid, host) ends the command with the right answer. The commands of `essentials` use it
  in place of their own parsing. A player that is not found, a damage, a limit, a team or a size that is not understood
  is now told to the caller only, where `kick`, `mute`, `red`, `blue`, `spectate`, `free`, `addmod`, `addadmin`,
  `demote`, `unmute`, `kickban`, `switch` and `teamsize` answered in the channel of the command.
* **Python API additions.** `Player.play_sound`, `play_music`, `stop_sound` and `stop_music` play to that one player,
  and `Player.is_bot` tells a bot of the server from a player over the network. `Plugin.find_players(*tokens)` finds the
  players that any of several client IDs, Steam IDs or names names, without a player twice. `Plugin.require_db()` gives
  the database, and the class decorator `shinqlx.requires_db` makes loading a plugin fail with a `PluginLoadError` that
  names it when the server has no database driver. The stubs mark `position`, `velocity`, `weapons`, `ammo`, `powerups`
  and `flight` as kept for compatibility and name the properties to use instead. All of it is additive.
* **Fixed:** `Plugin.find_by_name_or_id` did not take a Steam ID, although the console commands of the built-in plugins
  do. The stubs of the `Plugin` methods that take a player (`put`, `mute`, `ban`, `addadmin`, `switch`, `play_sound`, …)
  said `Player | int | str` in only some places; they all say `str | int | Player` now, as the code has always accepted.
* **The variables of a player for the Rust plugins.** `Variables` parses and writes the `key\value` strings of the game,
  and `PlayerVariablesExt` reads and writes the variables the clients see of a player, so a plugin does not parse the
  configstring of a player on its own. The built-in `clan` plugin uses it, too.
* **Entities and items for the Rust plugins.** `Host::entities` lists the entities of the game, `change_entity` frees,
  moves or replaces one, `spawn_entity` spawns one like the entity string of a map does, and `item_classnames`,
  `spawn_item`, `remove_dropped_items`, `destroy_kamikaze_timers` and `set_weapon_respawn_time` cover the items and the
  clean-up, the same things the Python functions `entities`, `spawn_entity`, `remove_entity`, `move_entity`,
  `replace_items`, `spawn_item`, `remove_dropped_items`, `destroy_kamikaze_timers` and `force_weapon_respawn_time` do.
  `HostError` has the new variant `NoSuchEntity`, and the message of `InvalidArgument` no longer names the console.
* **More changes of a player for the Rust plugins.** `PlayerChange` also sets the weapon in use, the weapons held, the
  ammo, the powerups, the holdable item (or drops it), the flight, the invulnerability, the velocity, the position and
  the privileges, the same things the Python `Player` sets. The lists cross the ABI as text in a second table entry,
  `change_player_values`. `PlayerChange` is no longer `Eq`, because of the floats of the velocity and the position.
* **More about a player for the Rust plugins.** `Host::player_state` also tells the weapons a player holds and their ammo,
  the times of the powerups, the holdable item and the flight, with the new types `Powerups`, `Flight` and `Holdable`.
* **Game controls for the Rust plugins.** `GameControlExt` gives every `Host` the commands an admin uses on the game and
  its players as methods: abort, shuffle, pause and timeout, lock and unlock, the match time and the scores, `opsay`,
  `change_map`, `put`, ban, mute and the admin rights. A map or factory with a `;`, a `"` or a line break is refused with
  the new `HostError::InvalidArgument`, and a player slot that is empty with `NoSuchPlayer`, so a plugin cannot be made
  to run a second command.
* **Cvar helpers for the Rust plugins.** `CvarsExt` gives every `Host` `set_cvar_once`, the generic `cvar_or` and `cvar_as`, which reads a cvar as any type that implements `From<Cvar>`,
  the Rust counterparts of `set_cvar_once` and of reading a cvar with a fallback, so a plugin no longer needs a helper
  module of its own for them. `Host::create_cvar` and `Host::create_limited_cvar` create a cvar with `CvarFlags`, and
  with a minimum and a maximum, like `set_cvar_once` and `set_cvar_limit` of the Python plugins.
* **Long work for the Rust plugins.** `Timers::background(work, done)` runs `work` on a thread of its own and hands the
  result to `done` in the first frame after it, on the thread of the game, so a plugin can calculate for long without
  stopping the server and still answer with the `Host`. A `Timers` kept in an `Arc` is all it needs.
* **Plugins in Rust (the API has the version of shinqlx, can still change).** A plugin can be written in Rust: the new crate `shinqlx_plugin_api`
  (re-exported as `shinqlx::plugin_api`) has the `Plugin` trait with the events chat, client connect, client
  disconnect, new game, damage, death and kill, a `Host` to read and set cvars, use the console and read the players,
  and commands that run without Python (`plugincmds` lists them as `native`). The damage comes with its cause as a
  `MeansOfDeath`, the deaths follow from the stats of the game and need neither Python nor ZMQ. `shinqlx::register_plugin`
  queues a plugin, which starts with the Python plugins. The plugin is a crate of its own that builds a library with
  shinqlx inside, and `SHINQLX_LIBRARY` points to it. `testing::MemoryHost` tests a plugin without a server, and the
  crate `shinqlx_example_plugin` is a word filter that shows all of it. A panic stays in the plugin: the server logs it
  and stops that plugin instead of ending. A plugin can also be a library of its own that depends on
  `shinqlx_plugin_api` only: `export_plugin!` exports it, and the server loads the files that the cvar
  `qlx_rustPlugins` names from the folder `qlx_rustPluginsPath` when the first game starts (nothing is loaded by
  default). `shinqlx_example_library` is a kill counter that shows this. A library that was built with the stable
  toolchain ran on a server that was built with nightly. Besides chat, deaths and the rest above, a plugin hears the
  frame, a player that loaded or spawned, kamikaze use and explosion, weapon fired, objective, medal, flag status,
  changed cvars, item pickup and touch, map change attempt, catalog ready and the `qlx` console command, and it can
  drop or replace the client commands, server commands, console texts and configstrings that pass the server. It also
  hears what Python works out from them: a vote that is called, cast, started and ended (with what it was about and the
  tally), a player who asks for another team, a change of the `userinfo`, the countdown of the game and of a round, a round that starts and a new
  map; the first four can be vetoed. The stats of the game give it the start and end of a match, the end of a round, a
  player who went to another team and every stats message, each with its JSON text, without ZMQ. A server built with
  the feature `demo-recording` also tells it about every finished recording. The `Host` reads the running game with
  `game()` (the map, the factory, the state of the game and of the round, the scores and the limits) and how a player is
  doing with `player_state()` (health, armor, weapon, connection state, privilege level, position, score, kills, deaths,
  damage and ping). It shows a player a message with `tell()` and `center_print()`, with the same line splitting
  and color handling as `Player.tell`. A player has the `ip` of the client, and the event `command` shows a plugin every
  command of a player that is about to run, from Python plugins as well as from Rust plugins. It acts on players
  with `kick()`, `change_player()` (health, armor, score, noclip, spawn) and reads `permission()` (the owner has
  `OWNER_LEVEL`), `Timers` run its tasks later or again and again from the frame, and the traits `Keyspace`
  (`exists`, `del`, `keys`), `Strings` (`get`, `set`, `set_nx`, `mget`, `incr_by`), `Sets` (`sadd`, `srem`, `smembers`, `sismember`), `Hashes` (`hget`, `hset`, `hdel`, `hgetall`, `hincr_by`), `Lists` (`lpush`, `rpush`, `lrange`, `lrange_many`, `lindex`, `llen`, `ltrim`) and `SortedSets` (`zadd`, `zrem`, `zrange_by_score`, `zcard`, `zincr_by`, `zrange`, `zrevrange`, `zscore`, `zrem_range_by_score`) of `shinqlx_plugin_api::database`
  use the database of the plugins in Redis, with the keys of the Python plugins, through a Redis client of the server itself that waits one second at most. The plugins `log`,
  `motd`, `clan`, `names`, `permission`, `silence` and `ban` are written in Rust against this API and built into the server;
  their entries in the list of the plugins start them, and unloading an entry stops the plugin and takes back its commands
  and its events, as it does for a Python plugin. They keep their data in the database under the keys of the Python plugins and have the lines, cvars and commands of the Python plugins. A
  connect is logged when the client asks to connect, a sound of the message of the day that cannot be played is left out
  and the message is shown anyway, `!getperm` shows the answer for a player who is not on the server as a private
  message to the caller, `silence` still answers `is_silenced` and `ban` still answers `is_banned`, `leave_status` and `warn_player`. `Host::say` writes to the chat of everybody like `Plugin.msg`, and `with_known_player()` runs a command on the player a name finds, also in the database. For these plugins `Host::client_command` has the server run a command as if a client had typed it, `Host::local_time` gives the time of the server as text, the module `timed` keeps entries with a time limit in the layout of the Python plugins `ban` and `silence`, the module `permissions` reads and sets the permission levels, and `RecentDepartures` and `resolve_with_departures()` look up players who left lately by name. `resolve()` turns the text of a command (a client ID, a Steam ID or a part of a name) into a `Target`, and `NameSearches` finds players by the names the database knows them by, a batch in each frame. `Host::send_server_command` sends a server command to one client, `Host::configstring` and
  `Host::set_configstring` read and write a configstring, and `Host::set_player_name` changes the name of a player. The
  event `userinfo` of the Rust plugins can rewrite the change now: `Plugin::userinfo` returns a `TextVerdict` instead of a
  `Verdict` (breaking for the plugin crate, which is still unpublished). See the page "Plugins in Rust" of the
  documentation.
* **`essentials` is moving to Rust, step by step.** The bookkeeping of the players (IP addresses, names and the time
  of the last visit in the database), the commands `!id`, `!players`, `!disconnects`, `!commands`, `!seen` and
  `!time`, and the commands that act on players and on the game (`!kick`, `!kickban`, `!slap`, `!slay`, `!red`,
  `!blue`, `!spectate`, `!free`, `!switch`, `!mute`, `!unmute`, `!addmod`, `!addadmin`, `!demote`, `!random`, `!lock`,
  `!unlock`, `!shuffle`, `!pause`, `!unpause`, `!allready`, `!abort`, `!map` and `!teamsize`) are written in Rust and
  built into the server; the other commands of `essentials` still run in Python for now. The data stays in the
  database under the same keys, and the commands run the same console commands. Bots are no longer written to the
  lists of names and IP addresses, and a number below 64 that `!seen` gets is a client ID, as in the other commands,
  instead of an invalid Steam ID. `!switch` for two players in the same team and a map with a `;` or a `"` in its name
  are answered in the channel now instead of ending with an error in the log. The votes follow: the checks of a
  called vote (team size, map pool), passing a leading vote after 29 seconds, `!yes`, `!no` and `!mappool`. The cvar
  `qlx_votepassThreshold` is no longer limited to 0 to 1 by the server but by the plugin. The sounds (`!sound`,
  `!music`, `!stopsound`, `!stopmusic`, `!sounds`) and `!db` are written in Rust now, too; `!db` shows the value as
  Python writes it, whatever its type is. The flag with which a player switches sounds off is shared with the MOTD.
  The help names the version of shinqlx but no longer the version of the plugins, which are delivered with it. `!rcon` answers with what the console printed
  for the command, and says nothing for a command that prints nothing; it was an empty message before. `essentials` is
  written in Rust completely now, and only its entry stays in the list of the plugins.
* **`plugin_manager` is written in Rust.** The commands `!load`, `!unload`, `!reload`, `!loadall`, `!unloadall` and
  `!reloadall` are built into the server in Rust now, and only the entry stays in the list of the plugins. The commands,
  the permission and the answers are unchanged; `!reload`, `!loadall` and `!reloadall` still work in the next frame.
  The Rust plugins get the plugins through `Host::load_plugin`, `Host::unload_plugin`, `Host::reload_plugin`, `Host::load_preset_plugins`
  and `Host::loaded_plugins`. The interface of the libraries stays at version 5, which no release has used yet.
* **`mapnames` is written in Rust.** The plugin that resolves the long name of a map in `callvote map` and shows the long
  names in the votes is built into the server in Rust now, and only its entry stays in the list of the plugins. What it
  does is unchanged; an ambiguous long name is still answered with the list of the candidates. The Rust plugins get the
  maps through `Host::votable_maps` and `Host::factory_ids`. The interface of the libraries stays at version 5, which
  no release has used yet.
* **`demos` is written in Rust.** The plugin with `!request demo`, `!demos` and `!demostatus` is built into the server
  in Rust now, and only its entry stays in the list of the plugins. The commands, the permissions and the answers are
  unchanged; a failing recorder is answered with "The recordings could not be read." instead of an error in the log. The
  Rust plugins get the recorder of the matches through `Host::demo_status`, `Host::recordings` and `Host::request_demo`.
  The interface of the libraries stays at version 5, which no release has used yet.
* **`workshop` is written in Rust.** The plugin that adds the workshop items to the maps and installs and removes items
  with `!workshop` is built into the server in Rust now, and only its entry stays in the list of the plugins. It
  does the same as before: the cvars, the answers and the polling of a download (every 3 seconds, 200 times at most)
  are unchanged, and the answer to `!workshop add` still comes in the channel the command was typed in, however long
  the download takes; if the channel cannot be kept, it is printed on the console of the server. The entries of
  `qlx_workshopReferences` that are no item ids are ignored instead of being written to the game as they are, and the
  game is told about the items only when a reference adds one.
* **Plugins in Rust: answering later and the workshop items.** A command keeps the channel it was typed in with
  `CommandContext::keep_reply` and a plugin answers in it later with `Host::reply_to`, until it gives the channel up with
  `Host::drop_reply`. `Host::workshop_items` and `Host::set_workshop_items` read and set the workshop items of the
  running game. The interface of the libraries stays at version 5, which no release has used yet.
* **Plugins in Rust: `Host::execute_with_output`.** A plugin runs a console command and reads what the console printed
  meanwhile, without what a plugin swallowed. The interface of the libraries stays at version 5, which no release has
  used yet.
* **Plugins in Rust: `Keyspace::key_type`.** A plugin asks the database of what type the value at a key is (`KeyType`:
  missing, text, list, set, sorted set, hash or other). The interface of the libraries stays at version 5, which no
  release has used yet.
* **Plugins in Rust: `Host::vote` and `Host::force_vote`.** A plugin reads the yes and no votes of the vote that runs
  and lets everybody vote to end it. The interface of the libraries is version 5 now, so libraries that were built for
  version 4 have to be built again (the plugin crate is still unpublished).
* **Fixed:** `run_server_shinqlx.sh` did not find the library of a package that was installed from the source
  distribution (`uv pip install --no-binary shinqlx`, `pip install shinqlx`), and stopped with "shinqlx library not
  found". The build puts the library into `site-packages` as a module of its own, next to a folder with the stubs,
  and the script looked only into package folders. It takes the file that Python reports for the module first now,
  and looks into package folders as before if that is no library. This affects 0.9.2 and 0.9.3: with a server that no
  longer starts, copy the fixed script from `share/shinqlx`, or set `SHINQLX_LIBRARY` to the library.
* The script no longer hides the errors of `python3` while it looks for the library, and its failure message names the
  `python3` that it used.
* **Fixed:** `mount_workshop_item` mounted nothing and restarted the file system of the engine all the same while all
  256 slots of its table of workshop items were taken. It now answers `False` at once, without the command
  `steam_downloadugc`, if the item is not mounted already; a mounted item still answers `True`.
* **Fixed:** `qlx !help`, `qlx !about` and `qlx !version` typed in the console gave no answer in the Rust plugin
  `essentials`, because it told the version to a caller without a client number. The answer now goes to the console;
  in the chat it is still told to the caller only.
* **Fixed:** more commands of the Rust plugins answered nobody when they were typed in the console, because they told
  the caller, and a caller on the console has no client to tell: `!id`, `!players`, the commands of `motd`, the
  complaints of the commands of `essentials` about an unknown player, an invalid damage, upper limit or team, and the
  report of every command that takes a player, which lists who matched a name. They now answer on the console and still
  tell the caller only in the chat. The console is not sent to the players, but it is in the log of the server and
  reaches remote consoles, so `!players` shows the IP addresses there, as `status` does. `!sound` and `!music` stay as
  they are: the console has no player who could hear them.
* **Added (Rust plugin API):** `CommandContext::tell_caller` for such answers, and `CommandContext::resolve` and
  `CommandContext::resolve_with_departures`, which report to the caller in the same way as `resolve` and
  `resolve_with_departures`, but also on the console. A minor-version bump of `shinqlx_plugin_api` (new methods only).
* **Fixed:** `!id` found players by client ID and by name, but not by Steam ID. Every command of the built-in Rust plugins
  that takes a player now understands the same forms, the client ID (also `id:2`), the Steam ID and a part of the name;
  a test runs all of these commands with all of these forms. Their usage text says `<player>` instead of `<id>` now,
  and the page about the built-in plugins explains what it stands for.

### plugin_migration

* **The warning for the default plugins follows the Rust plugins.** The rule `default-plugin-access` knows all twelve
  default plugins now, `demos` and `mapnames` were missing. It also warns for the `cmd_*` and `handle_*` methods of the
  default plugins: they are Rust code and cannot be called from Python any more. A test compares the table of the rule
  with the list of the plugins in shinqlx, so a new default plugin does not go missing again.

### ql_rcon and ql_deck

* **The console knows more of the server.** The commands `cvaradd`, `cvarmult`, `reload_arenas`, `reload_factories`,
  `reload_mappool`, `startrandommap`, `steam_downloadugc` and `writeclientconfig` and the cvars `bot_log`,
  `bot_memorydump`, `bot_predictobstacles`, `g_botsFile` and `g_spSkill` are completed now. The commands and `bot_log`
  carry a short description that was written for shinqlx, because the guide of the game leaves them out. A test holds
  the names of a running server against the tables, so a name that is missing shows up.
* **`exit` is documented.** The README of `ql_rcon` says that `exit` and `Ctrl-C` end the session.

### Internal

* **Documentation of the plugin API.** The crate documentation of `shinqlx_plugin_api` holds a complete plugin with its
  test, a table of what a plugin can do and examples for `Host`, `Plugin`, `CommandSpec`, the database, the permissions,
  `PlayerChange` and `resolve`. A job of the CI builds it with warnings as errors, runs the examples and builds the
  example plugin; the two `cargo doc` steps of the lint job fail on warnings now, too.
* **`shinqlx_plugin_api` is ready for a release on crates.io.** The crate has a README (its example is compiled as a
  doctest), a repository, the license `BSD-3-Clause`, keywords and categories. Its version is the one of shinqlx now
  instead of its own `0.1.0`. `publish = false` stays until the API is released on purpose.
* **Less copying in the plugin API and the built-in plugins.** The text of the lists that cross the plugin ABI (the
  separators, `clean` and the lines of names) lives in one module instead of three, and the lines of names now lose their
  control characters in the plugin lists, too. The built-in plugins register their commands and report their errors
  through one extension trait instead of fifteen copies, and the tests of the built-in plugins read what a plugin told
  with `MemoryHost::tell_texts` and `tells_to`.
* **One table instead of ten Python entries.** The built-in plugins that are written in Rust and that no Python plugin
  calls into (`clan`, `demos`, `essentials`, `log`, `mapnames`, `motd`, `names`, `permission`, `plugin_manager` and
  `workshop`) no longer have a Python file each. A table names them and starts them the first time their entry is
  loaded; the entries, `load_plugin("r!name")` and `"name" in self.plugins` work as before. Only `ban` and `silence`
  keep their Python side, because other plugins call `is_banned`, `leave_status` and `is_silenced` on them.
* **Commands and events no longer belong to Python alone.** The commands that are registered without Python live in a
  registry of their own, and the command invoker of Python runs them next to its own, with the same rules for the name,
  the channel and the permission. An event hub hands the events of the game to its subscribers by priority, the Python
  plugins being the first one at `Normal`, and derives the chat message from the `say` and `say_team` commands for the
  subscribers that are not Python. The hub adds about 19 ns to a frame and 28 ns to a client command
  (`cargo bench --features bench-support --bench shinqlx_plugin_benchmark`).
* **The events that the game does not send itself are derived once, in the event hub.** Votes, team switches,
  userinfo changes, the countdowns and rounds, the map and the end of a vote come out of the client commands, server
  commands and configstrings in one place, and the Python plugins are one of the subscribers of these events. The
  Python functions `handle_client_command`, `handle_server_command`, `handle_set_configstring` and `handle_new_game`
  of `shinqlx` no longer derive them on their own: they still pass on the raw events (chat, `client_command`,
  `server_command`, `set_configstring`, `new_game`), and everything else reaches the plugins only through the hub.
  Derived events now follow after all the subscribers of the raw one, so a Rust plugin that changes a command is seen
  by them too, and `map` comes before `new_game`, with `set_map_subtitles` after it. The Rust plugins get the same
  events, among them `demo_finished` with the feature `demo-recording`. The chat works the same way: the hub reads
  `say` and `say_team`, replaces quotation marks in the message by apostrophes (as minqlx did) and rewrites the command
  only if there were any, and the Python plugins get their `chat` event as a subscriber like the Rust plugins.
* **The stats events of the Python plugins come from the event hub as well.** The hub reads the stats messages once
  (`stats`, `game_start`, `round_end`, `game_end`, `death`, `kill`, `team_switch`) and the Python plugins are a
  subscriber of them, so the parsing in `stats_listener` is gone. The stats listener of the feature `zmq-stats` only
  queues what it receives from the socket, which reaches the Rust plugins now too. The events are still handed to the
  Python plugins in the next frame, as before; the data of `kill`, `death` and the round and match events is the same.
* **The Python handlers and dispatchers are slimmer.** Looking up the dispatcher of an event, logging an error of a
  plugin and falling back to "let it pass" are done in one place each, and the check whether Python is up in
  `with_python`, with `with_free_client` around the two dispatchers that need `ALLOW_FREE_CLIENT`. This takes about 300
  lines out of `handlers.rs` and `dispatchers.rs` without changing what the plugins see. The server command of the
  engine is handed over as `Option` of the client instead of `-1`, which the Python function `handle_server_command`
  still takes for minqlx.
* **The player port of the domain has types instead of numbers.** The connection state of a client, the team and the
  privileges of a player and the weapon in use are enums now, not the raw numbers of the engine. The engine adapter
  turns the numbers into them and the Python `PlayerInfo` and `PlayerState` turn them back, so the plugins see the same
  numbers. A number that names no state, team or privilege reads as free, spectator or none.
* **The ports that change players and entities say why a change did not happen.** `apply` of the player control and of
  the entity control returns a `Result` with the cause (no such player or entity, nothing to change, not an item, not a
  player, not linked, engine not ready) instead of a `bool`. The Python functions still return `True` or `False` as
  before.
* **The four flags of the player state are one `PlayerCondition`.** Alive, noclip, chatting and frozen were four `bool`
  fields of the state the port hands out; they are the flags of one value now, and the Python `PlayerState` and the
  Rust plugins read them from it.
* **The CI publishes to PyPI with `uv publish`** instead of `maturin upload`, which maturin has deprecated. Files that
  are already on PyPI are still skipped (`--check-url`).
* **PyPI and the GitHub release no longer wait for the macOS jobs.** GitHub often has no free macOS runner and cancels
  the job after 15 minutes. The new job `build macOS` (QL Deck checks, the tools and `QL Deck.app`) runs next to the
  release; `attach-macos` adds its files and the checksums to the release as soon as they exist. After a cancelled
  macOS job, a rerun of the failed jobs is enough, no new tag. The job runs on the Intel runners
  `macos-15-intel` and `macos-26-intel`, which have always found a runner so far and cross-compile the Apple silicon
  tools, each with its own cache. `macos-latest` is gone: it never got a runner and failed the run.

## 0.9.3 (2026-12-24)

Changes since 0.9.2.

### shinqlx

* **The stubs name the userinfo key `country` right in `UserinfoEventInput`** (it was `countr<`), and the
  documentation has a new page "Types of the data" with every `TypedDict` and type alias of the stubs and their keys.

* **New class `shinqlx.VoteFlags`** holds the bits of `g_voteFlags` as bit flags, like `DamageFlags`. A set flag
  disables the vote for players without privileges.
* **New functions `shinqlx.mounted_workshop_items()` and `shinqlx.unmount_workshop_item(item_id)`** read and change
  the table of workshop items that the engine has mounted (256 slots). With them a plugin can keep only the items
  that the running game needs, and bring in others on demand with `steam_downloadugc`, so that the info strings do not
  overflow with several hundred `.pk3` files. The files stay on the disk and `workshop.txt` is not touched. The table
  is found with a byte pattern (`Workshop_AddInstalledItem`, made with `ql_sigscan`) that also checks the slot size
  and count; without a match the functions do nothing. These are additions to the `shinqlx` namespace, a minor bump
  for `0.y.z`.
* **New event `map_change_attempt`** (`MapChangeAttemptDispatcher`, `handle_map_change_attempt`, `Events.MAP_CHANGE_ATTEMPT`) goes off when the
  server is told to change the map with `map` or `devmap`, before the engine looks for the map. Every way to change
  the map goes through it: the console, rcon, `callvote map` and `!map`. A hook gets `(mapname, factory)`, can mount
  the workshop item of the map first and lets the engine go on, or stops the event to keep the engine from changing
  the map. The event is made with a detour of `SV_Map_f`, which the engine registers for both commands.
* **New function `shinqlx.mount_workshop_item(item_id)`** mounts an installed workshop item with
  `steam_downloadugc`, which restarts the file system of the engine, and reports whether the item is in the table
  afterwards. An item that is not installed is only requested from Steam, so the result is `False`. An addition to the
  `shinqlx` namespace, a minor bump for `0.y.z`.
* **New class `shinqlx.WorkshopItem(item_id)`, and `MapInfo.items` and `MapInfo.mount()`.** The item wraps the id of a
  workshop item and offers `id`, `mounted`, `maps`, `mount()` and `unmount()` on top of the functions above; it keeps
  no state, is hashable and equal by id. `MapInfo.items` returns the `WorkshopItem`s that bring a map, and
  `MapInfo.mount()` mounts the first of them that the engine takes, unless the map can be loaded already. Additions to
  the `shinqlx` namespace, a minor bump for `0.y.z`.
* **New event `catalog_ready`** (`CatalogReadyDispatcher`, `handle_catalog_ready`, `Events.CATALOG_READY`) goes off in
  the frame after every scan of the maps has finished, also after `reload_maps()`, and **new function
  `shinqlx.catalog_ready()`** tells a plugin that is loaded later whether a catalog exists already. The scan runs on a
  thread of its own, a flag hands the news over to the frame hook, so handlers run on the main thread.
* **Guard against map changes to an unmounted item.** If the catalog is ready and knows the map, but no source of it is
  mounted, `map` and `devmap` no longer reach the engine, which would stop the server with `Couldn't load maps/…`.
  The server prints and logs which items are missing. Without a catalog, with an unknown map or without the table of
  mounted items nothing changes.
* **New functions `shinqlx.catalog_maps(gametype=None)` and `shinqlx.catalog_map_info(name)`, and the properties
  `MapInfo.workshop_ids` and `MapInfo.mounted`.** The scan of the maps now also reads the archives of all workshop
  items below `steamapps/workshop/content/282440`, mounted or not. The catalog tells which item brings a map, so a
  plugin can mount that item before the map is loaded. `MapInfo.mounted` follows the table of mounted items at the time
  of the call. `maps()` and `map_info()` are unchanged. Additions to the `shinqlx` namespace, a minor bump for `0.y.z`.
* **The native plugin `workshop` warns before the engine runs into its limits.** With every map it logs, and
  `!workshop list` and `!workshop add` reply, when the archives fill 80 % (warning) or 95 % (critical) of the 8192
  characters of the info string, judged by the length of `sv_paks` and `sv_pakNames`, and when 240 or more of the 256
  slots for workshop items are used. `!workshop add` refuses another item when only one slot is left. The text of the
  `qlx_workshopWarnPk3` warning and `native_plugins.rst` carry the measured limits: the info string overflows between 355
  and 380 archives and the engine runs out of memory from about 850 to 900.
* **New native plugin `mapnames`** (load it with `r!mapnames`) accepts the long name of a map in `callvote map`, shows
  `Long Name (shortname)` in the vote and replaces the short names in the map-end vote. It also resolves maps of workshop
  items that are not mounted, so it works together with a plugin that mounts them when the vote is called. The names come
  from the maps API (the BSP and the arena files).
* **A `set_configstring` handler can change the vote string now.** A returned string for the vote configstring was
  passed to `vote_started`, but the engine stored the original. Now the engine stores the returned one, and `vote_ended`
  reports it too.
* **Fix for a rare deadlock in the Python layer.** Python's garbage collector runs inside allocations and asks the
  objects for their references. Some of them waited for a lock for that, also one that the same thread held, for
  example while an event dispatcher was added. The collector now skips what is locked, and a dispatcher is created
  before the lock is taken.
* **Fix for the Freeze Tag crash `G_Spawn: no free entities`, cvar `qlx_spawnUnlink` (default 1).** `ClientSpawn` of
  Quake Live moves a player to the spawn point and calls `G_KillBox` before it links the player again, and
  `G_KillBox` does not skip the player. Quake 3 took the player out of the world first. When a Freeze Tag player
  respawns where their own body or that of another frozen player lies, the telefrag thaws a player at once and spawns
  them again within the same spawn. If the spawn point picker keeps returning the same spot, this repeats until
  the 1024 entities of the game module are used up and the server shuts down. Now the player is taken out of the world
  before the spawn, as in Quake 3. `qlx_spawnUnlink 0` switches that off. Found in the analysis of the QLFT community
  and reproduced on a test server with one spawn point and six bots: with `0` the server stops within a minute, with
  `1` it runs on. The console of `ql_rcon` and QL Deck knows the cvar now, and the cvars of the demo review
  (`qlx_demoReview*`, `qlx_demoAutoRequest`), which were missing.
* **New feature `last-standing-fix` (default, part of `patches`):** a fix for
  the Freeze Tag sound "last standing", which played again and again. `G_Damage` of the game module checks for "one
  player left on the team" after every hit on a player without health, not only after the hit that froze them. A frozen
  player who still has armor keeps taking hits, and every one of them played the sound for the whole team again. The
  check runs only for the hit that takes the health now. Found by the QLFT community in a fix for minqlx; the
  function is found by its own pattern (`FtLastStanding`).

### ql_deck

* The release assets of GitHub carry QL Deck for Linux (with its desktop entry), macOS (`QL Deck.app` for Apple
  Silicon and Intel) and Windows, next to the other tools. The CI built them for 0.9.2, but did not put them into the
  release.
* The rcon console keeps its command history across starts, in the same file as `ql_rcon` (`~/.ql_zmq_rcon-<host>.history`),
  so both tools find the commands of the other. A command that holds a password is not kept.
* The command line of the rcon console has the keyboard when the window is activated and after a click into the output,
  so the next command can be typed without another click. `Ctrl+A` and `Ctrl+E` go to the start and the end of the line,
  `Ctrl+Shift+A` selects the whole line.
* **Fixed:** "Fetch completions" showed the cvars whose flags sit in neighbouring slots (`AL com_hunkMegs "384"`)
  in the console instead of collecting them silently.

### Internal

* The Linux binaries of the release (`ql_rcon`, `ql_stats`, `plugin_migration`, `ql_demo`, `ql_sigscan` and QL Deck)
  are built on Ubuntu 24.04 and need glibc 2.39 at most. `ubuntu-latest` is Ubuntu 26.04 now, and `ql_demo` of 0.9.2
  needs glibc 2.43, which Debian 13 does not have. The assets keep the `ubuntu-latest` in their names.
* The CI no longer uploads `run_server_shinqlx.sh` and `shinqlx_log.yml` as artifacts; they moved to
  `packaging/data/share/shinqlx` and are part of the package.
* `tools/server_rig` is no longer part of the repository.
* The minimum versions of `serde` and `serde_json` are the patched ones: `serde_json` before 1.0.157 has three
  advisories, and `serde` 1.0.229 is yanked.
* `jiff` replaces `chrono` in shinqlx, `ql_zmq` and QL Deck, because `chrono` is unmaintained
  (RUSTSEC-2026-0543). `chrono` stays in the dependency tree for `log4rs`.
* `tikv-jemallocator` is 0.8 (jemalloc 5.4). `detour` and `tikv-jemallocator` have an upper bound now, so that a new
  minor version is taken on purpose.
* The CI tests QL Deck with the minimal versions of its dependencies too.
* The imports are grouped per module (`imports_granularity = "Module"` in `.rustfmt.toml`) instead of per crate, so a
  `use` names one module and no nested paths.

## 0.9.2 (2026-12-12)

Changes since 0.9.1.

### shinqlx

* **New feature `target-push-fix` (default, part of `patches`):** a fix for converted Quake 3 maps. A `target_push`
  without the `BOUNCEPAD` spawnflag made the server send a sound without a sound index to the clients, which then tried
  to load a sound with an empty name and could crash. Quake 3 plays `windfly.wav` there; the game module of Quake Live
  lost that branch. The feature drops every sound without an index (hook on `G_Sound`), so such a push works and stays
  silent.
* **New feature `botlib-route-fix` (not in the default features, part of `patches`):** the server could crash while
  bots played, on every map with bots, most often with bots only. The botlib of the engine keeps its routing caches
  in `clusterareacache[cluster][area]`; cluster 0 holds the areas outside of every cluster and has no areas, so its
  list starts where the list of cluster 1 does. A route to an area without a cluster put a cache without data in that
  slot, a later route to the first area of cluster 1 was served from it, and `AAS_PredictRoute` (called by the bots with
  `bot_predictobstacles 1`) read reachabilities behind its end. The feature replaces `AAS_AreaRouteToGoalArea` and
  reports no route whenever the start or goal area has no cluster. The engine found no route from such a start area
  before, and the caches of such goal areas carried no data. If the engine function is not found, the log says so and
  the bots stay as they were. Until then `set bot_predictobstacles 0` avoids the crash.
* **Review of recordings:** when a recording of a match is complete, the thread that wrote it looks through it for
  moments worth a review by the admins, as `ql_demo findings` does: players without any input, damage to team mates,
  repeated gaps in the commands and, as suspicious findings, railgun hits fired in the first command on the target
  and a view that stays on an enemy while firing far more often than that of the other players (`tracking`, bots and
  spectators left out). The `.json` file of the recording notes the findings with the moments to look at (`findings`) and the
  thresholds (`review`), and the log names them. A suspicious finding asks to keep the recording, with
  `"source": "auto"` and the same retention as `!request demo`; nobody is told in the game. The cvars `qlx_demoReview`,
  `qlx_demoReviewWarmup`, `qlx_demoAutoRequest` and `qlx_demoReviewAfkSeconds`, `…TeamDamage`, `…GapMs`, `…Gaps`,
  `…RailHits`, `…RailPercent`, `…TrackFrames`, `…TrackPercent`, `…TrackFactor` switch it and set the thresholds. Findings are hints, never a verdict.
* A request to keep a recording notes whether someone asked or the review (`source`); a request of the review never
  replaces one of a player or plugin, nor the other way round.
* Python: `Recording.findings` with the new class `DemoFinding` (kind, suspicious, player, text, moments in
  milliseconds), `Recording.reviewed` and `DemoRequest.source` (`"manual"` or `"auto"`), also in `demo_finished`.
  `!demos` marks recordings only the review asked to keep with `requested by the review`.
* New recordings note the ammunition players are armed with (the cvars `g_startingAmmo_…`). The format keeps its
  version; earlier readers pass over it.
* **Fixed:** the scoreboard trim of 0.9.0 and 0.9.1 did not help with long scoreboards. The game module notices itself
  that a scoreboard of `scores_ca`, `scores_tdm`, `scores_ctf`, `scores_ft`, `scores_ffa` or `scores_rr` is too long
  and sends the short `smscores`, so the trim never saw it. The trim now lets the game build the scoreboard again with
  as few players left out as needed: spectators first, then the lowest ranks of the larger team, down to
  `qlx_scoreboardMinPerTeam`; the player who gets the scoreboard always stays. The values of the remaining players are
  no longer set to zero, and the cvars `qlx_scoreboardBudget`, `qlx_scoreboardFullPerTeam` and
  `qlx_scoreboardLightPerTeam` have no meaning any more. The `server_command` event sees the scoreboard that is sent.
* **Fixed:** a value in the memory of the server or the game that shinqlx did not know, such as the item type of the
  keys (`item_key_silver`, `item_key_gold`, `item_key_master`), was undefined behaviour. All such values are now read
  safely; `Game.round_state` raises a `ValueError` for an unknown round state.
* **Fixed:** `Plugin.player`, `find_player`, `find_by_name_or_id` and `teams` handed back copies of the players
  instead of the `Player` objects they were given, as minqlx does; now `Plugin.player(p) is p` holds again. The
  `player_list` of these methods and of `colored_name` and `client_id` may be any iterable of players, as the stubs
  say, no longer only a list or tuple. `client_id` of a `Player` whose name is a number below 64 is the player's own
  client ID, no longer that number.
* A name in a list or tuple of command names that is no string raises a `ValueError` in `Command`,
  `Plugin.add_command` and `Plugin.remove_command`; it was left out silently. A command without any name, which can
  never be called, is still registered as in minqlx and now logs a warning.
* **Fixed:** `Plugin.remove_command` and the check for duplicate commands took the names `["foo", "foo"]` for the
  same as `["foo", "bar"]`. `Plugin.add_command` kept a command refused as a duplicate in `Plugin.commands`.
* **Fixed:** `run_server_shinqlx.sh` started the server without shinqlx, with nothing but an error line, when it did
  not find the library: `return 1` does not end a script that is run, and the second check tested the wrong variable.
  The script now stops with exit code 1 and starts nothing. It finds the library of the active Python environment
  through `importlib`, so it works in environments made with `uv venv`, which have no `pip`, and picks the file that
  fits the running Python when several are installed. `SHINQLX_LIBRARY` names another library. The script also
  works from any directory, keeps `LD_PRELOAD` and `LD_LIBRARY_PATH` values that are already set, and is executable.
* **The package installs the files for setting up a server** into `share/shinqlx` of the Python environment (`pip
  install` and `uv pip install` put them there): `run_server_shinqlx.sh`, the new example `run_server.sh` for several
  servers on one host, the new supervisor example `supervisor/quakelive.conf` and `shinqlx_log.yml`. They were only in
  the source distribution, or in the repository. `run_server.sh` reads the RCON and stats passwords of every
  server from its own files `zmq_rcon_password` and `zmq_stats_password` in `fs_homepath`, and refuses to start if a
  file is missing, empty or accessible to other users. In the repository the files moved to
  `packaging/data/share/shinqlx`.
* Processes that the server or a plugin starts (`subprocess`, `os.system`) no longer inherit the preload of the library.
  The library removes itself from `LD_PRELOAD` as soon as it is loaded in the server and leaves other entries in the
  variable alone. Before, every child loaded the library and libpython again, and it printed loader errors when the
  child could not find libpython.

### ql_rcon

* **Fixed:** the local help of `!commands` and `!cmds` says that they show the most recently executed commands, not the
  commands that the plugins offer.
* **Fixed:** `--save-server` saves a given color as well, and without a given or typed password a saved password stays.
* **Fixed:** after a typed list command such as `cmdlist`, other lines of the server, like chat, no longer keep the
  console reading the list.
* **Fixed:** replies that the server sends in pieces, like those of `status`, `serverinfo` and `cvarlist`, are shown
  line by line instead of one line for every piece, and spaces at the begin of a line stay.
* **Fixed:** the columns of `status` stay in line behind names with color codes.

### ql_rcon and ql_stats

* **Fixed:** a server file is replaced as a whole, so a failure while saving no longer leaves it empty or cut off.
* **Fixed:** tables written inline, like `rcon = { host = "…" }`, are read and keep their other values when saved.

### ql_stats

* **Fixed:** `ql_stats` ends quietly when the reader of its output, like `head`, closes the pipe.

### ql_demo

* New command `findings`: lists moments of recordings worth a review by an admin, with what was measured. It finds
  players without any input while alive in a running round, damage to team mates (telefrags aside), repeated gaps in
  the commands of a player, and railgun hits fired in the very first command that aimed at the target. Every threshold
  can be changed by an option; `--warmup` looks at the warmup too. The findings are hints, never a verdict. The last
  line counts the findings of every kind, to see how a threshold works on the recordings of a server.

### ql_deck

* **New tool QL Deck:** the window `ql_deck` lists the recordings of a local folder or of a server reached over SSH,
  by default only the finished ones, with their players and the reasons of the requests, and exports a recording as
  `.dm_91` demos for the chosen players. The list can be sorted by every column and searched for maps and players.
* `ql_deck` opens rcon consoles and stats feeds of several servers in tabs, also of servers without recordings such as
  minqlx servers. The tabs can be reordered by dragging or with the keyboard; the recordings of every server have a tab
  of their own.
* The consoles complete commands, cvars, values, maps and plugin commands like `ql_rcon`, with its local help, and use
  what `ql_rcon` has collected about a server without changing it. Marked text of a console and all of it can be
  copied to the clipboard.
* Connections can be saved under a name and deleted; the server files of `ql_rcon` and `ql_stats` and the hosts of
  `~/.ssh/config` are offered. Saved passwords are stored in clear text in files of the user.
* On Windows `ql_deck` also offers the saved sessions of PuTTY and connects to them with `plink`, so their keys and
  Pageant work.
* A recording can be previewed in three dimensions: the map with its textures and light, the animated player models
  with names and view directions, which can be switched off, weapons, projectiles, explosions and items, with sound, and a camera that follows a
  player or flies freely. Shotgun blasts show the way of every pellet, railgun trails are those of the game, lying items have their models, flags brought home are moments, rockets, plasma and the map are heard as long as they are there, and pauses of the game are marked and can be skipped, in videos as well. The picture tells the score, the clock and what the followed player picks up. It begins with the countdown to the match. A time line and a list beside the picture mark the
  countdowns to the match and the rounds, the ends of the rounds, kills and requests. Below the picture the chat, console lines and center prints appear as the recording runs;
  team chat and tells only on request. Maps, textures, models and sounds come from a chosen folder with the game or
  `.pk3` files, or are fetched from the server over SSH. The players can be listed by team and by whether they are
  alive.
* In games of two teams a preview can show health and armor of both teams in the upper corners of the picture, and on
  request their weapons and ammunition.
* For the followed player a preview and its videos show a head-up display after that of the game: health, armor,
  ammunition, power-ups and a weapon bar, in three sizes and with the weapon bar placed as the game offers it. The
  weapon bar can hide a while after a change of the weapon.
* On request a preview and its videos follow the killer: a while after the followed player died the view goes to who
  killed them, then to the next killer and so on, until the followed player is back. Without a killer to go to it can
  go to someone alive instead. How long the view waits can be chosen, from 1 to 10 seconds.
* A preview remembers the camera and the options of picture, sound, lists and messages for all previews and for the
  next start.
* On Windows the program `ql_deck` has an icon.
* Player names in a preview keep their color codes (`^1` to `^7`): in the team overlay, the list of players, the names
  above the players and the line of the followed player.
* Before every round of a preview the announcer of the game counts down, in one of its three voices.
* A marked section of a preview, or all of it, can be exported as `.dm_91` demos for the chosen players or as an `.mp4`
  video with sound; the video needs `ffmpeg`. The settings are shown first. The video can hold the messages of the server, team chat and tells only on request.
  Without `ffmpeg` they tell how to install it on Windows, macOS and Linux, and a program can be chosen.
* Everything can be done with the keyboard (`F1` lists the shortcuts). `ql_deck` is meant for Linux, macOS and Windows
  and is built from the source tree; on Linux this needs the headers of ALSA.
* On macOS `ql_deck` comes as `QL Deck.app` with its icon, one program for Apple Silicon and Intel. The full CI run
  offers it for download, as well as the program for Windows and an archive for Linux.
* The list of recordings shows `auto` instead of `yes` when only the review of the server asked to keep a recording,
  and the details name the review as the one who asked.
* The preview lists the findings of the review as moments and marks them on the time line, suspicious ones in magenta
  and the others in cyan; the check mark "Findings" hides them. `F` and `Shift+F` jump to the next and previous finding.

### ql_sigscan

* **New tool `ql_sigscan`** (see [ql_sigscan/README.md](ql_sigscan/README.md)) for finding the functions shinqlx
  hooks, in the engine and in the game module. `generate` builds a unique byte pattern with mask for a function
  address, `verify` checks stored patterns against a binary after an engine update, `xref-string` lists the functions
  that use a text, `call-table` lists the call table the game module hands to the engine and `import-slots` the slots
  of the engine import table that the game module calls. `verify --strict` also lists the displacements and
  immediates that a pattern keeps exact, although `generate` would make them wildcards, so that the patterns that an
  engine update is likely to break can be found beforehand. The tool is built for Linux, macOS and Windows and comes
  with the release assets like the other tools.

### Internal

* The engine and the game module are found through the program headers that the dynamic loader lists
  (`dl_iterate_phdr`) instead of `/proc/self/maps`, which also gives the path of the game module. The dependency on
  `procfs` is gone. The `clientkick-fix` patch changes the memory protection of the game module itself and restores the
  protection the loader gave the segment, so the dependency on `region` is gone as well; the feature is now Linux only,
  as the engine functions are.
* The patterns of the engine and game functions that kept displacements or immediates exact (stack frame sizes, string
  addresses, struct offsets) were generated again with `ql_sigscan generate`, so that they no longer depend on them;
  `ql_sigscan verify --strict` lists such bytes. `G_StatsMedal` and `G_StatsFlagStatus` have their own masks now.
  `Zsock_SetRouterMandatory` keeps its pattern, as it is not unique without them.
* The functions that are looked up are split by where they live: `EngineFunction` (found by pattern in the engine),
  `GameFunction` (found by pattern in the game module) and `VmEntry` (`G_InitGame`, `G_ShutdownGame` and `G_RunFrame`,
  read from the call table of the game module). `QuakeLiveFunction` wraps the three. The patterns that never worked
  (`G_InitGame` was a copy of `Com_Printf`) are gone. Public API change of `quake_live_functions` (minor bump for
  `0.y.z`).
* The errors are split too: `InitError` for everything that ends the setup (module or function not found, detour could
  not be created or enabled, scripting failed), `QuakeLiveEngineError` for the lookups at runtime (entity, client, id,
  null pointer), which wraps an `InitError` as `Unavailable` where a runtime call needs a function that was not found.
  The pattern search returns `SearchError` (`NoModule`, `NoMatch`) instead of `None`.
* Dependencies that several crates of the workspace use are declared once in `[workspace.dependencies]` of the root
  `Cargo.toml`; the crates only add the features they need on top.
* The structures of the engine are compared with the 64-bit and the 32-bit dedicated server. The static server state
  and its list of challenges, of which only the client array is used, now have the layout of the engine.
* The structures and enums are compared with the 64-bit and the 32-bit game module; the entry of the admin command
  table now has the layout of the game module, and tests pin the layout of the entity, the client, the level and the
  item of the game module.
* The crates follow the Rust style guide of Google: imports name what they use (only the preludes of shinqlx are
  imported as a whole), free functions are called through their modules, loops replace `for_each`, and arguments that
  are only read are borrowed. The public functions of `ql_zmq` that only return a value are `#[must_use]`.
* The plugin API reads what it is given into its own types: a player (`PlayerRef`), a list of players
  (`PlayerList`), a team, privilege level or holdable (`MemberName`), the names of a command (`CommandNames`) and a
  player of a database (`DatabasePlayer`). Each rule of minqlx for these arguments now lives in one place; tests
  through Python pin what the methods accept.
* shinqlx separates its core from the engine (ports and adapters): `src/domain` defines small ports for the console,
  the command line, the cvars, the configstrings, the players, the changes to a player, the level, the entities, the
  changes to an entity, and the commands to and from the clients. The adapters in `src/engine` implement them on the
  running server, and `composition.rs` hands them out. The commands, the hooks that only read or write cvars,
  configstrings or the console, the Python functions `kick`, `send_server_command` and `client_command`, the stats
  feed and the recording of demos use the ports; the core code, `maps` and `workshop` know no engine type, which a test
  checks. The tests run on in-memory fakes instead of engine mocks. Hooks that call the original functions of the
  engine and the capture of raw engine memory stay with the engine on purpose. No change for plugins or operators.
* Review of the code against the Rust rules: the workspace lints warn on `&Option<T>` (`clippy::ref_option`); functions
  take `&str` instead of `&String`; `Cli::resolve` of `ql_rcon` and the display names of the native plugins no longer
  return a `Result` that cannot fail; tuple aliases became named types (`LearnedCvar` instead of `CvarRange`, a
  `HeldCommand` struct in the reliable guard, a `WorldspawnRead` enum in the map scan, which cannot be both read and
  failed); `ql_zmq` names the layout of the stats output and `ql_sigscan` the kind of string match instead of passing
  a bool. The key handling of the preview in `ql_deck` and the registration of the Python module are split into
  smaller functions, and the five team chat channels share one function.
* `composition.rs` holds the replaceable adapters of the ports in one generic `Port` with one reset guard for the
  tests, instead of twelve copies of the same static, getter and guard. The cvar, console, configstring and players
  ports report an unavailable engine with one `EngineUnavailable` instead of four identical error types.
* The tests of 24 event dispatchers run the eight hook scenarios (no handler, exception, `None`, `RET_NONE`,
  `RET_STOP`, `RET_STOP_EVENT`, `RET_STOP_ALL`, a string) through one shared helper instead of eight copies each, which
  removes about 5,700 lines of test code.
* The native `essentials` plugin keeps only thin command wrappers in `essentials.rs`; the vote checks, the information
  commands (`id`, `players`, `disconnects`, `commands`, `db`, `seen`, `time`, `help`) and the sound playback moved into
  the submodules `votes`, `reports` and `sounds`.
* `tools/server_rig` starts a local server from a profile of a real server (its `server.cfg`, plugins and Python
  environment) with the local shinqlx build, a fake Redis, invented answers for the rating services and a block for
  all other network access of the Python plugins. Its `smoke` command drives bots through map changes and reports
  tracebacks that the block did not cause; `--library` takes another build of the library, and a probe plugin runs
  Python code in the server through `rcon "pycmd …"`.
* `ql_sigscan` needs `object` 0.40 or newer, which changed the ELF flags and constants to newtypes; the build with
  minimal versions failed with 0.37.

## 0.9.1 (2026-11-29)

Changes since 0.9.0.

### shinqlx

* **Fixed:** with `qlx_demoRequireHuman 1`, the default, recordings did not recognize human players, because the
  address of a client was read from the wrong place; nothing was recorded although someone was playing.
* **Fixed:** `uptime()` is measured with the monotonic clock, so a change of the system time no longer distorts it.

### ql_demo

* **Recordings stay readable:** the version of the format of a recording only rises with incompatible changes, and
  `ql_demo` reads every version from that of 0.9.0 up to its own; for a newer one it asks for a newer build
  ([ql_sqx/FORMAT.md](ql_sqx/FORMAT.md)). The `.json` file next to a new recording names the version as `format`.

### Internal

* The layout of the client structure of the engine is taken from the instructions of the dedicated server throughout;
  an ignored test compares it with a server binary (`src/engine/engine_layout_tests.rs`). The message and network
  buffer structures follow the server in the same way.

## 0.9.0 (2026-11-29)

Changes since 0.8.0.

### Changed behaviour

Check these when you upgrade.

* **The feature `patches` no longer enables `fps-patch`.** Name `fps-patch` itself to keep it. With it, `sv_fps` of
  `server.cfg` now applies, and the `server.cfg` that comes with the server sets 40.
* **The `StatsListener` is off by default:** `stats_listener()`, `_stats` and the cvars `zmq_stats_*` moved behind the
  new Cargo feature `zmq-stats`; `minqlx.StatsListener` and `minqlx.stats_listener` are gone without it. The stats
  events work without it, see below.
* **`hiredis` is optional.** `pip install shinqlx` no longer installs it; `pip install "shinqlx[hiredis]"` or
  `pip install hiredis` does, and `redis` then uses its C parser as before. Without it `redis` falls back to its own
  Python parser, which only matters for replies of about ten thousand entries and more (a third faster with
  `hiredis` in a local measurement; a reply of ten fields takes the same time). The whole range of the commands that the
  wrapper and the plugin collections use (strings, hashes, sets, lists, sorted sets, `scan_iter`, pipelines,
  `WATCH`/`MULTI`) behaves the same with `redis` 5.0.8, 8.1.0 and 8.2.0, with and without `hiredis`.
* **`CvarFlags` and `DamageFlags` are real bit flags** (built on the `bitflags` crate). A value is a set of flags like
  `enum.IntFlag`: `CvarFlags.ARCHIVE | CvarFlags.LATCH` is a `CvarFlags`, `CvarFlags(33)` creates the same value from an
  integer, `flag in flags` tests a flag, iterating gives the members that are set, `^` and `~` work too, and `print`
  shows `ARCHIVE | LATCH`. They still convert to `int` (`int(flags)`, `__index__`) and compare equal to their integer, so
  `set_cvar(..., flags)` and the constants `CVAR_*` and `DAMAGE_*` keep working. The result of `|` and `&` is no longer
  an `int`, so `isinstance(flags, int)` is `False`.
* **Text cannot start a second console command:** `opsay` replaces `;` and line breaks, `center_print` replaces `"`,
  and `change_map`, `play_sound` and `play_music` raise a `ValueError` for a map name, factory or path with `;`, `"` or
  a line break. `console_command` stays as it is. See "Changes in behaviour" of the migration guide.
* **`load_plugin` and `unload_plugin` log no error for a wrong request**, as in minqlx and in 0.7.0: they only raise when
  the plugin is not loaded (`PluginUnloadError`) or does not exist, so a caller that catches the exception no longer
  produces an `ERROR` line for it. Errors of the plugin code (import, constructor, missing class, no `Plugin`
  subclass) are still logged once with their traceback and raised. `reload_plugin` logs every failure once. The start
  and `!loadall` keep logging every plugin from `qlx_plugins` that cannot be loaded, also a missing one, followed by
  the line `Plugin 'x' from qlx_plugins could not be loaded, see the error above.`
* **Records of shinqlx itself no longer pass through the Python logger.** Messages such as `Loading plugin '…'...`,
  `Unloading plugin '…'...`, the messages of `late_init`, the warning for an unknown return value of a handler or
  command and the unknown game state go straight to the log configuration. A handler that a plugin attaches to the
  logger `shinqlx` no longer receives them; records of plugins and libraries still reach the log through the handler of
  shinqlx, with their traceback. `shinqlx.log_exception(plugin)` writes under the logger of the plugin as before.
  Records carry the Python name of the function in `func`.
* **The name of a command in the warning for an unknown return value** is written as `["name"]` instead of `['name']`.
* **`Plugin.tell` calls `TellChannel.reply` directly**, so a Python override of `TellChannel.reply` no longer sees
  these tells. `Plugin.add_hook` and `Plugin.remove_hook` both call the method of the event dispatcher, so a subclass of
  `EventDispatcher` can override either of them.
* **`ql_rcon --color always-ansi` is not accepted any more**, use `always`.

### shinqlx

* **`fps-patch` allows other frame rates:** `sv_fps` is no longer read-only but latched. Values from 10 to 250 can be
  set in `server.cfg`, on the command line or in the console and take effect with the next map, the default stays 125.
  Other values are rejected. Note that the `server.cfg` that comes with the server sets 40, which now applies. It also
  fixes that the server stayed at 40 with `+set sv_fps` on the command line: the cvar is changed where the engine
  registers it, for the engine and the game alike, instead of patching the memory of the game module.
* **Scoreboard trim for `scores_ca`, `scores_tdm`, `scores_ctf`, `scores_ft`, `scores_ffa` and `scores_rr`:** the engine throws away a server command of 1023 bytes or more, and the game then
  sends a stub without players. With many players the trim cuts the scoreboard back in steps (values of spectators and
  of the ranks beyond `qlx_scoreboardFullPerTeam` set to zero, ranks beyond `qlx_scoreboardLightPerTeam` and spectators
  dropped, finally rows from the larger team down to `qlx_scoreboardMinPerTeam`), only as far as the whole command
  needs to fit `qlx_scoreboardBudget` (default 1000 bytes). The row of the player who gets the scoreboard always
  stays. `qlx_scoreboardTrim 0` switches it off, the console command `scoreboard` shows the counters. In `ffa` and `rr`, which have no teams, all rows count as one group.
* **Reliable guard against "a reliable command was cycled out":** the engine keeps 64 reliable commands per client,
  and at the end of a match with 20 or more players the burst of `castats`, scoreboard, print and chat commands can
  run the ring over. The guard holds back `castats`, `print`, `chat`, `tchat`, `cp` and `scores*` for a client whose
  ring is filling up (`qlx_reliableWatermark`, default 32), hands them out again over the following frames
  (`qlx_reliableBurst` per client, default 8, and `qlx_reliableGlobalBurst` for all clients together, default 64) and
  never drops one: a command that waited 40 frames goes out regardless, and with 128 commands waiting for a client
  further ones are sent straight through. Everything else, configstrings included, is sent immediately.
  `qlx_reliableGuard 0` switches it off, `qlx_reliableRing` lowers the assumed ring size for test rigs. The console
  command `reliable` shows the counters, `reliable reset` clears them. See the new page "Reliable commands and scoreboards" in the
  documentation. Waiting `print` commands of one client are merged into one command of up to 980 characters, so a burst
  of console lines takes fewer places of the ring (`qlx_reliableMergePrints 0` switches that off). In the test rig with
  48 bots and a ring of 16 the guard cut the commands that arrive at a full ring from about 4000 to about 900 without losing any.
* **New cvar `qlx_noDebugEvents`** lists the events that do not write a `debug` line to `shinqlx.log`. It replaces the
  built-in list (`frame`, `set_configstring`, `stats`, `server_command`, `death`, `kill`, `command`, `console_print`,
  `damage`, plus the new `cvar_changed`, `item_touch` and `weapon_fired`); an empty value logs all events.
* **Frequent events only run when somebody listens:** `damage`, `weapon_fired`, `item_touch`, `cvar_changed`,
  `objective`, `kamikaze_use` and `kamikaze_explode` are no longer handed to Python while no plugin hooks them and
  the debug log has no line for them (see `qlx_noDebugEvents`). Hooking them later takes effect immediately.
* **New event `objective`, after minqlxtended:** `handle(player, kind, count)` goes off when a player scores in a
  team mode. `kind` is a member of the new string enumeration `Objective` (`capture`, `return`, `assist`,
  `base_defense`, `carrier_defense`, `frag_carrier`), `count` the new value of the counter. The server compares the
  counters once per frame, only while somebody listens. The event cannot be cancelled.
* **New events `medal` and `flag_status`, after minqlxtended:** `handle(player, medal, total)` goes off when a player
  is awarded a medal, `handle(team, status, player)` when a flag is taken, dropped or back at its base (`team` is a `FlagTeam`, `status` a `FlagStatus`, both
  string enumerations; `player` may be `None`). Both come from the
  functions of the game module that build the `PLAYER_MEDAL` and `FLAG_STATUS` stats messages, which shinqlx finds by
  byte pattern, so they need no `zmq_stats_enable`. The events cannot be cancelled.
* **Stats events without `zmq_stats_enable`:** `stats`, `game_start`, `game_end`, `round_end`, `team_switch`, `kill` and `death` no
  longer need the ZMQ stats socket. The game module hands every stats message to one function of the engine; shinqlx
  hooks that function (its address is read from the import table of the game module), writes the JSON with the
  `FastWriter` of the game module and hands the message to the plugins in the next frame. With `zmq_stats_enable` set
  the messages still come from the socket, so nothing is dispatched twice. `game_end` follows the same way: the
  game module reports the match through a second function of the engine, which is hooked as well. No event needs
  `zmq_stats_enable` any more. With the new Cargo feature `zmq-stats` the `StatsListener` runs when `zmq_stats_enable`
  is set, and the hook stays silent then. The warning "Some events will not work because ZMQ stats is not enabled" is
  gone.
* **More string enumerations:** `GameTypes` (the short names of `Game.type_short`, with `long_name`), `VoteTypes` (the votes of
  the game), `StatsTypes` (`TYPE` of the stats data), `ChatChannels` (the names of the channels) and `EntityTypes` (the
  types of the entities, as `shinqlx.entities` reports and filters them). Like `Events` and `Medal` they are `str`
  enumerations: a member equals and hashes like its string, and the API keeps returning plain strings.
* **Entities at runtime:** `shinqlx.entities(in_use=True, etype=None)` returns frozen `EntityInfo` snapshots (`id`,
  `classname`, `etype`, `type_id`, `position`, `in_use`), and `shinqlx.remove_entity(entity_id)` frees an entity from
  number 64 on, and `shinqlx.move_entity(entity_id, x, y, z)` puts an entity at a standstill at a new position and
  links it again, through the import table of the game module (rig-verified), and `shinqlx.spawn_entity(classname,
  keys=None)` spawns any entity with any keys like the entity string of a map does, by filling the spawn variables of
  the game module and calling its spawn function (rig-verified). The type stubs know the 107 entity classes of the
  map editor: `spawn_entity` has one overload per classname with the keys of that class as a `TypedDict` (the stubs are
  checked against `entity_classes.rs` by a test); other classnames take any keys. At runtime `strict=True` (the default) refuses a key
  that a known class does not read; `strict=False` passes it. The classname of a free slot is empty
  instead of crashing the read.
* **Installed maps:** `shinqlx.maps(gametype=None)`, `map_info(name)`, `factories()`, `factory_info(factory_id)` and
  `Game.map_info` tell what the files of the server say about its maps: the `worldspawn` of the BSP, the arena blocks
  of `scripts/*.arena` and `arenas.txt` (mapped by the short name in the block, like the engine does), and the
  `.factories` files, from the base game, the home directory and the workshop items. The frozen classes `MapInfo`
  (`name`, `longname`, `author`, `gametypes`, `arenas`, `sources`, `has_levelshot`, `has_preview`, `has_aas`),
  `ArenaInfo`, `FactoryInfo` and `MapSource` (`kind`, `pk3_path`, `workshop_id`, and which of the files it holds) carry
  the result; they never contain a path of the server. The game types are members of `GameTypes`, the kind of a source
  is the new `MapSourceKind`, and the ids of the factories of the base game are the new string enumeration
  `Factories`; an id of a server of its own stays a plain string. A thread of its own with the lowest priority reads
  the archives with the `zip` crate and does not touch the engine's file system (which is not thread-safe); a server
  with one core needs about ten seconds for 600 maps, and with four workers about three. Until the scan has finished
  the functions return empty results, so a plugin asks later, e.g. with `delay`. `reload_maps()` scans again in the
  background. The cvar `qlx_mapsScan` (default `1`) turns the scan off with `0`; `2` compares it with the scan of the
  engine's file system and logs the differences. The result matched the engine on 604 maps.
* **Properties for the state of a player, after minqlxtended:** `Player.location`, `speed`, `weapon_loadout`,
  `ammo_counts`, `powerup_times` and `flight_state` read and write what `position()`, `velocity()`, `weapons()`,
  `ammo()`, `powerups()` and `flight()` handled, as `Vector3`, `Weapons`, `Powerups` and `Flight` objects. The methods
  of minqlx stay with the same signatures and now run on the properties. Assigning `flight_state` first gives the
  player the flight holdable.
* **New event `weapon_fired`, after minqlxtended:** `handle(player, weapon)` goes off for every shot of a player,
  before the game fires the weapon. `weapon` is the number that `Player.weapon()` returns. The event cannot be
  cancelled and is not logged by default (see `qlx_noDebugEvents`). The game function `FireWeapon` is found by byte
  pattern.
* **New event `cvar_changed`, after minqlxtended:** `handle(cvar_name, old_value, new_value)` goes off after the value
  of a cvar changed, whoever changed it. It is found by a detour of `Cvar_Set2`. The event cannot be cancelled, and a
  handler that changes cvars does not trigger the event again.
* **New event `item_touch`, after minqlxtended:** `handle(player, entity_id, classname)` goes off before the game
  processes the touch of an item by a player (map items and dropped items). Stopping the event keeps the player from
  picking the item up. The game touches an item in every frame in which the player overlaps it, also when the player
  cannot pick it up, so the hooks should be cheap.
* **Workshop items at runtime:** `!workshop add <id>`, `remove <id> [purge|keep]` and `list [all]` of the built-in
  `workshop` plugin install items through the engine command `steam_downloadugc` while the server runs, mount them at
  once (a second `add` of an item that is still downloading does not start it again and shows the progress, a failed
  download is reported with its `EResult` code, and `add` of an item that is on the disk checks Steam for a newer
  version), keep the `workshop.txt` of the home path (comments and order stay; the engine does not merge it with the one of
  the base path, so the plugin copies that one into the home path with the first change) and scan the maps again.
  `remove` refuses an item that the running game uses. `purge` also deletes the item directory and its entries in
  `appworkshop_282440.acf` (a later `add` downloads the item again without a restart); without it the shared files stay.
  New cvars `qlx_workshopFile`, `qlx_workshopPurge`, `qlx_workshopWarnPk3` (default 350: warns above that many `.pk3` files, because the engine overflows its info strings from about 380 and runs out of memory from about 750; `com_zoneMegs 64` helps) and
  `qlx_workshopPermission`. `reload_maps()` now reads the search paths of the game anew with the next frame, so items
  installed later are found.
* **New event `item_pickup`, after minqlxtended:** `handle(player, entity_id, classname)` goes off after a player
  really picked an item up (the item is gone after the touch). It cannot be cancelled; use `item_touch` for that.
  Unlike minqlxtended it also hands over the entity id, and the second argument is the entity's class name.
* **New in `Redis`, after minqlxtended:** `get_flags(players, flag, default=False)` reads a flag for many players with one
  `MGET`, `close_shared()` closes the connection that the plugins with the default configuration share, and
  `with self.db as db:` connects on entering and closes on leaving.
* **New opt-in feature `race-hooks` for race maps**, after the idea of the QLRace fork of
  minqlx, but found by byte pattern instead of a fixed offset. After `G_InitGame` the touch function of the entities
  `trigger_multiple` with the message `race_point` (with a `target` or `targetname`), `race_point` and
  `trigger_multiple` with the message `target_init` is replaced: touching a start point a second time no longer
  resets the run time (not for points without spawnflags and for `notr` points), the run time is kept in
  `flagruntime`, and `target_init` resets armor, health, weapons, powerups and holdable item unless its spawnflag
  keeps them (1 armor, 2 health, 4 weapons, 8 powerups, 16 holdable item, 32 removes the machine gun). Checked in the
  test rig on `campgrounds`: the function is found at the same place as in the fork and 14 entities are replaced; the
  behaviour with players on a race server is not tested yet.
* **The stats listener sets the ZAP domain only together with a stats password.** Without a password the subscriber
  no longer announces the domain `stats`; with the draft build of libzmq (`draft-api`, as used by `ql_rcon` and
  `ql_stats`) no stats arrived otherwise. The same applies to `ql_stats`.
* **`Game.round_state` and the enumeration `RoundStates`** give the round state of the engine: `pregame`,
  `round_warmup`, `round_shuffle`, `round_begun`, `round_over` and `postgame`. The property is read-only and, like
  `Game.state`, equal to its member. It is read from the game module on every access, so it needs neither
  `zmq_stats_enable` nor an event; game types without rounds stay in `pregame`. Only in the `shinqlx` namespace.
* **The level structure of the game module** lacked the field `timeInitialKeySpawn`, so every field behind it was read
  eight bytes too early. This affected `mapIsTrainingMap`, which `allow_single_player` writes.
* **A dispatched event is only described in the debug log if debug logging is enabled.** Before, `str()` of every
  argument ran for each event that is not on the list of silent events, also with debug logging off.
* **A crashed server that hangs in the cleanup of the engine now ends** after 10 seconds with the signal and a core
  dump, so that `supervisor` or `systemd` can restart it. The old handler for `SIGSEGV` never ran, because the engine
  replaces it at start; the new one is put in front of the handler of the engine before the first map is spawned and
  calls that handler after it has armed the timer.
* **Stubs:** `ReplyKwargs` is exported from the stubs of `shinqlx` and `minqlx`. `CvarFlags` and `DamageFlags` return
  flags from the operators and have `__init__`, `__xor__`, `__invert__`, `__contains__` and `__iter__`.
* **Documentation in the stubs:** the stubs of `shinqlx` carry docstrings, so an editor shows the description of a name,
  and the API reference of the documentation is generated from them. `help()` and `__doc__` show the first sentence of
  each description.
* **Optional features in the documentation:** a new page lists the Cargo features and how to build with them, and what
  needs a feature that is not built by default is marked with its name.
* **Corrected types in the stubs**, which can change what a type checker reports: the setter of `Player.colors` takes
  two `int`, `Player.privileges` can be `None`, `Game.map_title`, `map_subtitle1` and `map_subtitle2` are `str`, and
  the parameter of `StatsDispatcher.dispatch` is `data`, as it always was at runtime.
* **Built-in plugins know players by name who are not connected.** `!ban`, `!forgive`, `!silence`, `!unsilence` and
  `!checksilence` also know the 20 players who left last. For a name that no connected player has, `!unban`, `!checkban`,
  `!getperm` and `!seen` (which only took a SteamID64 before) search all names stored in the database on a thread of
  their own, one search at a time, and answer a moment later. A connected player goes first, and nothing happens if
  several players match; for players who are not connected, the caller gets their SteamID64s instead.
* **Built-in plugins answer the server console.** A command of a Rust plugin that tells its caller something, such as
  `qlx !players` or `qlx !id` of `essentials`, failed from the console with `ValueError: client_id needs to be a number`
  in the log and no reply.
* **The console has the SteamID of the owner in Rust code too.** `RconDummyPlayer.steam_id` returned `qlx_owner`, but
  the Rust side read `0`: bans and silences from the console were stored as issued by `0`, the chat log named the console
  `RconDummyPlayer:0`, and the database took it for a player without permissions, for example in
  `self.db.has_permission(player, 5)` of a plugin command. The same went for the flags and settings stored per player.
* **`SIGTERM` and `SIGINT` end the server.** The engine only sets two flags on these signals, and with
  `zmq_rcon_enable 1` the server kept running, so a supervisor had to wait for its kill timeout. Now the next frame
  executes `quit`, and if the server does not end within 30 seconds (for example while it loads a map), the process is
  ended with the signal. Without the ZMQ rcon nothing changes, the server ended on them before.

### plugin_migration

* The `decorators` rule warns where converting a registration can change the order of handlers with the same event or
  command and priority: shinqlx registers decorated methods after `__init__` in the alphabetical order of their names.
  The old warning for every class that kept a registration is gone, because it was too general.
* The `default-plugin-access` rule also warns about `Plugin.cointoss`, which shinqlx removed.

### ql_rcon

* **`ql_rcon` completes commands, cvars, maps and values.** The first word is completed with the commands and cvars of
  Quake Live (164 commands from the console guide at https://www.euere.eu/ql/ and the 529 cvars that a vanilla dedicated
  server lists with `cvarlist`, with their flags), anywhere in the name and without regard to case: `gametype` offers
  `g_gametype`, and the names that start with the typed text come first. After `set`, `seta`, `sets` and `setu` it
  completes cvar names, after `set <cvar>` or a cvar itself the default and the values (from the usage of the console
  guide, as a vanilla server reports them and for the `qlx_` cvars of shinqlx), and after `map`, `devmap` and `callvote map` the
  maps and factories. The `qlx_` cvars, the console commands of shinqlx and, after `qlx `, the commands of the standard
  plugins are completed without asking the server; the commands that a server reported replace the standard ones. The
  fixed arguments of these commands are completed too, such as `qlx !workshop remove 7 purge` or `reliable reset`.
* **Descriptions in the completion menu.** Tab opens a menu with one entry per line and its description next to it, also
  for the commands of the standard plugins after `qlx `, the console commands and the `qlx_` cvars of shinqlx. It tells
  what a value means (`g_gametype`: `4  Clan Arena`, 107 cvars with values or bits from the console guide, such as
  `g_voteFlags`) and, for up to 20 names, the first line of their description. Cvars carry `[cheat]`, `[init only]`,
  `[latched]`, `[read-only]` or `[write-protected]`. Where the guide has no text, for the per-weapon cvars such as `g_startingAmmo_*` and for many
  cvars of the server such as `pmove_*` and `g_rr*`, the description comes from the name, the default and Quake III
  Arena; comment lines in `help.txt` mark them.
* **`ql_rcon` learns from the server.** `ql_rcon --fetch-completions` asks once for `cmdlist`, `cvarlist`, `plugincmds`
  and `dir maps .bsp` without showing the output (`--no-fetch-completions` turns it off when the server file asks for
  it), and the names are also added when you type these commands yourself. `ql_rcon` remembers what the server reports
  on its own: the `usage:` line of a command, the default and the `minimum`/`maximum` of a cvar that was queried, the
  factories that `map` without arguments prints, and the cvars that are latched (`<cvar> will be changed to <value> upon
  restarting.`) or read-only (`<cvar> is read only.`).
* **`ql_rcon` keeps a file per server:** `ql_rcon crimson-arena` reads `servers/crimson-arena.toml` from the config
  directory (`~/.config/ql_zmq/` on Linux) and connects with the `host`, `password`, `identity` and `color` of its table
  `[rcon]`; options on the command line win. `--save-server <name>` creates the file (readable for the owner only,
  `ql_rcon` warns about a readable file with a password). Without a password in the options and the file, `ql_rcon` asks
  for it on the terminal. What the server reports is kept in tables of the same file; comments in the file stay. Without
  a server file it goes into the files `completions-<host>.txt`, `completions-maps-<host>.txt`,
  `completions-plugins-<host>.txt` and `learned-<host>.txt` of the config directory. See `ql_rcon/README.md`.
* **Own completions** go into `commands.txt` (all servers) and `commands-<host>.txt` (for example
  `commands-10_0_0_1_27961.txt`) in the config directory, one name per line; empty lines and lines starting with `#` are
  skipped. `maps.txt` and `maps-<host>.txt` do the same for maps, `plugin-commands.txt` and
  `plugin-commands-<host>.txt` for the commands after `qlx `, and `values.txt` and `values-<host>.txt` take lines
  `cvar<TAB>value<TAB>meaning`, which win over the guide. The files are read on every Tab.
* The new console command `plugincmds` of shinqlx lists the commands of the loaded plugins, sorted by plugin and name,
  as they are typed after `qlx` (with `qlx_commandPrefix` where needed), with plugin, permission and usage; the list ends
  with the count. `plugincmds <plugin>` limits it to one plugin. `ql_rcon` completes these commands after `qlx `, and
  `help <command>` for a console command of shinqlx is answered by the console. The server prints the list line by line, so a long list
  is not cut off.
* When the server answers a cvar query (`"g_startingWeapons" is:"4100^7" default:...`), a line below names what the
  value stands for: the set bits of a bit field (`= Shotgun + Chaingun`) or the label of an enumeration (`= Clan Arena`),
  as far as the console guide lists them. Bits the guide does not know show up as `unknown bits 0x...`.
* The output of `cvarlist` is easier to read: the flag letters of the server are put at the end of their cvar line
  (`sv_hostname "..."  [SA]`), and a line below the list explains the letters; `help cvarflags` lists them in full. The
  flags are kept in the `[flags]` table of the server file and show up as `[SA]` in front of the description of a cvar in
  the completion menu.
* **`ql_rcon` uses `reedline` instead of `linefeed`.** Besides the completion menu the history shows the rest of the
  matching earlier command as a grey hint, and server output still appears above the input line. The history files keep
  their names.
* The Quake color codes `^1` to `^7` use the RGB values of the 8 color palette in the console guide (`^1` is
  `0xFF0000`, `^6` is `0xFF00FF` and so on) instead of the 16 terminal colors, so the terminal theme no longer changes
  them; `^0` stays the black of the terminal theme to remain readable. The brighter shade for `print` lines is gone,
  because it only existed for the terminal colors. The terminal needs true color support, otherwise it picks the nearest
  color.
* **`ql_rcon --timestamp`** puts the time of receipt before every line of the output; `--no-timestamp` turns it off when
  the server file turns it on.
* **`ql_rcon` connects to a server without rcon password.** It always asked for the `PLAIN` security with the ZAP
  domain `rcon`, and libzmq rejects an empty password (`Invalid argument`). Without a password neither is set now; with
  a password nothing changes.
* **`ql_rcon` shows a `^` that is no color code (such as `^8`) as text** and no longer drops the text up to the next
  color code.
* **`ql_rcon` no longer keeps a CPU core busy while idle** (about 100 % before, about 0.1 % now). The ZMQ socket is
  polled every 25 ms, one server frame, and received lines are shown at once instead of after up to 250 ms. The input
  is read on its own blocking thread, and the tool runs on a single-threaded Tokio runtime without the `RwLock`s and
  `unsafe impl Send/Sync` around the sockets.

### ql_rcon and ql_stats

* **One config directory and one format for both tools.** The server files and the completion files live in
  `~/.config/ql_zmq/` on Linux. A server file has the tables `[rcon]` (`host`, `port`, `password`, `identity`, `color`,
  `timestamp`, `fetch_completions`) and `[stats]` (`host`, `port`, `password`, `format`, `color`, `timestamp`, `types`,
  `exclude`); without a `host` each takes the host of the other table with its own `port`. Options on the command line
  win. A value of the wrong type or an unknown `format` or `color` stops the start with a message that names the key.
  `ql_zmq/servers.example.toml` is a sample with every key commented.
* **`--color` and `color` take the same values in `ql_rcon` and `ql_stats`:** `auto`, `always` and `never`, without
  regard to case. `auto` means a terminal and no `NO_COLOR` in the environment; `ql_rcon` looked only at the terminal
  before.

### ql_stats

* **Output options:** `--format json|pretty|summary` (`summary` prints one readable line for the common event types such
  as `PLAYER_DEATH`, `PLAYER_CONNECT`, `PLAYER_DISCONNECT`, `ROUND_OVER`, `FLAG_STATUS` and `MATCH_REPORT`, other types
  stay json; `--pretty-print` still works), `--type A,B` and `--exclude A,B` filter by message type,
  `--color auto|always|never` colors the output, and `--timestamp` (`--no-timestamp`) puts the time of receipt before
  each message. The keys of the json output keep the order of the server instead of being sorted. With color, the player
  names of `summary` appear in their colors of the game (`^1` to `^7`); without color the codes are removed. See
  `ql_stats/README.md`.
* **`ql_stats <name>` reads a server file** (`servers/<name>.toml`, shared with `ql_rcon`). The table `[stats]` holds
  `port` (the host of the `[rcon]` table with this port), or `host` as a whole URI, and `password`; options on the
  command line win. `--save-server <name>` writes the table, readable for the owner only, and a warning appears when a
  server file with a password can be read by other users. Without a password `ql_stats` does not ask, as the stats
  interface often has none.
* **`ql_stats` no longer keeps a CPU core busy while idle** (about 100 % before, about 0.1 % now). The ZMQ socket is
  polled every 25 ms, one server frame, the output waits for the next line instead of looking every 100 ms, and the
  tool runs on a single-threaded Tokio runtime without the `RwLock`s and `unsafe impl Send/Sync` around the sockets.

### ql_demo

* **New tool that converts match recordings to demos:** `ql_demo info <recording>` shows what a recording (`.dm_sqx`)
  contains and who played, `ql_demo export <recording>...` writes a `.dm_91` demo for every player, or for those chosen
  with `--client` and `--player`; `--no-private` leaves out team chat and tells. See [ql_demo/README.md](ql_demo/README.md).
* **The recordings come from the new Cargo feature `demo-recording`**, which is off by default and experimental (documentation page "Recording matches"):
  with `qlx_demoRecord 1` the server writes one file per match and deletes old ones as `qlx_demoKeepUnrequestedHours`,
  `qlx_demoMaxTotalMB` and `qlx_demoMinFreeMB` ask. A `.json` file next to each recording lists the players with their
  SteamIDs and the requests to keep it; requested recordings stay `qlx_demoKeepRequestedDays` and are the last to make
  room. An empty server is not recorded. The format of the recordings may still change;
  [ql_sqx/FORMAT.md](ql_sqx/FORMAT.md) describes it.
  Recordings contain the stats messages of the game, without needing the ZMQ stats socket, and the `.json` file holds
  the game type, the match GUID, the result and the scores.
  They also contain every shot with the view angles at that moment, every hit on a living player with the health and armor
  lost, and with the new cvar `qlx_demoUsercmds` (default 1) every command of the players.
  The library `ql_sqx` reads positions, view angles, health and weapons from them, and its `Timeline` tells kills,
  shots, damage, rounds, scores, teams and the warmup.
* **New built-in plugin `demos`** (`r!demos`, not among the default plugins): `!request demo [reason]` keeps the
  recording of a match (`qlx_demoRequestPermission`, default 1), `!demos` and `!demostatus` (level 4) show what is
  recorded. The replies go to the caller only and the commands do not show up in the chat.
* **Python interface for the recordings:** `shinqlx.demo_status`, `recordings`, `recording`, `request_demo` and
  `export_demo` with the classes `DemoStatus`, `Recording`, `DemoPlayer`, `DemoRequest`, `DemoResult`, `DemoScore`, `ExportedDemo` and
  `DemoStates`, and the new event `demo_finished`. The names exist in builds without the feature too, where there is
  nothing to find. They are in the `shinqlx` namespace only.

### Internal

* The API reference is built with `sphinx-autoapi` from the docstrings of the stubs. The doc comment of every item
  that Python sees is the first sentence of its docstring, which `tools/check_docstrings.py` checks in the tox
  environment `stubtest`.
* The functions that walk over all entities (`dev_print_items`, `remove_dropped_items`, `force_weapon_respawn_time`,
  `destroy_kamikaze_timers`, `replace_items` with a classname, and the targetting lookup of an entity) stop at the
  number of entities that the level uses (`level.num_entities`, 204 on `campgrounds`) instead of all 1024 slots.
* The criterion benchmarks of the event handlers run the dispatchers that the hooks call (`client_command_dispatcher`,
  `server_command_dispatcher`, `set_configstring_dispatcher`, `console_print_dispatcher`, `damage_dispatcher`,
  `frame_dispatcher`) instead of the `handle_*` Python functions, so they measure the path of the server. The benchmark
  names changed accordingly (`event_dispatcher/`, `frame_dispatcher/`).
* The banner of the chat log, `essentials` (`!seen`, `!time`, `!random`) and the time stamps of bans and silences are computed in
  Rust (`chrono`, `rand`) instead of the Python modules `time`, `datetime` and `random`. The Cargo feature `clock` of
  `chrono` is enabled for the local time.
* The stats listener receives in a Rust thread named `shinqlx-stats` that sleeps until a message arrives, instead of a
  Python thread that polled every 125 ms; `StatsListener.stop()` wakes it. The private method
  `StatsListener._poll_zmq()` is gone. `arzmq` is built with its `futures` feature, which needs Unix, and `async-io`
  and `futures` are new dependencies.
* The deferred calls of the native plugins and the stats events are queued directly, without the Python decorators
  `delay` and `next_frame` and without helper modules written in Python.
* The chat log is written with a rolling `log4rs` file instead of Python's `logging`; the plugin manager calls the plugin
  loader directly instead of through the `shinqlx` module; a rolled chat log keeps `qlx_chatlogs` files, and
  `qlx_chatlogs 0` truncates the file at `qlx_chatlogsSize` instead of letting it grow.
* The built-in event names live in one Rust enum that the dispatchers and `Events` share.
* The console loop of `ql_rcon` works on a `Transport` and a `CompletionStore` trait instead of the ZMQ socket and the
  command line options. The watching of the ZMQ connection (link events, reconnect, messages) is shared with `ql_stats`
  in the new workspace crate `ql_zmq` and tested without sockets.
* The engine dispatchers for `client_command`, `server_command`, `set_configstring` and `console_print` get an `Outcome`
  from the handlers instead of a Python `bool` or `str` that they decoded again; the functions `handle_*` that Python
  sees return what they returned before. A dispatch with one handler takes about a third less time (213 → 141 ns in
  the `dispatch/` benchmark).
* Cvars of the native plugins are read as Rust values and created with `set_cvar_once` on a `&str`; a missing cvar
  raises the `TypeError` of `int(None)` or `float(None)` as before.
* The next-frame fallback of the event dispatchers queues the bound method instead of compiling Python code on every
  call. `EventDispatcher` reads its name and the list of silent events once.
* `Plugin.tell` and `Plugin.msg` share the parsing of `limit` and `delimiter`; `engine_api.client_id` calls `str()` at
  most once; the stats events pass JSON data to Python objects directly (`json_to_py`, tested against `json.loads`)
  instead of through a string; `set_tags` and `set_workshop_items` join the items without copying them.
* The accessors `Player.position`, `velocity`, `weapons`, `weapon`, `ammo`, `powerups` and `flight` return a
  `StateReading` (the current value or whether the update took effect) that converts to the same Python objects.
  `set_handicap`, `set_autohop`, `set_autoaction` and `set_predictitems` share one function, and the keyword arguments
  of the accessors are read by helpers instead of repeated blocks.
* The `create()` functions of the native plugins return `Bound<Plugin>`, and their handlers take `Command` and `dict`
  arguments instead of `PyAny`.
* The engine code is split into `engine/qzeroded` and `engine/qagame`, the Python layer moved from `src/ffi/python` to
  `src/python` and the guards moved to `src/fixes`. The engine gets what it calls back into as a table from
  `src/composition.rs`, so it no longer imports the hooks, the console commands, the Python layer or the fixes. The
  wrappers of engine structures hold a pointer instead of a reference into the memory of the engine.
* The game module calls `G_InitGame`, `G_RunFrame` and `G_ShutdownGame` of shinqlx through functions with the C calling
  convention; before, it relied on the Rust convention happening to match.
* An engine error keeps the cause of a failed look-up of the own process or its memory mappings, and the log names why a
  detour could not be created or enabled.
* `dev_print_items`, `replace_items`, `destroy_kamikaze_timers` and the targetting lookup of an entity collect into a
  `Vec` instead of reserving room for all 1024 entities on the stack.
* `ql_rcon` and `ql_stats` share the handling of the server files in `ql_zmq`, and the native plugins build the Redis keys
  of a player in one place; the keys are unchanged.
* `rust-toolchain.toml` selects the nightly toolchain. A few more tests run under Miri.
  The unused dependencies `rustversion` and `derive-new` are gone.

## 0.8.0 (2026-11-19)

Changes since 0.7.0.

### Changed behaviour

Check these when you upgrade.

* **Dead ZMQ RCON clients no longer crash or stop the server, and `console_print` no longer sees
  `zmq RCON client disconnected: ...`.** The new Cargo feature `zmq-rcon-fix` is part of the default features and does
  two things for bugs of the dedicated server that also occur with an unmodified `qzeroded`:
  * The engine erases dead ZMQ RCON clients in a loop and reports each deletion through `Com_Printf`, which sends the
    line to all RCON clients and enters the same loop again. With two or more dead clients at once, the outer loop
    continues with an entry that the inner loop has already freed, and the server crashes with a segmentation fault.
    The report is dropped before it reaches `Com_Printf` and the plugins.
  * The engine sends the console output to each RCON client without a time limit. A client that stops reading while
    its connection stays open (for example a tool that gives up on a long reply) makes the server wait for it without
    end: the server stops answering, even after the client has gone. The same happens with three or more clients that
    vanish at once or with a client that reconnects and registers about twenty times a second (observed in a local test;
    without this feature the server also crashed in some runs). The feature sets a send timeout on the RCON socket, so
    the server keeps running. The cvar `qlx_zmqRconSendTimeout` sets the timeout in milliseconds (default `25`, about
    one frame, per client that does not take its output; `0` makes the sends non-blocking, a negative value keeps the
    unlimited wait). It is read at every map load. In the local test, clients that read their replies received the same
    number of lines with `25`, `0` and the unlimited wait. A client that stops reading holds about 2.5 MB of output
    with default buffers; later lines are discarded for this client, which stays registered (see `DDOS-PROTECTION.md`).
  * Plugins that only worked around the crash are no longer needed.
  * To keep the report and the unlimited wait, build without the feature:
    `--no-default-features --features alloc,steam-query-limit`.
* **Python 3.9 or newer is required.** Python 3.8 is dropped, because pyo3 requires at least 3.9.
* **`pyzmq` is no longer a dependency.** The stats listener is implemented in Rust, nothing in shinqlx imports `zmq`.
  A plugin that does `import zmq` itself has to bring `pyzmq` along (`pip install pyzmq`).
* **The feature `patches` is split.** It now enables `clientkick-fix`, `fps-patch`, `zmq-rcon-fix` and
  `steam-query-limit`. Select single patches with their own features.
* **`DEFAULT` in `qlx_plugins` is expanded at its position** instead of appending the default plugins at the end.
* **Command arguments are split at any whitespace**, as minqlx does. The unused `cointoss` is removed from the plugin
  base class and from the essentials plugin.
* **Team switch arguments are matched case-insensitively**, and `g_gameState` is required in the serverinfo configstring.
* **Empty cvars return empty collections**, and the items of list, set and tuple cvars are stripped.
* **Percent signs in displayed server commands** are replaced by the full-width percent sign.
* **`reload_plugin` accepts the plugin source prefix** and refuses to load a plugin from another source than the loaded
  one. `load_plugin` understands the prefixes `p!` and `r!` for Python and Rust plugins.
* **Redis database:** `setx` is renamed to `setex`, and `lrem` is keyword-only again with a default `count`, so
  positional calls of it are rejected. `lrem` and `zincrby` are fixed.
* **Rules queries** are limited on their own, and `qlx_steamQueryDropRules` drops them.
* **The level `WARN` is printed as `WARNING`**, as the Python logging does.
* **Logging** goes through one log4rs configuration for Rust and Python (`shinqlx_log.yml`, now in YAML). The file
  appender is asynchronous and holds records back until the log file is known, so logging does not block the frame
  (100 console lines in one frame cost 7 ms before and 0.4 ms after in a local test). Every record of Rust carries the
  logging function as `func` (`[LEVEL @ target.func]`). `shinqlx_log.yml` is not part of the wheel, only of the source
  distribution and the documentation; it is looked up in the working directory first and then in `fs_homepath`. The chat
  log stays a separate plugin (`log`). See the logging page of the documentation. Handlers on the logger of `shinqlx`
  and uses of `main_logger` are reported by the migration tool.
* **No `target-cpu=native` in the repository.** `.cargo/config.toml` no longer sets it, so builds from the source
  distribution and the CI binaries run on any CPU of their architecture. Whoever wants it sets `RUSTFLAGS` or the flag
  in the own `~/.cargo/config.toml` (see the README).
* **Optimization profile:** the release profile optimizes for speed (`opt-level = 3`) instead of size. A different
  level can be set with `CARGO_PROFILE_RELEASE_OPT_LEVEL`.
* **Failing plugin loads** are logged once, with their traceback instead of `NoneType`: `load_plugin`, `unload_plugin`
  and `reload_plugin` log the error and raise it, as in minqlx, whoever calls them. The `plugin_manager` commands only
  report the failure to the channel. A plugin from `qlx_plugins` that could not be loaded at the start (or by
  `!loadall`) is named in one more line after its error: `Plugin 'x' from qlx_plugins could not be loaded, see the
  error above.` The error messages for a missing plugin, a missing class, a class that is no
  `Plugin` and an unknown plugin source in `qlx_plugins` name the plugin.

### New features

* **Built-in Rust plugins:** `workshop`, `permission`, `ban`, `plugin_manager`, `names`, `clan`, `silence`, `motd`, `log`
  and `essentials` (hooks, information, moderation, team and game control commands). They are loaded with the prefix
  `r!`. `is_banned`, `leave_status`, `warn_player` and `is_silenced` of the ban and silence plugins can be used by
  other plugins.
* **Decorators:** `hook` and `command` register hooks and commands when the plugin is loaded, their signatures are
  checked against the arguments of the event. `game` and typed arguments for `command` are new. `next_frame`, `delay`
  and `thread` are implemented in Rust. The new `later(seconds=…)` and `later(frames=…)` defer a call by seconds or by
  game frames; `later(frames=1)` equals `next_frame` and `later(seconds=x)` equals `delay(x)`. It is available in the
  `shinqlx` namespace only.
* **Convenience enums** in the `shinqlx` namespace: `Weapon`, `Permissions`, `ConfigString`, `Holdable`, `GameStates`
  and the string enumeration `Events`. The enums compare only with themselves and with integers. The `Cvar`
  descriptor declares typed cvars of a plugin.
* **A2S protection:** the Steam query limiter (`steam-query-limit`, default) and documentation for it; further
  documentation for driver-level filtering, RCON and stats ports, and a security policy (`SECURITY.md`).
* **New patches:** `fps-patch` lets `qagame` register `sv_fps` with 125 instead of the read-only 40. The clientkick,
  query limiter and sv_fps patches live in a `fixes` module.
* **`plugin_migration`:** a tool that migrates a folder of minqlx plugins to shinqlx with tree-sitter based rules (cvar
  keywords, `slay_with_mod`, default plugin access, event names, enum constants, permission levels, decorators, enum
  imports, removed team chat channel classes). Binaries are built and uploaded by the build job. The documentation has a
  page *Migration from minqlx* with the names and signatures that differ.
* **Stub packages** `shinqlx-stubs` and `minqlx-stubs` are built and published with the release. The stubs are checked
  against the runtime with `stubtest`.
* **API additions:** `Plugin.find_by_name_or_id`, `Game.type`, `Player.valid`, typed `reply` keywords of `tell` and `msg`.
  `set_cvar_once` and `set_cvar_limit_once` take the parameter names of minqlx.
* **Databases:** Valkey, KeyDB and Dragonfly are documented as servers that work in place of Redis.

### Fixes

* The built-in `workshop` plugin adds its items to the map that is running when it is loaded (not only from the next
  map change on) and does not add an item twice.
* A&D round status handling without a round cvar in `handle_set_configstring`.
* `replace_items` checks the entity id against `MAX_GENTITIES` like minqlx instead of the item count.
* The pattern search stops where the pattern no longer fits and looks only into readable and executable memory.
* Typos in the configstring constants; `CS_PLAYERINFO` is added and the item configstring is set at `CS_ITEMS`.
* Players are built from `PlayerInfo` in one place, so `all_players` and the stats listener fall back to the userinfo
  name.
* The signature check of hooks on `vote_started` and `vote_ended` and the restored `PRI_NORMAL` and `return_type=str`
  in the displayed signatures.
* Exposed classes that hold Python references support the garbage collector.
* The undefined behavior found by miri in the client id and function pointer handling.
* Detours use `detour` 0.10 instead of `retour`; failures of the callvote patch are reported and only the patched bytes
  are protected.

### Performance

* Hot paths no longer compile regular expressions or Python code, interned names are used for the Python calls, the
  GIL is kept for short read-only lookups, and `clean_text` works in a single byte pass.
* Dispatchers hand the text of client, server, configstring and console print events on without copying, and event
  arguments are not built when nobody listens.
* Rayon is no longer used for tiny collections; `ql_rcon` has a small parser instead of the regex dependency.

### Documentation and build

* The documentation has a migration page, pages for the built-in plugins, the convenience enums, the logging and plugin
  examples for beginners, and its interface descriptions are corrected against the stubs.
* The CI runs clippy and `cargo check` on the whole workspace, the miri tests with stacked borrows and strict
  provenance, and the tests of the matrix keep running when one version fails.
* `arzmq` is updated to 0.7, and the lints are shared across all crates.
* The release page of GitHub carries `ql_rcon`, `ql_stats` and `plugin_migration` for Linux, macOS and Windows, the
  HTML documentation as a zip file and a `SHA256SUMS` file. The assets are created by the CI when a tag is pushed.

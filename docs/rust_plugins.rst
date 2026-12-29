.. _rust_plugins:

###################
Plugins in Rust
###################

.. shinqlx-only::

   The whole page: minqlx has no plugins in Rust.

A plugin can be written in Rust instead of Python. It reacts to a few events of the game and registers commands,
without the Python interpreter in between. The API lives in the crate ``shinqlx_plugin_api``, which shinqlx
re-exports as ``shinqlx::plugin_api``.

This is not the same as the :doc:`built-in Rust plugins <native_plugins>`: those are ports of the default plugins that
are compiled into shinqlx and loaded with ``r!name``. A plugin of this page is a crate of its own that you write and
build.

.. note::

   The API crate ``shinqlx_plugin_api`` is on crates.io and has the version of shinqlx. It can still change between
   releases of shinqlx while the version starts with ``0.``. A plugin that is a library for ``qlx_rustPlugins`` may be
   built with another Rust toolchain than shinqlx. A plugin that is built into shinqlx needs the same one (see
   ``rust-toolchain.toml``).

The reference of the API, with a complete plugin and its test, an example for the larger types and the table of what a
plugin can do, is the documentation of the crate: ``cargo doc -p shinqlx_plugin_api --no-deps --open``. Its examples are
tests that run with ``cargo test -p shinqlx_plugin_api --doc``, and the CI builds the documentation with warnings as
errors and runs them.

How a plugin gets into the server
=================================

The plugin is a crate that builds a ``cdylib`` and depends on ``shinqlx``. The library that it builds holds shinqlx
and takes its place: the start script ``run_server_shinqlx.sh`` uses the library that ``SHINQLX_LIBRARY`` names. When the library is
loaded, a constructor registers the plugin with ``shinqlx::register_plugin``. The plugin starts together with the
Python plugins: ``init`` runs, then it hears the events of the game. A plugin that registers later starts at once.

.. code-block:: toml

   [lib]
   crate-type = ["cdylib", "rlib"]

   [dependencies]
   shinqlx = { path = "../shinqlx" }
   ctor = { version = ">=1.0", default-features = false, features = ["proc_macro"] }

The library has to be built for the Python that the server runs with, like the library of shinqlx itself.

A plugin as a library of its own
=================================

A plugin does not have to bring shinqlx along. It can depend on ``shinqlx_plugin_api`` only, build a ``cdylib`` and let
the server load that file. The crate ``shinqlx_example_library`` is a kill counter that does this. The plugins
that are built into the server (``log``, ``motd``, ``clan``, ``names``, ``permission``, ``silence`` and ``ban``, in
``src/native_plugins``) are written against the same API, so they show how to use it: ``resolve`` and ``NameSearches``
find the players a command names, also by the names the database knows them by, the module ``timed`` keeps entries with
a time limit, the module ``permissions`` reads and sets the permission levels, and ``RecentDepartures`` finds players who
left lately. A plugin exports itself with one line instead of a constructor:

.. code-block:: rust

   shinqlx_plugin_api::export_plugin!(KillCounter::default());

.. code-block:: toml

   [lib]
   crate-type = ["cdylib"]

   [dependencies]
   shinqlx_plugin_api = "0.10"

The server names the libraries in two cvars. Nothing is loaded unless ``qlx_rustPlugins`` says so:

``qlx_rustPlugins``
   The libraries to load, separated by commas or blanks. A name is the name of a file in the folder, with or without
   the ending of a library (``kill_counter``, ``libkill_counter.so``). A name with a path in it is refused. The default
   is empty.

``qlx_rustPluginsPath``
   The folder of the libraries, ``shinqlx-rust-plugins`` by default. A relative folder is relative to the working
   directory of the server, not to ``fs_homepath``.

The libraries load when the first game starts, and the plugins start at once. A library that cannot be loaded, that
speaks another version of the interface or whose entry point fails is written to the log, and the server goes on
without it. A library stays loaded until the server ends.

The server and the library do not share memory or the Rust standard library: everything that crosses the border is a
plain record, so the plugin can be built with another Rust version than shinqlx. A library that was built with the
stable toolchain, with a copy of the API crate of its own, ran on a server that was built with nightly. A panic in the
library is caught on its side and the server stops that plugin, like a panic in a plugin that is built into the
server. The interface has a version, and the server refuses a library of another one.

The crate ``shinqlx_plugin_api`` of crates.io builds with stable Rust. A path or git dependency on the workspace of
shinqlx needs the nightly Cargo, because the workspace asks for it.

A plugin
========

A plugin implements ``Plugin``. No method is required: every one does nothing by default, and ``name`` is the name of
the type (``NoSpam`` below) unless the plugin gives another. The methods take ``&self`` and the plugin is
``Send + Sync``, because the server may call it from more than one place. A plugin that keeps state guards it with a
mutex or an atomic.

.. code-block:: rust

   use std::sync::Arc;
   use shinqlx::plugin_api::{ChatEvent, ChatVerdict, Host, LogExt, Plugin};

   struct NoSpam;

   impl Plugin for NoSpam {
       fn chat(&self, host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
           if event.message.contains("spam") {
               host.info(self.name(), "blocked a message");
               ChatVerdict::Block
           } else {
               ChatVerdict::Allow
           }
       }
   }

   #[ctor::ctor(unsafe)]
   fn register() {
       shinqlx::register_plugin(Arc::new(NoSpam));
   }

The crate ``shinqlx_example_plugin`` in the repository is a complete plugin of this kind, with tests.

Events
======

``chat(host, &ChatEvent) -> ChatVerdict``
   A player said something, in the chat of everybody (``say``) or in the team chat (``say_team``). ``Block`` drops the
   message.

``client_connect(host, &ConnectEvent) -> ConnectVerdict``
   A client wants to connect, and ``kind`` tells whether it is a player (``ClientKind::Human``) or a bot
   (``ClientKind::Bot``). ``Reject(reason)`` turns the client away, and the reason is shown to them.

``client_disconnect(host, &DisconnectEvent)``
   A client left the server.

``new_game(host, &NewGameEvent)``
   A game starts, and ``start`` tells whether the running map restarts (``GameStart::Restart``) or a new map is loaded
   (``GameStart::NewMap``).

``damage(host, &DamageEvent)``
   A player was hurt. ``target`` is the player who was hurt, ``attacker`` the player who did it (``None`` for damage
   from the world, for example lava), ``amount`` the damage before armor took its share, ``flags`` the damage flags of
   the game and ``cause`` a ``MeansOfDeath``. The hit has happened, so a plugin sees it and cannot change it. The
   server raises this for every hit, so keep the method short.

``death(host, &DeathEvent)``
   A player died. ``victim`` is the player who died, ``killer`` the one who killed them (``None`` for a death by the
   world, and if the killer has left in the meantime), ``cause`` the name of the cause as the stats of the game give it,
   for example ``ROCKET``, and ``kind`` is ``Kill``, ``TeamKill``, ``Suicide`` or ``World``. The event follows from
   the stats of the game and comes in the frame after the death. It needs neither Python nor the ZMQ stats.

``kill(host, &DeathEvent)``
   The same event, for the deaths that have a killer; it follows ``death``. A suicide has a killer too if the game
   names one, as with the ``kill`` event of the Python plugins.

The events of a player and the game
-----------------------------------

These events only tell the plugin what happens. The three with a ``Verdict`` can be stopped.

``frame(host)``
   A server frame starts, 125 times a second at the default ``sv_fps``. Keep the method very short.

``client_loaded``, ``client_spawn``, ``kamikaze_use`` (``&ClientEvent``)
   A player finished loading the map, spawned or used a kamikaze.

``kamikaze_explode(host, &KamikazeExplodeEvent)``
   A kamikaze exploded; ``on_demand`` tells whether the player set it off.

``weapon_fired(host, &WeaponFiredEvent)``
   A player fired a weapon, ``weapon`` is the number of the weapon in the game. Players fire a lot, so keep the method
   short.

``objective(host, &ObjectiveEvent)`` and ``medal(host, &MedalEvent)``
   A player got closer to an objective of the game mode, or earned a medal, with the kind in the words of the game and
   the count or the total.

``flag_status(host, &FlagStatusEvent)``
   The status of a flag changed: the ``team`` it belongs to, the ``status`` of the game and the ``carrier``, if
   somebody carries it.

``cvar_changed(host, &CvarChangedEvent)``
   A cvar changed its value, with the name, the old and the new value.

``item_pickup(host, &ItemEvent)``
   A player picked an item up.

``item_touch(host, &ItemEvent) -> Verdict``
   A player touches an item, and ``Verdict::Block`` keeps them from picking it up.

``map_change_attempt(host, &MapChangeEvent) -> Verdict``
   The server is told to change the map with ``map`` or ``devmap``, before the engine looks for it.
   ``Verdict::Block`` keeps the engine from changing it.

``catalog_ready(host)``
   A scan of the maps finished and the catalog can be read.

Texts that pass the server
--------------------------

These events come with a text that a plugin can leave, drop or replace. They return a ``TextVerdict``: ``Pass`` lets
the text go on, ``Swallow`` drops it and ``Replace(text)`` sends this text instead. When several plugins replace a text,
each one sees the text of the one before.

``client_command(host, &ClientCommandEvent) -> TextVerdict``
   A client sent a command to the server, for example ``say hello`` or ``team red``.

``server_command(host, &ServerCommandEvent) -> TextVerdict``
   The server is about to send a command to a client, or to all of them if ``client_id`` is ``None``.

``console_print(host, &ConsolePrintEvent) -> TextVerdict``
   The server is about to print a text on its console. The server prints a lot, so keep the method short.

``set_configstring(host, &ConfigstringEvent) -> TextVerdict``
   The game is about to change a configstring.

``rcon(host, &RconEvent)``
   An administrator typed ``qlx <command>`` in the console, and the event carries the command.

All of these types are ``#[non_exhaustive]`` and have a constructor, so that they can grow without breaking a plugin.

Votes, teams, rounds and maps
-----------------------------

The engine only passes on commands and configstrings. These events are what the server makes of them, with the same
rules as the Python events of the same name. Four of them can be vetoed with ``Verdict::Block``, the others tell what
happened.

``vote_called(host, &VoteCalledEvent) -> Verdict``
   A player called a vote with ``callvote`` (or ``cv``): the ``caller``, the ``vote`` such as ``map`` or ``kick`` and its
   ``args``. Only a call while no vote runs comes here. ``Block`` drops the call.

``vote(host, &VoteEvent) -> Verdict``
   A player voted in the running vote with ``yes`` or ``no``. ``Block`` drops the vote.

``team_switch_attempt(host, &TeamSwitchAttemptEvent) -> Verdict``
   A player asks for a team with the ``team`` command: the ``current`` team and the ``target``, which is a
   ``TeamChoice::Team`` or ``TeamChoice::Any`` for ``auto``. Asking for the team the player is in is no attempt.
   ``Block`` keeps the player where they are.

``userinfo(host, &UserinfoEvent) -> TextVerdict``
   The userinfo of a player changes. ``changed`` holds the values that are new or differ, as ``\name\Anna\rate\25000``,
   and ``pairs()`` reads them as pairs of key and value. ``Swallow`` drops the change, and ``Replace`` carries the values
   that go on instead, in the same form; a key that the userinfo does not have yet is added.

``vote_started(host, &VoteStartedEvent)`` and ``vote_ended(host, &VoteEndedEvent)``
   A vote started, with the ``caller`` if the server saw the call, or ended: the ``vote`` and its ``args``, the
   ``yes_votes`` and ``no_votes`` and whether it ``passed``. A vote that ends without a vote string to read is not
   told.

``game_countdown(host)``, ``round_countdown(host, &RoundEvent)`` and ``round_start(host, &RoundEvent)``
   The countdown before the game starts, and the countdown before a round and the start of the round, with the
   ``round`` counted from one. In Attack and Defend every turn counts as a round.

``map(host, &MapEvent)``
   A new map is loaded, with the ``map`` and the ``factory``. A restart of the map is no new map, it comes as a
   ``NewGameEvent`` with ``GameStart::Restart``.

The stats of the game
---------------------

The game module reports what happens in a match as stats messages, and these events come from them. They arrive in the
frame after the thing they tell about, and they need neither ZMQ nor ``zmq_stats_enable``. Each of them carries the
``json`` text of the message, so that a plugin can read everything the game says with a JSON library of its own.

``game_start(host, &GameStartEvent)``
   A match starts, with the ``map`` and the ``factory``. The ``json`` has the rest, for example ``MATCH_GUID``,
   ``GAME_TYPE`` and ``PLAYERS``.

``round_end(host, &RoundEndEvent)``
   A round is over, with the ``round`` and the ``team_won``, which is ``None`` if no team won it.

``game_end(host, &GameEndEvent)``
   A match that started is over. ``aborted`` tells whether it was aborted, and ``exit_message`` why it ended. The scores
   are in the ``json`` as ``TSCORE0`` (red) and ``TSCORE1`` (blue) in the team modes. A report without a start before it
   is not an event.

``team_switch(host, &TeamSwitchEvent)``
   A player went to another team, with the ``old_team`` and the ``new_team``. The player is in the new team already:
   use ``team_switch_attempt`` to keep a player out. The event is left out for a player whose slot is not found.

``stats(host, &StatsEvent)``
   Every stats message with its ``kind``, for example ``PLAYER_MEDAL``, and the whole message as ``json``. The game
   sends many of them at the end of a match, so keep the method short.

Recordings
----------

``demo_finished(host, &DemoFinishedEvent)``
   A recording of the match is finished and described. Only a server built with the Cargo feature ``demo-recording`` that
   records tells this. The event has the ``name`` of the recording, its ``path`` and whether a ``match_played``. The
   ``json`` has the ``name``, the ``path``, the ``size`` in bytes and the ``sidecar`` with the map, the factory, the
   times, the players, the result, the scores and what the review found, in the same names as the file next to the
   recording.

``command(host, &CommandEvent)``
   A command of a player is about to run, whether it belongs to a Python plugin or to a Rust plugin: the ``caller``, the
   first ``name`` of the command and the whole ``message``. The event comes after the plugins that hook the event
   ``command`` in Python let the command pass, and it does not come for a command that they stopped. A plugin only
   watches; it cannot stop the command. The command of a player that a Rust plugin does not own is watched this way
   only, for example by a log.

Timers
------

A plugin that wants to do something later owns a ``Timers`` and runs it from its ``frame``. ``after(delay, task)`` runs
a task once, ``every(interval, task)`` again and again; each task gets the ``Host``. ``clear()`` drops the tasks that
wait. The frame of the game is the clock, so a task runs at the first frame after its time.

A calculation that takes long belongs on a thread of its own, because the plugins run on the thread of the game and a
plugin that blocks stops the server. Keep the ``Timers`` in an ``Arc`` and call ``background(work, done)``: ``work`` runs
on a new thread, and ``done`` gets the ``Host`` and the result of ``work`` in the first frame after it is finished, on
the thread of the game. The work itself must not use the ``Host``, because the engine is not made for more than one
thread. If ``work`` panics, ``done`` never runs.

How the events reach the plugins
--------------------------------

* Every plugin hears every event, the Python plugins too. A plugin of this page has the priority ``Normal`` and comes
  after the Python plugins.
* A veto sticks: if one of them blocks a message or rejects a client, no later plugin undoes it. The first reason to
  reject a client is the one that is shown.
* Plugins of this page cannot stop the Python plugins from hearing an event, they can only veto it.
* A chat message is a ``say`` or ``say_team`` command of a client. A Python plugin that drops the command with
  ``RET_STOP_EVENT`` in its ``client_command`` handler drops it before there is a chat message, so the plugins of this
  page do not see it. This applies to the messages of bots as well.

The host
========

Every event and every command gets a ``Host`` that reads and acts on the server:

* ``cvar``, ``set_cvar``, and with ``use shinqlx_plugin_api::CvarsExt`` on every host ``set_cvar_once`` (sets a cvar
  unless it exists, ``true`` if it was created), ``cvar_or`` (the cvar as a ``String``, a number or any type with a
  ``FromStr``, or the default if there is none, it is empty or does not parse) and ``cvar_as`` (the cvar as any type
  that implements ``From<Cvar>``, so a plugin makes its own settings type from a cvar; ``bool`` is a switch)
* With ``use shinqlx_plugin_api::GameControlExt`` every host controls the game and its players with methods instead of
  console commands to put together: ``abort``, ``shuffle``, ``pause``, ``unpause``, ``timeout``, ``timein``,
  ``allready``, ``lock`` and ``unlock`` (a team or both), ``set_match_time``, ``add_team_score``, ``add_score``,
  ``opsay``, ``change_map(map, factory)``, ``put``, ``ban``, ``tempban``, ``unban``, ``mute``, ``unmute``,
  ``add_admin``, ``add_mod`` and ``demote``. The ones about a player answer ``NoSuchPlayer`` for an empty slot, and
  ``change_map`` answers ``InvalidArgument`` for a map or factory with a ``;``, a ``"`` or a line break.
* With ``use shinqlx_plugin_api::PlayerHandleExt`` ``host.handle(client_id)?`` looks a player up once and gives a
  ``PlayerHandle`` with what a plugin does to them: ``tell``, ``center_print``, ``kick``, ``put``, ``change``,
  ``play_sound``, ``play_music``, ``stop_sound`` and ``stop_music`` (the last four reach this player only, as
  ``Player.play_sound`` does in Python), and ``info()`` for what the server told about them. ``host.teams()`` groups
  the players by team as ``Plugin.teams()`` does, and ``PlayerInfo::clean_name()`` is a name without color codes.
* For work that takes long, ``Timers::background(work, done)`` runs ``work`` on a thread of its own and hands the result
  to ``done`` in the next frame, on the thread of the game, with the host. ``work`` must not touch the host.
* ``create_cvar(name, value, flags)`` creates a cvar with the ``CvarFlags`` unless it exists, and
  ``create_limited_cvar(name, value, minimum, maximum, flags)`` creates one that keeps its value between the limits, or
  gives an existing one the limits and leaves its value; both answer ``true`` if the cvar was created.
  ``create_limited_cvar_once`` of ``CvarsExt`` leaves an existing cvar alone. A ``MemoryHost`` tells ``cvar_flags_of``
  and ``cvar_limits_of``.
* ``load_plugin``, ``unload_plugin``, ``reload_plugin``, ``load_preset_plugins`` and ``loaded_plugins``: the plugins of
  the server. A plugin that is reloaded runs Python code, so do it in the next frame, for example with ``Timers``. A
  failed change answers with the message of the plugin loader.
* ``votable_maps`` and ``factory_ids``, the maps a vote can name (installed ones and those of workshop items that are not
  mounted yet, with the long names of the map and of its arenas) and the ids of the factories; both are empty while the
  server has not scanned its maps.
* ``demo_status``, ``recordings`` and ``request_demo``, the recorder of the matches: what it is doing and the running
  recording, all recordings with their requests, and a request to keep the running recording (or the last one). A
  server built without the Cargo feature ``demo-recording`` answers that it cannot record, with no recordings.
* ``workshop_items`` and ``set_workshop_items``, the workshop items that the running game tells its players to have, as
  the ids of the items.
* ``execute`` (a console command), ``execute_with_output`` (the same, and it gives back what the console printed
  meanwhile, without what a plugin swallowed), ``print`` (text on the console), ``broadcast`` (a server command to every client)
* ``tell(client_id, message)`` and ``center_print(client_id, message)``, a message in the console and the chat of one
  player, or in the middle of the screen. ``tell`` splits long lines and goes on with the color that the line before
  ended with, as ``Player.tell`` does. Both answer ``HostError::NoSuchPlayer`` if there is no client in the game in the
  slot. A test reads what a ``MemoryHost`` was told with ``tells()`` and ``center_prints()``.
* ``say(message)`` writes in the chat of everybody, as ``Plugin.msg`` does: it splits long messages into lines of
  at most 100 characters and goes on with the color that the line before ended with. A test reads it with ``said()``.
* ``kick(client_id, reason)`` removes a client. ``change_player(client_id, change)`` sets the health, the armor or the
  score of a player, switches noclip on or off, spawns the player again, makes a weapon the one in use, sets the weapons
  held, the ammo, the powerups, the flight, the velocity and the position, gives a holdable item or drops it, makes the
  player invulnerable for a time, or sets the privileges (``PlayerChange``, which is ``#[non_exhaustive]`` and is
  ``PartialEq`` but no longer ``Eq``, because of the floats); it answers ``HostError::NothingToChange`` if the player is
  as the change wants it.
  ``permission(client_id)`` is the permission level of a player, ``OWNER_LEVEL`` (5) for the owner of the server, and
  ``None`` for a free slot. A test gives a ``MemoryHost`` a level with ``with_permission`` and reads ``kicks()`` and
  ``changes()``.
* ``send_server_command(client_id, command)`` sends a server command, for example ``playSound <path>``, to one client; it
  is not checked, and it answers ``HostError::NoSuchPlayer`` if there is no client in the game in the slot. A test reads
  what a ``MemoryHost`` sent with ``server_commands()``.
* ``configstring(index)`` reads a configstring of the game, empty if it was never set, and ``set_configstring(index,
  value)`` replaces it and sends it to the clients; the plugins do not see that as the event ``set_configstring``. A test
  gives a ``MemoryHost`` a configstring with ``with_configstring()``. ``Variables`` reads and writes the form
  ``key\value\key\value`` that the game uses for them (``parse``, ``get``, ``set``, ``remove``, ``iter`` and ``Display``),
  and with ``use shinqlx_plugin_api::PlayerVariablesExt`` ``player_variables(client_id)`` and
  ``set_player_variables(client_id, &Variables)`` read and write what the clients see of a player: the name ``n``, the
  team ``t``, the clan ``cn`` and ``xcn`` and the rest.
* ``entities(in_use_only)`` lists the entities of the game (``EntityInfo``: the number, the classname, the type, the
  position and whether it is in use; ``is_item()`` says whether it is an item that lies in the map).
  ``change_entity(entity_id, change)`` frees an entity, puts it at a standstill at a position or turns an item into
  another one (``EntityChange``, which is ``#[non_exhaustive]``; item ``0`` removes the item). The slots of the players
  are no entities a plugin can change: they answer ``HostError::NoSuchEntity``, as does a slot that is not in use, and
  replacing an entity that is no item answers ``HostError::InvalidArgument``.
* ``spawn_entity(classname, keys)`` spawns an entity like the entity string of a map does and answers the new entity,
  ``None`` if the game spawned none. The keys are passed on as they are, without a check against the keys that the
  classname reads; ``check_spawn`` is what the call refuses (an empty classname, the key ``classname``, a control
  character). ``item_classnames()`` lists the classnames of the items (the item ``n`` is at ``n - 1``),
  ``spawn_item(item_id, position)`` spawns one at a position, ``remove_dropped_items()`` frees the items that players
  dropped, ``destroy_kamikaze_timers()`` frees the timers of the kamikazes and ``set_weapon_respawn_time(milliseconds)``
  sets the respawn time of the weapons that wait for it. A test gives a ``MemoryHost`` entities with ``with_entity()``
  and items with ``with_item_classnames()`` and reads ``entity_changes()``, ``spawned_entities()``, ``spawned_items()``
  and ``world_calls()``.
* ``set_player_name(client_id, name)`` changes the name of a player the way the player would, so the userinfo event
  follows; it answers ``HostError::NoSuchPlayer`` if there is no client in the slot. A test reads what a ``MemoryHost``
  renamed with ``renames()``.
* The database of the plugins holds texts, sets, hashes, lists and sorted sets under the keys the Python plugins use, so both
  sides see the same data. Its operations are traits of ``shinqlx_plugin_api::database``, one for each type of value,
  and a ``Host`` is all of them: ``Keyspace`` (``exists`` and ``del`` for a key of any type, and ``keys`` for the keys
  that match a glob pattern, which the server walks in steps with ``SCAN`` so a big database does not stop the game,
  and ``key_type``, which says what the value at a key is: ``KeyType::Missing``, ``Text``, ``List``, ``Set``,
  ``SortedSet``, ``Hash`` or ``Other``),
  ``Strings`` (``get``, ``set``, ``set_nx``, ``mget`` for many keys in one call and ``incr_by``, which counts up or down
  and answers ``HostError::Database`` where the text is no whole number), ``Sets`` (``sadd``, ``srem``, ``smembers``
  and ``sismember``), ``Hashes`` (``hget``, ``hset``, ``hdel``, ``hgetall`` and ``hincr_by``), ``Lists`` (``lpush``, ``rpush``, ``lrange``, ``lindex``, ``llen`` and ``ltrim``, with
  negative indexes counted from the back as in Redis) and ``SortedSets`` (``zadd``, ``zrem``, ``zrange_by_score`` with ``f64::NEG_INFINITY`` and
  ``f64::INFINITY`` for an open side, ``zcard``, ``zincr_by``, ``zrange`` and ``zrevrange`` by rank, ``zscore`` and
  ``zrem_range_by_score``). A plugin calls them on the host it is given; code that wants to
  be tested without a host takes a ``&dyn Database`` and imports the traits of the types it needs.
  The server connects to Redis itself, as the cvars ``qlx_database``, ``qlx_redisAddress``, ``qlx_redisDatabase``,
  ``qlx_redisUnixSocket`` and ``qlx_redisPassword`` say, when the first call comes, and makes the connection again if it
  was lost. Connecting, reading and writing wait one second at most, so a database that does not answer does not stop
  the server; the call answers ``HostError::Database``. The calls block the thread of the game like the Python ones do,
  so keep them out of code that runs every frame. A ``MemoryHost`` keeps the data in memory; ``with_text``,
  ``with_member``, ``with_field``, ``with_item``, ``with_scored`` and ``with_database_down`` set it up and ``text``,
  ``field``, ``list`` and ``score`` read it back; its ``keys`` knows ``*`` and ``?`` only.
* ``player(client_id)`` and ``players()``, with the name, the SteamID64, the team, the ``ip`` (without the port, empty
  for a bot) and ``is_bot`` of a player. A client that is still connecting has the name of its user info.
* ``player_state(client_id)``, how a player is doing: alive or frozen, health, armor, the weapon in use
  (``Weapon``, ``None`` for none), how far the client is connected (``ConnectionState``) and its ``PrivilegeLevel``, the
  position and the velocity, the weapons the player holds (``weapons``, one flag for each weapon in the order of
  ``Weapon::number``) and their ``ammo``, the times of the ``powerups``, the ``holdable`` item (``Holdable``, ``None``
  for none), the ``flight`` (``Flight``: fuel, tank, thrust, refuel), and the score, kills, deaths, damage dealt and
  taken, the time on the team and the ping. It is ``None`` for a free slot. ``Weapon``, ``ConnectionState`` and ``PrivilegeLevel`` are ``#[non_exhaustive]`` and
  know the numbers of the game with ``number()`` and ``from_number()``. A test gives a ``MemoryHost`` the state of a player with
  ``with_player_state``.
* ``game()``, the game that runs: the map, the factory, the state of the game and of the round, the scores of both teams
  and the limits (``timelimit``, ``fraglimit``, ``roundlimit``, ``roundtimelimit``, ``scorelimit``, ``capturelimit``,
  ``teamsize``, ``maxclients``). It is ``None`` while the server loads a map. ``GameInfo`` is ``#[non_exhaustive]``; a
  test builds one with ``GameInfo::new(map, factory)`` and hands it to ``MemoryHost::with_game``.
* ``vote()``, the yes and no votes (``VoteCount``) of the vote that runs, ``None`` if no vote runs or nobody has voted,
  and ``force_vote(pass)``, which lets everybody vote yes or no and so ends the vote (``Ok(false)`` if none runs). A test
  sets a vote up with ``MemoryHost::with_vote`` and reads the forced ones with ``forced_votes``.
* ``log(level, plugin, message)``, which writes a line to the log of the server (``shinqlx.log``) as ``plugin: message``,
  and the methods ``error``, ``warn``, ``info`` and ``debug`` of ``LogExt``: ``host.warn(self.name(), "the database is slow")``.
  A test reads the lines with ``MemoryHost::logged``.
* ``register_command`` and ``unregister_command``

Each call that needs the engine returns a ``Result``: ``HostError::EngineUnavailable`` means that the engine is not
there, for example before the game starts.

Commands
========

A plugin registers a command in ``init`` with ``Host::register_command``. ``CommandSpec`` carries the names, the
channels, the permission, the usage and the priority, with the same meaning as for the commands of Python plugins:

.. code-block:: rust

   use shinqlx::plugin_api::{Channel, CommandContext, CommandOutcome, CommandSpec};

   let spec = CommandSpec::new(["whoami"])
       .with_permission(0)
       .with_excluded_channels([Channel::Console]);
   host.register_command(spec, Arc::new(|context: &CommandContext<'_>| {
       context.reply("^7hello");
       CommandOutcome::Done
   }))?;

* A command that can fail returns a ``Result<CommandOutcome, E>`` and uses ``?`` for the calls of the host. The server tells
  the caller what went wrong, privately and as a sentence (``The database did not answer.``), and ends the command with
  ``StopAll``, so a command does not repeat that handling. The closure of a command returns a ``CommandOutcome`` or such
  a ``Result`` (``IntoCommandOutcome``).
* ``context.args()`` reads the words after the name as values: ``required::<T>()`` fails with ``Failure::Usage`` if the
  word is missing, so the usage is shown, ``optional::<T>()`` gives ``None``, and ``rest()`` joins what is left. ``T``
  is a ``String``, a number, a ``Target`` or a ``PlayerInfo`` (a connected player, given as slot, ``id:5``, Steam ID or
  part of the name; a name that fits nobody or several is reported to the caller). ``Failure::saying`` replaces the
  text for a word that was not understood.

  .. code-block:: rust

     fn slap(context: &CommandContext<'_>) -> Result<CommandOutcome, Failure> {
         let mut args = context.args();
         let player: PlayerInfo = args.required()?;
         let damage = args
             .optional::<i32>()
             .map_err(|failure| failure.saying("Invalid damage value."))?
             .unwrap_or(0);
         context.host().execute(&format!("slap {} {damage}", player.client_id))?;
         Ok(CommandOutcome::StopAll)
     }
* The names are compared in lower case, so they are stored in lower case.
* The permission level that a player needs can be set by the server with the cvar ``qlx_perm_<name>`` (and
  ``qlx_ccmd_perm_<name>`` for a client command), like for the commands of Python plugins.
* ``CommandContext`` gives the caller, the channel, the words (the name first), the host and ``reply``, which answers in
  the channel where the command was typed. A command that answers later, for example when a download is done, keeps the
  channel with ``keep_reply``, which gives a ``ReplyId``; the plugin answers in it with ``Host::reply_to`` and gives it up
  with ``Host::drop_reply``. A plugin that never gives it up leaves the channel in the memory of the server.
* In the console channel the caller is no client: its id is not the slot of a player, so ``Host::player`` finds nothing.
* The outcome ``Stop`` ends the commands: no other command runs, but the event goes on, so the plugins hear the message
  and the game gets it. ``StopAll`` ends the commands and the event too, so neither the plugins nor the game get the
  message. ``StopEvent`` lets the other commands run and keeps the event from the game, and ``Usage`` shows the usage
  of the command.
* ``Stop`` and ``StopAll`` follow the description of ``RET_STOP`` and ``RET_STOP_ALL`` in the stubs. A Python command
  does not make that difference: ``RET_STOP`` and ``RET_STOP_ALL`` both end the event as well.
* The commands show up in ``plugincmds`` with the plugin ``native``.

Testing a plugin
================

``shinqlx::plugin_api::testing::MemoryHost`` is a host in memory. It holds cvars and players, records what the plugin
does and runs commands the way the server matches them (prefix, channels, priority, stop). A test calls the methods of
the plugin with the events it wants and needs no server. Permission levels are not simulated.

Things to know
==============

* A panic stays in the plugin. The server catches it, writes the plugin and the event to the log and stops sending
  events to that plugin, which answers like a plugin that does nothing: a message goes on, a client may connect. A
  command that panics does not run again, and a plugin whose ``init`` panics is not started. The other plugins and the
  server go on. The cost is about one nanosecond for every plugin and event. Still, keep ``unwrap`` and ``expect`` out
  of the methods of a plugin and answer a ``HostError`` instead, because the plugin is silent after its first panic.
* The plugins run on the thread of the game. A plugin that blocks stops the server, so it does long work on a thread
  of its own, with ``Timers::background``, and answers from the frame. A thread of its own must not call the ``Host``.
* The ``command`` event of the Python plugins is not there: a Rust plugin registers its commands with the host and
  gets them called, and it hears the client commands that pass the server.

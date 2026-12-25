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

   The API is at version 0.1 and is not published on crates.io. It can still change between releases of shinqlx.
   Depend on shinqlx with a path or a git dependency, and build the plugin with the same Rust toolchain as shinqlx
   (see ``rust-toolchain.toml``).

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

A plugin
========

A plugin implements ``Plugin``. Only ``name`` is required, every other method does nothing by default. The methods take
``&self`` and the plugin is ``Send + Sync``, because the server may call it from more than one place. A plugin that
keeps state guards it with a mutex or an atomic.

.. code-block:: rust

   use std::sync::Arc;
   use shinqlx::plugin_api::{ChatEvent, ChatVerdict, Host, Plugin};

   struct NoSpam;

   impl Plugin for NoSpam {
       fn name(&self) -> &str {
           "no_spam"
       }

       fn chat(&self, host: &dyn Host, event: &ChatEvent<'_>) -> ChatVerdict {
           if event.message.contains("spam") {
               let _ = host.print("blocked a message\n");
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

All of these types are ``#[non_exhaustive]`` and have a constructor, so that they can grow without breaking a plugin.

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

* ``cvar``, ``set_cvar``
* ``execute`` (a console command), ``print`` (text on the console), ``broadcast`` (a server command to every client)
* ``player(client_id)`` and ``players()``, with the name, the SteamID64 and the team of a player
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

* The names are compared in lower case, so they are stored in lower case.
* The permission level that a player needs can be set by the server with the cvar ``qlx_perm_<name>`` (and
  ``qlx_ccmd_perm_<name>`` for a client command), like for the commands of Python plugins.
* ``CommandContext`` gives the caller, the channel, the words (the name first), the host and ``reply``, which answers in
  the channel where the command was typed.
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
  of its own.
* The events that Python plugins get and these do not, for example the weapon fired or the medals, may follow in
  later versions.

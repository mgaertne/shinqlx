.. _core:
.. currentmodule:: shinqlx

##############
Core functions
##############

Classes
=======

.. autoapiclass:: shinqlx.PlayerInfo
   :members:

.. autoapiclass:: shinqlx.PlayerState
   :members:

.. autoapiclass:: shinqlx.PlayerStats
   :members:

(Helper) Data-classes
---------------------

.. autoapiclass:: shinqlx.Vector3
   :members:

.. autoapiclass:: shinqlx.Flight
   :members:

.. autoapiclass:: shinqlx.Powerups
   :members:

.. autoapiclass:: shinqlx.Weapons
   :members:

Functions
=========

.. autoapifunction:: shinqlx.player_info

.. autoapifunction:: shinqlx.players_info

.. autoapifunction:: shinqlx.get_userinfo

.. autoapifunction:: shinqlx.send_server_command

.. autoapifunction:: shinqlx.client_command

.. autoapifunction:: shinqlx.console_command

.. autoapifunction:: shinqlx.get_cvar

.. autoapifunction:: shinqlx.set_cvar

.. autoapifunction:: shinqlx.set_cvar_limit

.. autoapifunction:: shinqlx.kick

.. autoapifunction:: shinqlx.console_print

.. autoapifunction:: shinqlx.get_configstring

.. autoapifunction:: shinqlx.set_configstring

.. autoapifunction:: shinqlx.force_vote

.. autoapifunction:: shinqlx.add_console_command

.. autoapifunction:: shinqlx.register_handler(event, handler=None)

.. autoapifunction:: shinqlx.player_state

.. autoapifunction:: shinqlx.player_stats

.. autoapifunction:: shinqlx.set_position

.. autoapifunction:: shinqlx.set_velocity

.. autoapifunction:: shinqlx.noclip

.. autoapifunction:: shinqlx.set_health

.. autoapifunction:: shinqlx.set_armor

.. autoapifunction:: shinqlx.set_weapons

.. autoapifunction:: shinqlx.set_weapon

.. autoapifunction:: shinqlx.set_ammo

.. autoapifunction:: shinqlx.set_powerups

.. autoapifunction:: shinqlx.set_holdable

.. autoapifunction:: shinqlx.drop_holdable

.. autoapifunction:: shinqlx.set_flight

.. autoapifunction:: shinqlx.set_invulnerability

.. autoapifunction:: shinqlx.set_score

.. autoapifunction:: shinqlx.callvote

.. autoapifunction:: shinqlx.allow_single_player

.. autoapifunction:: shinqlx.player_spawn

.. autoapifunction:: shinqlx.set_privileges

.. autoapifunction:: shinqlx.destroy_kamikaze_timers

.. autoapifunction:: shinqlx.spawn_item

.. autoapifunction:: shinqlx.remove_dropped_items

.. autoapifunction:: shinqlx.slay_with_mod

.. autoapifunction:: shinqlx.replace_items

.. autoapifunction:: shinqlx.dev_print_items

.. autoapifunction:: shinqlx.force_weapon_respawn_time

.. autoapifunction:: shinqlx.get_targetting_entities

.. autoapifunction:: shinqlx.entities

.. autoapiclass:: shinqlx.EntityInfo
   :members:

.. autoapifunction:: shinqlx.remove_entity

.. autoapifunction:: shinqlx.move_entity

.. autoapifunction:: shinqlx.spawn_entity(classname, keys=None, *, strict=True) -> EntityInfo | None

.. rubric:: Installed maps

.. shinqlx-only::

The server reads the maps that are installed (the base game, the home directory and the workshop items) in a
background thread with the lowest priority, so the game is not held up, and keeps the result in memory. On a server
with one core the first scan takes about ten seconds. Until it has finished, :func:`maps` and :func:`factories` return
an empty tuple and :func:`map_info` and :func:`factory_info` return ``None``. A plugin that needs the data while it
loads should ask later, e.g. with :func:`delay` or :func:`later`; :func:`reload_maps` scans again, e.g. after a workshop item was
added. The cvar ``qlx_mapsScan`` (default ``1``) switches the scan at the start of the server: ``0`` turns it off,
``2`` also compares the result with the one of the engine and logs the differences, which is meant for measurements.
The server reads the list of the archives once when it starts, so a workshop item that the engine mounts later is
seen after the next start.

The information is made of what the files say, as the engine reads it: the ``worldspawn`` of the BSP, the arena
blocks of ``scripts/*.arena`` and ``arenas.txt``, and the ``.factories`` files. It is a snapshot, the objects do not
change.

.. autoapifunction:: shinqlx.maps

.. autoapifunction:: shinqlx.map_info

.. autoapifunction:: shinqlx.factories

.. autoapifunction:: shinqlx.factory_info

.. autoapifunction:: shinqlx.reload_maps

.. rubric:: Mounted workshop items

.. shinqlx-only::

The engine keeps the workshop items it has mounted in a table of 256 slots and builds its search path from it each
time it restarts its file system. :func:`mounted_workshop_items` reads the table and :func:`unmount_workshop_item`
takes an item out of it, without touching its files, so that a plugin can keep only the items that the running game
needs and mount others with :func:`mount_workshop_item` when a map from them is wanted. The list in ``workshop.txt``
is not changed. The engine reads its table when it loads a map, so the info strings of the server, which hold the names
and checksums of all ``.pk3`` files, shrink with the next map after items were unmounted. The map that is loaded must
come from a mounted item or the base game, otherwise the engine stops the server. A handler of the
``map_change_attempt`` event, which goes off before the engine looks for the map, is the place to mount the item of the
wanted map. If the catalog (below) is ready and knows the map, the server refuses a map change to a map whose item is
not mounted and prints a message instead of stopping; without the catalog the engine decides alone.

.. autoapifunction:: shinqlx.mounted_workshop_items

.. autoapifunction:: shinqlx.mount_workshop_item

.. autoapifunction:: shinqlx.unmount_workshop_item

To know which item to mount, the same scan also reads the archives of all workshop items below
``steamapps/workshop/content/282440``, mounted or not. :func:`catalog_maps` and :func:`catalog_map_info` return the
maps of the engine together with those, :attr:`MapInfo.workshop_ids` names the items that bring a map and
:attr:`MapInfo.mounted` tells whether one of them is mounted now. The directory is taken from the items the engine has
mounted, else from ``fs_basepath``. The catalog holds every item on the disk, also those that were left there on
purpose; a plugin that manages only some items filters by their ids. The ``catalog_ready`` event goes off in the frame
after every scan, and :func:`catalog_ready` tells a plugin that is loaded later whether there is a catalog already.

.. autoapifunction:: shinqlx.catalog_ready

.. autoapifunction:: shinqlx.catalog_maps

.. autoapifunction:: shinqlx.catalog_map_info

.. autoapiclass:: shinqlx.MapInfo
   :members:

:class:`WorkshopItem` is the same as the functions above, but with the id wrapped in an object: it mounts and unmounts
itself and knows its maps. :attr:`MapInfo.items` returns the items of a map and :meth:`MapInfo.mount` mounts the first
item that works.

.. autoapiclass:: shinqlx.WorkshopItem
   :members:

.. autoapiclass:: shinqlx.ArenaInfo
   :members:

.. autoapiclass:: shinqlx.FactoryInfo
   :members:

.. autoapiclass:: shinqlx.MapSource
   :members:

.. rubric:: Recorded matches

.. shinqlx-only::

.. cargo-feature:: demo-recording

A server built with the Cargo feature ``demo-recording`` (off by default and experimental) records the matches
into files ending in ``.dm_sqx`` when the cvar ``qlx_demoRecord`` is ``1``, see :ref:`Recording matches <demos>`.
A recording that nobody asked for is deleted after a while, so a plugin that wants
to keep one calls :func:`request_demo`. The names below exist in every build: without the feature the state is
``UNAVAILABLE``, there are no recordings and :func:`export_demo` raises. The objects are snapshots, they do not
change. The event ``demo_finished`` (:class:`DemoFinishedDispatcher`) reports each file that was written.

.. autoapifunction:: shinqlx.demo_status

.. autoapifunction:: shinqlx.recordings

.. autoapifunction:: shinqlx.recording

.. autoapifunction:: shinqlx.request_demo

.. autoapifunction:: shinqlx.export_demo

.. autoapiclass:: shinqlx.DemoStatus
   :members:

.. autoapiclass:: shinqlx.Recording
   :members:

.. autoapiclass:: shinqlx.DemoFinding
   :members:

.. autoapiclass:: shinqlx.DemoPlayer
   :members:

.. autoapiclass:: shinqlx.DemoRequest
   :members:

.. autoapiclass:: shinqlx.DemoResult
   :members:

.. autoapiclass:: shinqlx.DemoScore
   :members:

.. autoapiclass:: shinqlx.ExportedDemo
   :members:

.. autoapifunction:: shinqlx.parse_variables

.. autoapifunction:: shinqlx.get_logger

.. autoapifunction:: shinqlx.log_exception

.. autoapifunction:: shinqlx.handle_exception

.. autoapifunction:: shinqlx.threading_excepthook

.. autoapifunction:: shinqlx.uptime

.. autoapifunction:: shinqlx.owner

.. autoapifunction:: shinqlx.set_cvar_once

.. autoapifunction:: shinqlx.set_cvar_limit_once

.. autoapifunction:: shinqlx.set_plugins_version

.. autoapifunction:: shinqlx.set_map_subtitles

.. autoapifunction:: shinqlx.next_frame

.. autoapifunction:: shinqlx.delay

.. autoapifunction:: shinqlx.later

.. autoapifunction:: shinqlx.thread

.. autoapifunction:: shinqlx.load_preset_plugins

.. autoapiexception:: shinqlx.PluginLoadError

.. autoapifunction:: shinqlx.load_plugin

.. autoapiexception:: shinqlx.PluginUnloadError

.. autoapifunction:: shinqlx.unload_plugin

.. autoapifunction:: shinqlx.reload_plugin

.. autoapifunction:: shinqlx.initialize_cvars

.. autoapifunction:: shinqlx.initialize

.. autoapifunction:: shinqlx.late_init

Constants
=========

.. autoapidata:: shinqlx.__version__
   :no-value:

.. autoapidata:: shinqlx.__version_info__
   :no-value:

.. autoapidata:: shinqlx.__plugins_version__
   :no-value:

.. autoapidata:: shinqlx.DEBUG
   :no-value:

.. autoapidata:: shinqlx.GAMETYPES
   :no-value:

.. autoapidata:: shinqlx.GAMETYPES_SHORT
   :no-value:

.. autoapidata:: shinqlx.WEAPONS
   :no-value:

.. autoapidata:: shinqlx.DEFAULT_PLUGINS
   :no-value:

Return values for hooks and commands
------------------------------------

.. seealso::
   :class:`ReturnCodes`, the enumeration with the same values.

.. autoapidata:: shinqlx.RET_NONE
   :no-value:

.. autoapidata:: shinqlx.RET_STOP
   :no-value:

.. autoapidata:: shinqlx.RET_STOP_EVENT
   :no-value:

.. autoapidata:: shinqlx.RET_STOP_ALL
   :no-value:

.. autoapidata:: shinqlx.RET_USAGE
   :no-value:

Priority values for hooks and commands
--------------------------------------

.. seealso::
   :class:`Priorities`, the enumeration with the same values.

.. autoapidata:: shinqlx.PRI_HIGHEST
   :no-value:

.. autoapidata:: shinqlx.PRI_HIGH
   :no-value:

.. autoapidata:: shinqlx.PRI_NORMAL
   :no-value:

.. autoapidata:: shinqlx.PRI_LOW
   :no-value:

.. autoapidata:: shinqlx.PRI_LOWEST
   :no-value:

.. _cvar_flags:

CVar flags
----------

.. seealso::
   :class:`CvarFlags`, the enumeration with the same values.

Descriptions from the quake live C-source comments.

.. autoapidata:: shinqlx.CVAR_ARCHIVE
   :no-value:

.. autoapidata:: shinqlx.CVAR_USERINFO
   :no-value:

.. autoapidata:: shinqlx.CVAR_SERVERINFO
   :no-value:

.. autoapidata:: shinqlx.CVAR_SYSTEMINFO
   :no-value:

.. autoapidata:: shinqlx.CVAR_INIT
   :no-value:

.. autoapidata:: shinqlx.CVAR_LATCH
   :no-value:

.. autoapidata:: shinqlx.CVAR_ROM
   :no-value:

.. autoapidata:: shinqlx.CVAR_USER_CREATED
   :no-value:

.. autoapidata:: shinqlx.CVAR_TEMP
   :no-value:

.. autoapidata:: shinqlx.CVAR_CHEAT
   :no-value:

.. autoapidata:: shinqlx.CVAR_NORESTART
   :no-value:

.. _privileges:

Privileges
----------

.. seealso::
   :class:`Privileges`, the enumeration with the same values.

.. autoapidata:: shinqlx.PRIV_NONE
   :no-value:

.. autoapidata:: shinqlx.PRIV_MOD
   :no-value:

.. autoapidata:: shinqlx.PRIV_ADMIN
   :no-value:

.. autoapidata:: shinqlx.PRIV_ROOT
   :no-value:

.. autoapidata:: shinqlx.PRIV_BANNED
   :no-value:

.. _connection_states:

Connection states
-----------------

.. seealso::
   :class:`ConnectionStates`, the enumeration with the same values.

Descriptions from the quake live C-source comments.

.. autoapidata:: shinqlx.CS_FREE
   :no-value:

.. autoapidata:: shinqlx.CS_ZOMBIE
   :no-value:

.. autoapidata:: shinqlx.CS_CONNECTED
   :no-value:

.. autoapidata:: shinqlx.CS_PRIMED
   :no-value:

.. autoapidata:: shinqlx.CS_ACTIVE
   :no-value:

.. autoapidata:: shinqlx.CONNECTION_STATES
   :no-value:

.. _teams:

Teams
-----

.. seealso::
   :class:`Teams`, the enumeration with the same values.

.. autoapidata:: shinqlx.TEAM_FREE
   :no-value:

.. autoapidata:: shinqlx.TEAM_RED
   :no-value:

.. autoapidata:: shinqlx.TEAM_BLUE
   :no-value:

.. autoapidata:: shinqlx.TEAM_SPECTATOR
   :no-value:

.. autoapidata:: shinqlx.TEAMS
   :no-value:

.. _means_of_death:

Means of Death
--------------

.. seealso::
   :class:`MeansOfDeath`, the enumeration with the same values.

.. autoapidata:: shinqlx.MOD_UNKNOWN
   :no-value:

.. autoapidata:: shinqlx.MOD_SHOTGUN
   :no-value:

.. autoapidata:: shinqlx.MOD_GAUNTLET
   :no-value:

.. autoapidata:: shinqlx.MOD_MACHINEGUN
   :no-value:

.. autoapidata:: shinqlx.MOD_GRENADE
   :no-value:

.. autoapidata:: shinqlx.MOD_GRENADE_SPLASH
   :no-value:

.. autoapidata:: shinqlx.MOD_ROCKET
   :no-value:

.. autoapidata:: shinqlx.MOD_ROCKET_SPLASH
   :no-value:

.. autoapidata:: shinqlx.MOD_PLASMA
   :no-value:

.. autoapidata:: shinqlx.MOD_PLASMA_SPLASH
   :no-value:

.. autoapidata:: shinqlx.MOD_RAILGUN
   :no-value:

.. autoapidata:: shinqlx.MOD_LIGHTNING
   :no-value:

.. autoapidata:: shinqlx.MOD_BFG
   :no-value:

.. autoapidata:: shinqlx.MOD_BFG_SPLASH
   :no-value:

.. autoapidata:: shinqlx.MOD_WATER
   :no-value:

.. autoapidata:: shinqlx.MOD_SLIME
   :no-value:

.. autoapidata:: shinqlx.MOD_LAVA
   :no-value:

.. autoapidata:: shinqlx.MOD_CRUSH
   :no-value:

.. autoapidata:: shinqlx.MOD_TELEFRAG
   :no-value:

.. autoapidata:: shinqlx.MOD_FALLING
   :no-value:

.. autoapidata:: shinqlx.MOD_SUICIDE
   :no-value:

.. autoapidata:: shinqlx.MOD_TARGET_LASER
   :no-value:

.. autoapidata:: shinqlx.MOD_TRIGGER_HURT
   :no-value:

.. autoapidata:: shinqlx.MOD_NAIL
   :no-value:

.. autoapidata:: shinqlx.MOD_CHAINGUN
   :no-value:

.. autoapidata:: shinqlx.MOD_PROXIMITY_MINE
   :no-value:

.. autoapidata:: shinqlx.MOD_KAMIKAZE
   :no-value:

.. autoapidata:: shinqlx.MOD_JUICED
   :no-value:

.. autoapidata:: shinqlx.MOD_GRAPPLE
   :no-value:

.. autoapidata:: shinqlx.MOD_SWITCH_TEAMS
   :no-value:

.. autoapidata:: shinqlx.MOD_THAW
   :no-value:

.. autoapidata:: shinqlx.MOD_LIGHTNING_DISCHARGE
   :no-value:

.. autoapidata:: shinqlx.MOD_HMG
   :no-value:

.. autoapidata:: shinqlx.MOD_RAILGUN_HEADSHOT
   :no-value:

.. _damage_flags:

Damage flags
------------

Descriptions from the quake live C-source comments.

.. autoapidata:: shinqlx.DAMAGE_RADIUS
   :no-value:

.. autoapidata:: shinqlx.DAMAGE_NO_ARMOR
   :no-value:

.. autoapidata:: shinqlx.DAMAGE_NO_KNOCKBACK
   :no-value:

.. autoapidata:: shinqlx.DAMAGE_NO_PROTECTION
   :no-value:

.. autoapidata:: shinqlx.DAMAGE_NO_TEAM_PROTECTION
   :no-value:

Scheduling and text helpers
===========================

.. autoapidata:: shinqlx.frame_tasks
   :no-value:

.. autoapidata:: shinqlx.next_frame_tasks
   :no-value:

.. autoapidata:: shinqlx.re_color_tag
   :no-value:

.. _plugin:
.. currentmodule:: shinqlx

#######
Plugins
#######

.. autoapiclass:: shinqlx.Plugin

   .. autoapiattribute:: shinqlx.Plugin.database
      :no-value:

   .. autoapiproperty:: shinqlx.Plugin.db

   .. autoapimethod:: shinqlx.Plugin.require_db

   .. autoapiproperty:: shinqlx.Plugin.name

   .. autoapiproperty:: shinqlx.Plugin.plugins

   .. autoapiproperty:: shinqlx.Plugin.hooks

   .. autoapiproperty:: shinqlx.Plugin.commands

   .. autoapiproperty:: shinqlx.Plugin.game

   .. autoapiproperty:: shinqlx.Plugin.logger

   .. autoapimethod:: shinqlx.Plugin.add_hook(event, handler, priority=PRI_NORMAL)

   .. autoapimethod:: shinqlx.Plugin.remove_hook(event, handler, priority=PRI_NORMAL)

   .. autoapimethod:: shinqlx.Plugin.add_command(name, handler, permission=0, channels=None, exclude_channels=None, priority=PRI_NORMAL, client_cmd_pass=False, client_cmd_perm=5, prefix=True, usage="")

   .. autoapimethod:: shinqlx.Plugin.remove_command(name, handler)

.. _event_hooks:

Event handler prototypes
========================

========================= =================
event                     handler prototype
========================= =================
``"console_print"``       .. code-block:: python

                             def handle_console_print(
                                 self,
                                 text: str
                               ) -> str | None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"command"``             .. code-block:: python

                             def handle_command(
                                 self,
                                 player: Player,
                                 cmd: Command,
                                 args: str
                               ) -> None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"client_command"``      .. code-block:: python

                             def handle_client_command(
                                 self,
                                 player: Player | None,
                                 cmd: str
                               ) ->  str | None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"server_command"``      .. code-block:: python

                             def handle_server_command(
                                 self,
                                 player: Player | None,
                                 cmd: str
                               ) ->  str | None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"frame"``               .. code-block:: python

                             def handle_frame(
                                 self
                               ) ->  None | RET_NONE
``"set_configstring"``    .. code-block:: python

                             def handle_set_configstring(
                                 self,
                                 index: int,
                                 value: str
                               ) ->  str | None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"chat"``                .. code-block:: python

                             def handle_chat(
                                 self,
                                 player: Player,
                                 msg: str,
                                 channel: AbstractChannel
                               ) ->  str | None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"unload"``              .. code-block:: python

                             def handle_unload(
                                 self,
                                 plugin: Plugin
                               ) ->  None | RET_NONE
``"player_connect"``      .. code-block:: python

                             def handle_player_connect(
                                 self,
                                 player: Player
                               ) ->  str | None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"player_loaded"``       .. code-block:: python

                             def handle_player_loaded(
                                 self,
                                 player: Player
                               ) ->  None | RET_NONE
``"player_disconnect"``   .. code-block:: python

                             def handle_player_disconnect(
                                 self,
                                 player: Player,
                                 reason: str | None
                               ) ->  None | RET_NONE
``"player_spawn"``        .. code-block:: python

                             def handle_player_spawn(
                                 self,
                                 player: Player
                               ) ->  None | RET_NONE
``"stats"``               .. code-block:: python

                             def handle_stats(
                                 self,
                                 stats: StatsData
                               ) ->  None | RET_NONE
``"vote_called"``         .. code-block:: python

                             def handle_vote_called(
                                 self,
                                 player: Player,
                                 vote: str,
                                 args: str | None
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"vote_started"``        .. code-block:: python

                             def handle_vote_started(
                                 self,
                                 player: Player,
                                 vote: str,
                                 args: str | None
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"vote_ended"``          .. code-block:: python

                             def handle_vote_ended(
                                 self,
                                 votes: tuple[int, int],
                                 vote: str,
                                 args: str | None,
                                 passed: bool
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"vote"``                .. code-block:: python

                             def handle_vote(
                                 self,
                                 player: Player,
                                 yes: bool
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"game_countdown"``      .. code-block:: python

                             def handle_game_countdown(
                                 self
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"game_start"``          .. code-block:: python

                             def handle_game_start(
                                 self,
                                 data: GameStartData
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"game_end"``            .. code-block:: python

                             def handle_game_end(
                                 self,
                                 data: GameEndData
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"demo_finished"``       .. code-block:: python

                             def handle_demo_finished(
                                 self,
                                 recording: Recording
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"round_countdown"``     .. code-block:: python

                             def handle_round_countdown(
                                 self,
                                 round_number: int
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"round_start"``         .. code-block:: python

                             def handle_round_start(
                                 self,
                                 round_number: int
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"round_end"``           .. code-block:: python

                             def handle_round_end(
                                 self,
                                 data: RoundEndData
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"team_switch"``         .. code-block:: python

                             def handle_team_switch(
                                 self,
                                 player: Player,
                                 old_team: str,
                                 new_team: str
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"team_switch_attempt"`` .. code-block:: python

                             def handle_team_switch_attempt(
                                 self,
                                 player: Player,
                                 old_team: str,
                                 new_team: str
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"map"``                 .. code-block:: python

                             def handle_map(
                                 self,
                                 mapname: str,
                                 factory: str
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"map_change_attempt"``  .. code-block:: python

                             def handle_map_change_attempt(
                                 self,
                                 mapname: str,
                                 factory: str | None
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"catalog_ready"``       .. code-block:: python

                             def handle_catalog_ready(
                                 self
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"new_game"``            .. code-block:: python

                             def handle_new_game(
                                 self
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"kill"``                .. code-block:: python

                             def handle_kill(
                                 self,
                                 victim: Player,
                                 killer: Player,
                                 data: KillData
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"death"``               .. code-block:: python

                             def handle_death(
                                 self,
                                 victim: Player,
                                 killer: Player | None,
                                 data: DeathData
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"userinfo"``            .. code-block:: python

                             def handle_userinfo(
                                 self,
                                 player: Player,
                                 changed: dict[str, str]
                               ) ->  dict[str, str] | None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"objective"``           .. code-block:: python

                             def handle_objective(
                                 self,
                                 player: Player,
                                 kind: Objective,
                                 count: int
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"medal"``               .. code-block:: python

                             def handle_medal(
                                 self,
                                 player: Player,
                                 medal: Medal,
                                 total: int
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"flag_status"``         .. code-block:: python

                             def handle_flag_status(
                                 self,
                                 team: FlagTeam,
                                 status: FlagStatus,
                                 player: Player | None
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"weapon_fired"``        .. code-block:: python

                             def handle_weapon_fired(
                                 self,
                                 player: Player,
                                 weapon: int
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"cvar_changed"``        .. code-block:: python

                             def handle_cvar_changed(
                                 self,
                                 cvar_name: str,
                                 old_value: str,
                                 new_value: str
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"item_pickup"``         .. code-block:: python

                             def handle_item_pickup(
                                 self,
                                 player: Player,
                                 entity_id: int,
                                 classname: str
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"item_touch"``          .. code-block:: python

                             def handle_item_touch(
                                 self,
                                 player: Player,
                                 entity_id: int,
                                 classname: str
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"kamikaze_use"``        .. code-block:: python

                             def handle_kamikaze_use(
                                 self,
                                 player: Player
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"kamikaze_explode"``    .. code-block:: python

                             def handle_kamikaze_explode(
                                 self,
                                 player: Player,
                                 is_used_on_demand: bool
                               ) ->  None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL
``"damage"``              .. code-block:: python

                             def handle_damage(
                                 self,
                                 target: Player | int | None,
                                 attacker: Player | int | None,
                                 damage: int,
                                 dflags: int,
                                 means_of_death: int
                               ) ->  None | RET_NONE
========================= =================

Class methods
=============

.. autoapimethod:: shinqlx.Plugin.get_cvar(name, return_type=str)

.. autoapimethod:: shinqlx.Plugin.set_cvar

.. autoapimethod:: shinqlx.Plugin.set_cvar_limit

.. autoapimethod:: shinqlx.Plugin.set_cvar_once

.. autoapimethod:: shinqlx.Plugin.set_cvar_limit_once

.. autoapimethod:: shinqlx.Plugin.players

.. autoapimethod:: shinqlx.Plugin.player

.. autoapimethod:: shinqlx.Plugin.msg

.. autoapimethod:: shinqlx.Plugin.console

.. autoapimethod:: shinqlx.Plugin.clean_text

.. autoapimethod:: shinqlx.Plugin.colored_name

.. autoapimethod:: shinqlx.Plugin.client_id

.. autoapimethod:: shinqlx.Plugin.find_player

.. autoapimethod:: shinqlx.Plugin.find_players

.. autoapimethod:: shinqlx.Plugin.find_by_name_or_id

.. autoapimethod:: shinqlx.Plugin.teams

.. autoapimethod:: shinqlx.Plugin.center_print

.. autoapimethod:: shinqlx.Plugin.tell

.. autoapimethod:: shinqlx.Plugin.is_vote_active

.. autoapimethod:: shinqlx.Plugin.current_vote_count

.. autoapimethod:: shinqlx.Plugin.callvote

.. autoapimethod:: shinqlx.Plugin.force_vote

.. autoapimethod:: shinqlx.Plugin.teamsize

.. autoapimethod:: shinqlx.Plugin.kick

.. autoapimethod:: shinqlx.Plugin.shuffle

.. autoapimethod:: shinqlx.Plugin.change_map

.. autoapimethod:: shinqlx.Plugin.switch

.. autoapimethod:: shinqlx.Plugin.play_sound

.. autoapimethod:: shinqlx.Plugin.play_music

.. autoapimethod:: shinqlx.Plugin.stop_sound

.. autoapimethod:: shinqlx.Plugin.stop_music

.. autoapimethod:: shinqlx.Plugin.slap

.. autoapimethod:: shinqlx.Plugin.slay

Admin commands
--------------

.. autoapimethod:: shinqlx.Plugin.timeout

.. autoapimethod:: shinqlx.Plugin.timein

.. autoapimethod:: shinqlx.Plugin.allready

.. autoapimethod:: shinqlx.Plugin.pause

.. autoapimethod:: shinqlx.Plugin.unpause

.. autoapimethod:: shinqlx.Plugin.lock

.. autoapimethod:: shinqlx.Plugin.unlock

.. autoapimethod:: shinqlx.Plugin.put

.. autoapimethod:: shinqlx.Plugin.mute

.. autoapimethod:: shinqlx.Plugin.unmute

.. autoapimethod:: shinqlx.Plugin.tempban

.. autoapimethod:: shinqlx.Plugin.ban

.. autoapimethod:: shinqlx.Plugin.unban

.. autoapimethod:: shinqlx.Plugin.opsay

.. autoapimethod:: shinqlx.Plugin.addadmin

.. autoapimethod:: shinqlx.Plugin.addmod

.. autoapimethod:: shinqlx.Plugin.demote

.. autoapimethod:: shinqlx.Plugin.abort

.. autoapimethod:: shinqlx.Plugin.addscore

.. autoapimethod:: shinqlx.Plugin.addteamscore

.. autoapimethod:: shinqlx.Plugin.setmatchtime


Declaring hooks and commands with decorators
--------------------------------------------

.. note::
   The decorators are only available in ``shinqlx``, they are not provided by the ``minqlx`` compatibility
   layer.

Instead of calling :meth:`Plugin.add_hook` and :meth:`Plugin.add_command` in the constructor, a plugin can declare
its hooks and commands directly on the methods that handle them. The hooks and commands are registered when the
plugin is loaded, and they are removed again when it is unloaded or reloaded, just like those added manually.

.. code-block:: python

   import shinqlx


   class greeter(shinqlx.Plugin):
       @shinqlx.hook(shinqlx.Events.PLAYER_CONNECT, priority=shinqlx.PRI_LOW)
       def greet_new_player(self, player):
           self.msg(f"Welcome, {player.name}^7!")

       @shinqlx.command("hello", permission=1, usage="<name>")
       def cmd_hello(self, player, msg, channel):
           channel.reply(f"Hello {player.name}^7!")

.. autoapifunction:: shinqlx.hook(event, priority=PRI_NORMAL) -> Callable

.. autoapifunction:: shinqlx.command(name, **options) -> Callable

.. autoapifunction:: shinqlx.game(state=None, message=None) -> Callable

.. autoapifunction:: shinqlx.requires_db(plugin_class) -> type

.. autoapiclass:: shinqlx.Cvar(name, default=None, *, type=None, flags=0, minimum=None, maximum=None)

The signature of the decorated method is checked against what is passed to it, as soon as the class is defined:
a command handler has to accept ``(player, msg, channel)``, and a hook has to accept the arguments of its event, which
differ from event to event, e.g. ``(player, old_team, new_team)`` for ``team_switch_attempt``. A method that cannot
be called that way, for example one that takes too few arguments, raises a :class:`TypeError` naming the method and the
expected arguments. Methods that take ``*args`` pass for any event. If the event is not yet known while the class is
defined, the check is made again when the hooks and commands are registered.

A plugin that cannot work without a database is marked with :func:`shinqlx.requires_db`. Loading it on a server without
a database driver then fails with a :exc:`~shinqlx.PluginLoadError` that names the plugin, and inside the plugin
:meth:`Plugin.require_db` gives the database with the type of a database, not of "a database or ``None``".

.. code-block:: python

   @shinqlx.requires_db
   class scoreboard(shinqlx.Plugin):
       def __init__(self):
           self.require_db().set("scoreboard:started", "1")

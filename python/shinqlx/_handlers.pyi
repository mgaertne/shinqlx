from queue import SimpleQueue
from sched import scheduler
from types import TracebackType
from typing import Any, final

from typing_extensions import Self

from ._commands import AbstractChannel

frame_tasks: scheduler
"""The scheduler of the delayed functions, run once per game frame.

It runs the functions of :func:`delay` and the timed calls of :func:`next_frame`.
"""
next_frame_tasks: SimpleQueue[Any]
"""The queue of the functions that :func:`next_frame` has deferred to the next game frame."""

def handle_rcon(cmd: str) -> bool | None:
    """Console commands that are processed as regular shinqlx commands as if the owner executes them.

    This allows the owner to interact with the Python part of shinqlx without having to connect.

    :param str cmd: The command typed in the console.
    :return: ``True``
    """

def handle_client_command(client_id: int, cmd: str) -> bool | str:
    """Parses a client command and passes it on to the event dispatcher.

    Client commands are commands such as ``"say"``, ``"say_team"``, ``"scores"``, ``"disconnect"`` and so on.

    :param int client_id: The client identifier.
    :param str cmd: The command being run by the client.
    :return: Whether to pass on the client command, or a changed client command that will be passed on.
    """

def handle_server_command(client_id: int, cmd: str) -> bool | str:
    """Handles commands sent by the server.

    :param int client_id: The client identifier.
    :param str cmd: The command being run.
    :return: Whether to pass on the server command, or a changed server command that will be passed on.
    """

def handle_frame() -> bool | None:
    """This will be called every frame.

    To allow threads to call stuff from the main thread, tasks can be scheduled using the
    :func:`shinqlx.next_frame` decorator and have it be executed here.

    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_new_game(is_restart: bool) -> bool | None:
    """This handler is called whenever a new game is initialized.

    :param bool is_restart: Whether the map is just restarted (``True``) or the whole VM has been re-initialized
        (``False``).
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_set_configstring(index: int, value: str) -> bool | None:
    """Called whenever the server tries to set a configstring.

    Can return ``False`` to stop the event.

    :param int index: The configstring index to set.
    :param str value: The value the configstring should be set to.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_player_connect(client_id: int, is_bot: bool) -> bool | str | None:
    """This will be called whenever a player tries to connect.

    If the dispatcher returns False, it will not allow the player to connect and instead show them a message
    explaining why. The default message is "You are banned from this server.".

    :param int client_id: The client identifier.
    :param bool is_bot: Whether or not the player is a bot.
    :return: ``True`` if an exception occurred during handling, a changed value, if a handler returned a different
        value while processing, ``None`` otherwise.
    """

def handle_player_loaded(client_id: int) -> bool | None:
    """This will be called whenever a player has connected and finished loading.

    That means it'll go off a bit later than the usual "X connected" messages. This will not trigger on bots.

    :param int client_id: The client identifier.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_player_disconnect(client_id: int, reason: str | None = ...) -> bool | None:
    """This will be called whenever a player disconnects.

    :param int client_id: The client identifier.
    :param str | None reason: The reason for the disconnect.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_player_spawn(client_id: int) -> bool | None:
    """Called when a player spawns.

    Note that a spectator going in free spectate mode makes the client spawn, so you'll want to check for that if you
    only want "actual" spawns.

    :param int client_id: The client identifier.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_weapon_fired(client_id: int, weapon: int) -> bool | None:
    """This will be called whenever a player fires a weapon.

    :param int client_id: The client identifier.
    :param int weapon: The weapon that is fired, the same number that :meth:`~shinqlx.Player.weapon` returns.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_objective(client_id: int, kind: str, count: int) -> bool | None:
    """This will be called whenever a player scores an objective of a team mode.

    :param int client_id: The client identifier.
    :param str kind: The objective, see :class:`~shinqlx.Objective`.
    :param int count: The new value of the counter of the player for this kind.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_medal(client_id: int, medal: str, total: int) -> bool | None:
    """This will be called whenever a player is awarded a medal.

    :param int client_id: The client identifier.
    :param str medal: The name of the medal.
    :param int total: How many medals of this kind the player holds now.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_flag_status(team: int, status: int, carrier_id: int | None) -> bool | None:
    """This will be called whenever a flag changes its state.

    :param int team: The flag, 1 for red, 2 for blue, anything else for the neutral flag.
    :param int status: 0 at base, 2 dropped, anything else taken.
    :param int | None carrier_id: The client identifier of the player that took the flag, or ``None`` for ``at base``
        and ``dropped``.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_cvar_changed(cvar_name: str, old_value: str, new_value: str) -> bool | None:
    """This will be called whenever the value of a cvar changed.

    :param str cvar_name: The name of the cvar.
    :param str old_value: The value before the change.
    :param str new_value: The value after the change.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_item_pickup(client_id: int, entity_id: int, classname: str) -> bool | None:
    """This will be called whenever a player has picked an item up.

    The item is gone by then, so the event cannot be cancelled.

    :param int client_id: The client identifier.
    :param int entity_id: The entity identifier of the item.
    :param str classname: The class name of the item, for example ``"item_armor_body"``.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_item_touch(client_id: int, entity_id: int, classname: str) -> bool | None:
    """This will be called whenever a player touches an item, before the game decides whether the player picks it up.

    Returning ``False`` from the hooks keeps the player from picking the item up.

    :param int client_id: The client identifier.
    :param int entity_id: The entity identifier of the item.
    :param str classname: The class name of the item, for example ``"item_armor_body"``.
    :return: ``False`` if the touch was stopped, ``True`` if the event is passed on to the game.
    """

def handle_map_change_attempt(mapname: str, factory: str | None = None) -> bool | None:
    """This will be called whenever the server is told to change the map, before the engine looks for the map.

    Returning ``False`` from the hooks keeps the engine from changing the map.

    :param str mapname: The name of the map that is to be loaded.
    :param str | None factory: The factory that was given with the command, ``None`` if there was none.
    :return: ``False`` if the map change was stopped, ``True`` if the event is passed on to the engine.
    """

def handle_catalog_ready() -> bool | None:
    """This will be called whenever a scan of the maps has finished and its catalog can be read.

    :return: ``False`` if the event was stopped, ``True`` if it is passed on.
    """

def handle_kamikaze_use(client_id: int) -> bool | None:
    """This will be called whenever a player uses the kamikaze item.

    :param int client_id: The client identifier.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_kamikaze_explode(client_id: int, is_used_on_demand: bool) -> bool | None:
    """This will be called whenever a kamikaze explodes.

    :param int client_id: The client identifier.
    :param bool is_used_on_demand: Whether kamikaze is used on demand.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_damage(
    target_id: int, attacker_id: int | None, damage: int, dflags: int, means_of_death: int
) -> bool | None:
    """
    .. shinqlx-only::

    This will be called whenever damage is happening in the game.

    :param int target_id: The target identifier of the inflicted damage.
    :param int | None attacker_id: The attacker identifier of the inflicted damage.
    :param int damage: The raw damage amount before applying handicaps, etc.
    :param int dflags: The damage flags. See :ref:`damage_flags`.
    :param int means_of_death: The means of death used. See :ref:`means_of_death`.
    :return: ``True`` if an exception occurred during handling, ``None`` otherwise.
    """

def handle_console_print(text: str | None) -> bool | str | None:
    """Called whenever the server prints something to the console and when rcon is used.

    :param str | None text: The text to be printed.
    :return: ``True`` if an exception occurred during handling, a changed value, if a handler returned a different
        value while processing, ``None`` otherwise.
    """

def redirect_print(channel: AbstractChannel) -> PrintRedirector:
    """Redirects print output to a channel.

    Useful for commands that execute console commands and want to redirect the output to the channel instead of
    letting it go to the console.

    To use it, use the return value with the "with" statement.

    .. code-block:: python

        def cmd_echo(self, player, msg, channel):
            with shinqlx.redirect_print(channel):
                shinqlx.console_command("echo {}".format(" ".join(msg)))

    :param AbstractChannel channel: The channel to redirect printed messages to.
    """

def register_handlers() -> None:
    """Registers the main handlers once the server has been initialized properly."""

@final
class PrintRedirector:
    """A helper :class:`ContextManager <contextlib.AbstractContextManager>` for :func:`~shinqlx.redirect_print`.

    :param AbstractChannel channel: The channel to redirect printed messages to.
    """

    channel: AbstractChannel

    def __new__(cls, channel: AbstractChannel) -> Self: ...
    def __enter__(self) -> None: ...
    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc_value: BaseException | None,
        exc_traceback: TracebackType | None,
    ) -> None: ...
    def flush(self) -> None:
        """Flushes the print queue."""

    def append(self, text: str) -> None: ...

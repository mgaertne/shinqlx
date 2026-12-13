from collections.abc import Iterable
from re import Pattern
from typing import (
    Any,
    Callable,
    Generic,
    Literal,
    SupportsIndex,
    TypeVar,
    final,
    overload,
)

import shinqlx
from typing_extensions import disjoint_base

from ._commands import AbstractChannel, Command
from ._player import Player
from ._plugin import Plugin
from ._shinqlx import Events, FlagStatus, FlagTeam, Medal, Objective, Recording

_re_vote: Pattern

_E = TypeVar("_E", bound=EventDispatcher)

@disjoint_base
class EventDispatcher(Generic[_E]):
    """The base event dispatcher.

    Each event should inherit this and provides a way to hook into events by registering an event handler.

    .. method:: dispatch(*args, **kwargs) -> str | bool | Iterable | None
       :noindex:

       Calls all the handlers that have been registered when hooking this event.

       The recommended way to use this for events that inherit this class is to override the method with explicit
       arguments (as opposed to this one's) and call this method by using ``super().dispatch()``.

       Handlers have several options for return values that can affect the flow:

       * ``shinqlx.RET_NONE`` or ``None`` -- Continue execution normally.
       * ``shinqlx.RET_STOP`` -- Stop any further handlers from being called.
       * ``shinqlx.RET_STOP_EVENT`` -- Let handlers process it, but stop the event at the engine-level.
       * ``shinqlx.RET_STOP_ALL`` -- Stop handlers **and** the event.
       * Any other value -- Passed on to :meth:`~.EventDispatcher.handle_return`, which will by default simply send a
         warning to the logger about an unknown value being returned. Can be overridden so that events can have their
         own special return values.

       The return codes in detail:

       .. list-table::
          :header-rows: 1
          :widths: 25 25 25 25

          * - Return value
            - Further handlers
            - Event reaches the engine
            - Result of ``dispatch``
          * - ``RET_NONE`` or ``None``
            - are called
            - yes
            - ``True``, unless an earlier handler returned ``RET_STOP_EVENT``
          * - ``RET_STOP``
            - are not called
            - yes
            - ``True``
          * - ``RET_STOP_EVENT``
            - are called
            - no
            - ``False``, unless a later handler returns ``RET_STOP``
          * - ``RET_STOP_ALL``
            - are not called
            - no
            - ``False``

       The handlers run ordered by their priority, from :const:`PRI_HIGHEST <shinqlx.PRI_HIGHEST>` to
       :const:`PRI_LOWEST <shinqlx.PRI_LOWEST>`. Within one priority the handlers of the plugins run in the order in
       which the plugins registered their first hook for the event. An exception in a handler is logged and the next
       handler is called.

       :param args: Any arguments.
       :param kwargs: Any keyword arguments.
       :return: Whether to pass the event to the engine, or a changed event value that is passed on to the engine.
    """

    name: str
    """The name of the event dispatcher.

    **Read-only**.
    """
    plugins: dict[
        Plugin,
        tuple[
            Iterable[Callable],
            Iterable[Callable],
            Iterable[Callable],
            Iterable[Callable],
            Iterable[Callable],
        ],
    ]
    """Dictionary of the registered plugins for this event dispatcher.

    **Read-only**.
    """
    _args: Iterable[str] | None
    _return_value: str | bool | Iterable | None
    no_debug: Iterable[str]
    """Events for which no debug messages are produced in the logfile.

    By default this is set to: ``"frame"``, ``"set_configstring"``, ``"stats"``, ``"server_command"``, ``"death"``,
    ``"kill"``, ``"command"``, ``"console_print"``, ``"damage"``, ``"cvar_changed"``, ``"item_touch"``,
    ``"weapon_fired"``

    The cvar ``qlx_noDebugEvents`` replaces this list for the log, see :ref:`logging`. The property always shows the
    built-in default.

    **Read-only**.
    """
    need_zmq_stats_enabled: bool
    """Whether the event dispatcher needs ``zmq_stats_enable`` to be enabled.

    **Read-only**.
    """

    def __init__(self) -> None: ...
    def handle_return(self, handler: Callable, value: object) -> Any:
        """Handles non-standard return values in subclasses.

        The default implementation will simply log a warning.

        :param Callable handler: The handler for the event.
        :param int | str | None value: The non-standard return value that was returned.
        :return: A changed return value, or ``None``.
        """

    @overload
    def dispatch(self: EventDispatcher[ConsolePrintDispatcher], text: str) -> str | bool: ...
    @overload
    def dispatch(self: EventDispatcher[CommandDispatcher], caller: Player, command: Command, args: str) -> None: ...
    @overload
    def dispatch(self: EventDispatcher[ClientCommandDispatcher], player: Player, cmd: str) -> str | bool: ...
    @overload
    def dispatch(self: EventDispatcher[ServerCommandDispatcher], player: Player | None, cmd: str) -> str | bool: ...
    @overload
    def dispatch(self: EventDispatcher[FrameEventDispatcher]) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[SetConfigstringDispatcher], index: int, value: str) -> str | bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[ChatEventDispatcher], player: Player, msg: str, channel: AbstractChannel
    ) -> str | bool: ...
    @overload
    def dispatch(self: EventDispatcher[UnloadDispatcher], plugin: Plugin | str) -> None: ...
    @overload
    def dispatch(self: EventDispatcher[PlayerConnectDispatcher], player: Player) -> str | bool: ...
    @overload
    def dispatch(self: EventDispatcher[PlayerLoadedDispatcher], player: Player) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[PlayerDisconnectDispatcher], player: Player, reason: str | None) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[PlayerSpawnDispatcher], player: Player) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[StatsDispatcher], data: shinqlx.StatsData) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[VoteCalledDispatcher], player: Player, vote: str, args: str | None) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[VoteStartedDispatcher], vote: str, args: str | None) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[VoteEndedDispatcher], passed: bool) -> None: ...
    @overload
    def dispatch(self: EventDispatcher[VoteDispatcher], player: Player, yes: bool) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[GameCountdownDispatcher]) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[GameStartDispatcher], data: shinqlx.GameStartData) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[GameEndDispatcher], data: shinqlx.GameEndData) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[RoundCountdownDispatcher], round_number: int) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[RoundStartDispatcher], round_number: int) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[RoundEndDispatcher], data: shinqlx.RoundEndData) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[TeamSwitchDispatcher], player: Player, old_team: str, new_team: str) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[TeamSwitchAttemptDispatcher], player: Player, old_team: str, new_team: str
    ) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[MapDispatcher], mapname: str, factory: str) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[MapChangeAttemptDispatcher], mapname: str, factory: str | None = ...
    ) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[CatalogReadyDispatcher]) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[NewGameDispatcher]) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[KillDispatcher], victim: Player, killer: Player, data: shinqlx.KillData
    ) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[DeathDispatcher], victim: Player, killer: Player | None, data: shinqlx.DeathData
    ) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[DemoFinishedDispatcher], recording: Recording) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[UserinfoDispatcher], player: Player, changed: shinqlx.UserinfoEventInput
    ) -> bool | shinqlx.UserinfoEventInput: ...
    @overload
    def dispatch(
        self: EventDispatcher[CvarChangedDispatcher], cvar_name: str, old_value: str, new_value: str
    ) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[ObjectiveDispatcher], player: Player, kind: Objective, count: int) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[MedalDispatcher], player: Player, medal: Medal, total: int) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[FlagStatusDispatcher],
        team: FlagTeam,
        status: FlagStatus,
        player: Player | None,
    ) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[WeaponFiredDispatcher], player: Player, weapon: int) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[ItemPickupDispatcher], player: Player, entity_id: int, classname: str
    ) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[ItemTouchDispatcher], player: Player, entity_id: int, classname: str
    ) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[KamikazeUseDispatcher], player: Player) -> bool: ...
    @overload
    def dispatch(self: EventDispatcher[KamikazeExplodeDispatcher], player: Player, is_used_on_demand: bool) -> bool: ...
    @overload
    def dispatch(
        self: EventDispatcher[DamageDispatcher],
        target: Player | int | None,
        attacker: Player | int | None,
        damage: int,
        dflags: int,
        means_of_death: int,
    ) -> bool: ...
    @overload
    def dispatch(self, *args: Any, **kwargs: Any) -> str | bool | Iterable | None: ...
    def add_hook(self, plugin: str, handler: Callable, priority: SupportsIndex = ...) -> None:
        """Hook the event, making the handler get called with relevant arguments whenever the event takes place.

        :param Plugin | str plugin: The plugin that's hooking the event.
        :param Callable handler: The handler to be called when the event takes place.
        :param int | Priorities priority: The priority of the hook. Determines the order the handlers are called in.
            Valid values: :const:`PRI_LOWEST <shinqlx.PRI_LOWEST>`, :const:`PRI_LOW <shinqlx.PRI_LOW>`,
            :const:`PRI_NORMAL <shinqlx.PRI_NORMAL>`, :const:`PRI_HIGH <shinqlx.PRI_HIGH>`,
            :const:`PRI_HIGHEST <shinqlx.PRI_HIGHEST>` (default: ``PRI_NORMAL``)
        :raises ValueError: when passed an invalid priority, or the event is already registered with the same handler.
        :raises AssertionError: if the hook requires ``zmq_stats_enable`` cvar to be set to ``1``, but it was
            disabled.
        """

    def remove_hook(self, plugin: str, handler: Callable, priority: SupportsIndex = ...) -> None:
        """Removes a previously hooked event.

        :param Plugin | str plugin: The plugin that hooked the event.
        :param Callable handler: The handler used when hooked.
        :param int | Priorities priority: The priority of the hook when hooked.
        :raises ValueError: if the event has not been hooked up with the handler provided.
        """

@final
class ConsolePrintDispatcher(EventDispatcher[ConsolePrintDispatcher]):
    """Event that goes off whenever the console prints something, including those with :func:`~shinqlx.console_print`.

    ``name = "console_print"``

    .. method:: dispatch(text) -> str | bool

       :param str text: The text to print.
       :return: Whether to pass on the event to the engine, or a changed text to print to the console.
    """

@final
class CommandDispatcher(EventDispatcher[CommandDispatcher]):
    """Event that goes off when a command is executed.

    This can be used to for instance keep a log of all the commands admins have used.

    ``name = "command"``

    .. method:: dispatch(caller, command, args)

       :param Player caller: The player that issued the command.
       :param Command command: The command that was triggered.
       :param str args: Any additional arguments to the command.
    """

@final
class ClientCommandDispatcher(EventDispatcher[ClientCommandDispatcher]):
    """Event that triggers with any client command.

    This overlaps with other events, such as "chat".

    ``name = "client_command"``

    .. method:: dispatch(player, cmd) -> str | bool

       :param Player player: The player that issued the command.
       :param str cmd: The command the player issued.
       :return: Whether to pass on the event to the engine, or a changed command.
    """

@final
class ServerCommandDispatcher(EventDispatcher[ServerCommandDispatcher]):
    """Event that triggers with any server command sent by the server.

    This includes :func:`~shinqlx.send_server_command`. Can be cancelled.

    ``name = "server_command"``

    .. method:: dispatch(player, cmd) -> str | bool

       :param Player | None player: The player (if any) the server command is issued for.
       :param str cmd: The command that was issued.
       :return: Whether to pass on the event to the engine, or a changed command.
    """

@final
class FrameEventDispatcher(EventDispatcher[FrameEventDispatcher]):
    """Event that triggers every frame.

    Cannot be cancelled.

    ``name = "frame"``

    .. method:: dispatch() -> bool

       :return: Whether to pass on the event to the engine.
    """

@final
class SetConfigstringDispatcher(EventDispatcher[SetConfigstringDispatcher]):
    """Event that triggers when the server tries to set a configstring.

    You can stop this event and use :func:`~shinqlx.set_configstring` to modify it, but a more elegant way to do it is
    simply returning the new configstring in the handler, and the modified one will go down the plugin chain instead.

    ``name = "set_configstring"``

    .. method:: dispatch(index, value) -> str | bool

       :param int index: The configstring index to be set.
       :param str value: The value to set the configstring index to.
       :return: Whether to pass on the event to the engine, or a changed configstring value.
    """

@final
class ChatEventDispatcher(EventDispatcher[ChatEventDispatcher]):
    """Event that triggers with the "say" command.

    If the handler cancels it, the message will also be cancelled.

    ``name = "chat"``

    .. method:: dispatch(player, msg, channel) -> str | bool

       :param Player player: The player that issued the chat event.
       :param str msg: The chat message that was sent.
       :param AbstractChannel channel: The channel the chat message was sent to.
       :return: Whether to pass on the event to the engine, or a chat message.
    """

@final
class UnloadDispatcher(EventDispatcher[UnloadDispatcher]):
    """Event that triggers whenever a plugin is unloaded.

    Cannot be cancelled.

    ``name = "unload"``

    .. method:: dispatch(plugin)

       :param Plugin | str plugin: The plugin that was about to be unloaded.
    """

@final
class PlayerConnectDispatcher(EventDispatcher[PlayerConnectDispatcher]):
    def handle_return(self, handler: Callable, value: object) -> Any: ...

@final
class PlayerLoadedDispatcher(EventDispatcher[PlayerLoadedDispatcher]):
    """Event that triggers whenever a player connects *and* finishes loading.

    This means it'll trigger later than the "X connected" messages in-game, and it will also trigger when a map
    changes and players finish loading it.

    ``name = "player_loaded"``

    .. method:: dispatch(player) -> bool

       :param Player player: The player that finished connecting to the server.
       :return: Whether to pass on the event to the engine.
    """

@final
class PlayerDisconnectDispatcher(EventDispatcher[PlayerDisconnectDispatcher]):
    """Event that triggers whenever a player disconnects.

    Cannot be cancelled.

    ``name = "player_disconnect"``

    .. method:: dispatch(player, reason) -> bool

       :param Player player: The player that is disconnecting.
       :param str | None reason: The reason why the player disconnects.
       :return: Whether to pass on the event to the engine.
    """

@final
class PlayerSpawnDispatcher(EventDispatcher[PlayerSpawnDispatcher]):
    """Event that triggers when a player spawns.

    Cannot be cancelled.

    ``name = "player_spawn"``

    .. method:: dispatch(player) -> bool

       :param Player player: The player that is spawning.
       :return: Whether to pass on the event to the engine.
    """

@final
class StatsDispatcher(EventDispatcher[StatsDispatcher]):
    """Event that triggers whenever the server sends stats over ZMQ.

    ``name = "stats"``

    ``need_zmq_stats_enabled = False``

    .. method:: dispatch(data) -> bool

       :param dict data: The raw stats event that was sent via ZMQ.
       :return: Whether to pass on the event to the engine.
    """

@final
class VoteCalledDispatcher(EventDispatcher[VoteCalledDispatcher]):
    """Event that goes off whenever a player tries to call a vote.

    Note that this goes off even if it's a vote command that is invalid. Use vote_started if you only need votes that
    actually go through. Use this one for custom votes.

    ``name = "vote_called"``

    .. method:: dispatch(player, vote, args) -> bool

       :param Player player: The player that called the vote.
       :param str vote: The vote that was called.
       :param str | None args: Additional arguments to the vote.
       :return: Whether to pass on the event to the engine.
    """

@final
class VoteStartedDispatcher(EventDispatcher[VoteStartedDispatcher]):
    _caller: Player | None

    def __init__(self) -> None: ...
    def caller(self, player: Player | None) -> None:
        """Sets the caller for the next ``"vote_started"`` event.

        :param Player | None player: The player that shall start the next ``"vote_started"`` event.
        """

@final
class VoteEndedDispatcher(EventDispatcher[VoteEndedDispatcher]):
    """Event that goes off whenever a vote either passes or fails.

    ``name = "vote_ended"``

    .. method:: dispatch(passed)

       :param bool passed: Whether or not the vote succeeded.
    """

@final
class VoteDispatcher(EventDispatcher[VoteDispatcher]):
    """Event that goes off whenever someone tries to vote either yes or no.

    ``name = "vote"``

    .. method:: dispatch(player, yes) -> bool

       :param Player player: The player that voted.
       :param bool yes: Whether the player voted in favor of the vote.
       :return: Whether to pass on the event to the engine.
    """

@final
class GameCountdownDispatcher(EventDispatcher[GameCountdownDispatcher]):
    """Event that goes off when the countdown before a game starts.

    ``name = "game_countdown"``

    .. method:: dispatch() -> bool

       :return: Whether to pass on the event to the engine.
    """

@final
class GameStartDispatcher(EventDispatcher[GameStartDispatcher]):
    """Event that goes off when a game starts.

    ``name = "game_start"``

    ``need_zmq_stats_enabled = False``

    .. method:: dispatch(data) -> bool

       :param dict data: The raw game start event data received via ZMQ.
       :return: Whether to pass on the event to the engine.
    """

@final
class GameEndDispatcher(EventDispatcher[GameEndDispatcher]):
    """Event that goes off when a game ends.

    ``name = "game_end"``

    ``need_zmq_stats_enabled = False``

    .. method:: dispatch(data) -> bool

       :param dict data: The raw game end event data received via ZMQ.
       :return: Whether to pass on the event to the engine.
    """

@final
class RoundCountdownDispatcher(EventDispatcher[RoundCountdownDispatcher]):
    """Event that goes off when the countdown before a round starts.

    ``name = "round_countdown"``

    .. method:: dispatch(round_number) -> bool

       :param int round_number: The round number that is about to start.
       :return: Whether to pass on the event to the engine.
    """

@final
class RoundStartDispatcher(EventDispatcher[RoundStartDispatcher]):
    """Event that goes off when a round starts.

    ``name = "round_start"``

    .. method:: dispatch(round_number) -> bool

       :param int round_number: The round number that is about to start.
       :return: Whether to pass on the event to the engine.
    """

@final
class RoundEndDispatcher(EventDispatcher[RoundEndDispatcher]):
    """Event that goes off when a round ends.

    ``name = "round_end"``

    ``need_zmq_stats_enabled = False``

    .. method:: dispatch(data) -> bool

       :param dict data: The raw round end event data received via ZMQ.
       :return: Whether to pass on the event to the engine.
    """

@final
class TeamSwitchDispatcher(EventDispatcher[TeamSwitchDispatcher]):
    """For when a player switches teams.

    If cancelled, simply put the player back in the old team.

    If possible, consider using ``"team_switch_attempt"`` (:class:`~shinqlx.TeamSwitchAttemptDispatcher`) for a
    cleaner solution if you need to cancel the event.

    ``name = "team_switch"``

    ``need_zmq_stats_enabled = False``

    .. method:: dispatch(player, old_team, new_team) -> bool

       :param Player player: The player that was switched.
       :param str old_team: The old team of the player.
       :param str new_team: The team the player switched to.
       :return: Whether to pass on the event to the engine.
    """

@final
class TeamSwitchAttemptDispatcher(EventDispatcher[TeamSwitchAttemptDispatcher]):
    """For when a player attempts to join a team.

    Prevents the player from doing it when cancelled.

    When players click the Join Match button, it sends "team a" (with the "a" being "any", presumably), meaning the
    new_team argument can also be "any" in addition to all the other teams.

    ``name = "team_switch_attempt"``

    .. method:: dispatch(player, old_team, new_team) -> bool

       :param Player player: The player that attempts to switch teams.
       :param str old_team: The team the player is currently in.
       :param str new_team: The team the player tries to join. Can also be ``"any"``.
       :return: Whether to pass on the event to the engine.
    """

@final
class MapDispatcher(EventDispatcher[MapDispatcher]):
    """Event that goes off when a map is loaded, even if the same map is loaded again.

    ``name = "map"``

    .. method:: dispatch(mapname, factory) -> bool

       :param str mapname: The name of the new map.
       :param str factory: The factory for the map change.
       :return: Whether to pass on the event to the engine.
    """

@final
class MapChangeAttemptDispatcher(EventDispatcher[MapChangeAttemptDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off when the server is told to change the map with ``map`` or ``devmap``, before the engine looks
    for the map.

    Every way to change the map goes through here: the console, rcon, ``callvote map`` and ``!map`` of the plugins.
    A hook can mount the workshop item that holds the map, e.g. with :func:`~shinqlx.unmount_workshop_item` and
    ``steam_downloadugc``, and let the engine go on. Stopping the event keeps the engine from changing the map. Do not
    change the map again from a hook, that dispatches the event again.

    ``name = "map_change_attempt"``

    .. method:: dispatch(mapname, factory=None) -> bool

       :param str mapname: The name of the map that is to be loaded.
       :param str | None factory: The factory that was given with the command, ``None`` if there was none.
       :return: Whether to pass on the event to the engine.
    """

@final
class CatalogReadyDispatcher(EventDispatcher[CatalogReadyDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off when a scan of the maps has finished, so the maps catalog can be read.

    It goes off in the frame after every scan, also after :func:`~shinqlx.reload_maps`. A plugin that is loaded after
    the first scan does not see it, :func:`~shinqlx.catalog_ready` tells whether a catalog is there already.

    ``name = "catalog_ready"``

    .. method:: dispatch() -> bool

       :return: Whether to pass on the event to the engine.
    """

@final
class NewGameDispatcher(EventDispatcher[NewGameDispatcher]):
    """Event that goes off when the game module is initialized.

    This happens when new maps are loaded, a game is aborted, a game ends but stays on the same map, or when the game
    itself starts.

    ``name = "new_game"``

    .. method:: dispatch() -> bool

       :return: Whether to pass on the event to the engine.
    """

@final
class KillDispatcher(EventDispatcher[KillDispatcher]):
    """Event that goes off when someone is killed.

    ``name = "kill"``

    ``need_zmq_stats_enabled = False``

    .. method:: dispatch(victim, killer, data) -> bool

       :param Player victim: The player that was killed.
       :param Player killer: The player that killed the victim.
       :param dict data: The raw kill event data received via ZMQ.
       :return: Whether to pass on the event to the engine.
    """

@final
class DeathDispatcher(EventDispatcher[DeathDispatcher]):
    """Event that goes off when someone dies.

    ``name = "death"``

    ``need_zmq_stats_enabled = False``

    .. method:: dispatch(victim, killer, data) -> bool

       :param Player victim: The player that was killed.
       :param Player | None killer: The player that killed the victim, or ``None`` if victim died from an
           environmental hazard.
       :param dict data: The raw kill event data received via ZMQ.
       :return: Whether to pass on the event to the engine.
    """

@final
class DemoFinishedDispatcher(EventDispatcher[DemoFinishedDispatcher]):
    """
    .. shinqlx-only::

    .. cargo-feature:: demo-recording

    Event that goes off when the file of a match recording is written.

    See :func:`~shinqlx.request_demo`. A recording that is still open when the server stops is not reported.

    ``name = "demo_finished"``

    ``need_zmq_stats_enabled = False``

    .. method:: dispatch(recording) -> bool

       :param Recording recording: The finished recording.
       :return: Whether to continue with the event.
    """

@final
class UserinfoDispatcher(EventDispatcher[UserinfoDispatcher]):
    """Event for clients changing their userinfo.

    ``name = "userinfo"``

    .. method:: dispatch(player, changed) -> bool | dict

       :param Player player: The player that changed their userinfo.
       :param dict changed: The changed userinfo values.
       :return: Whether to pass on the event to the engine, or the new changed userinfo values.
    """

@final
class WeaponFiredDispatcher(EventDispatcher[WeaponFiredDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off when a player fires a weapon, before the game fires it.

    It cannot be cancelled. The event goes off for every shot, so keep the hooks cheap. The log does not contain a line
    per event by default, see :ref:`logging`.

    ``name = "weapon_fired"``

    .. method:: dispatch(player, weapon) -> bool

       :param Player player: The player that fires.
       :param int weapon: The weapon that is fired, the same number that :meth:`~shinqlx.Player.weapon` returns.
       :return: Always ``True``.
    """

@final
class ObjectiveDispatcher(EventDispatcher[ObjectiveDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off when a player scores an objective in a team mode.

    It cannot be cancelled. The server compares the objective counters of the players once per frame, so the event goes
    off a moment after the score, and only while a plugin hooks it or the log wants a line for it.

    ``name = "objective"``

    .. method:: dispatch(player, kind, count) -> bool

       :param Player player: The player that scored.
       :param Objective kind: What was scored, a member of :class:`~shinqlx.Objective`. It is a string as well,
          ``kind == "capture"`` works.
       :param int count: The new value of the counter of the player for this kind.
       :return: Always ``True``.
    """

@final
class MedalDispatcher(EventDispatcher[MedalDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off when a player is awarded a medal.

    It cannot be cancelled. The game module builds its ``PLAYER_MEDAL`` stats message in a function that shinqlx finds
    by byte pattern; the event goes off right before it, whether ``zmq_stats_enable`` is set or not, and only while a
    plugin hooks it or the log wants a line for it.

    ``name = "medal"``

    .. method:: dispatch(player, medal, total) -> bool

       :param Player player: The player that got the medal.
       :param Medal medal: The medal, a member of :class:`~shinqlx.Medal`; it is a string as well,
          ``medal == "IMPRESSIVE"`` works. A name that this build does not know is handed over as a plain string.
       :param int total: How many medals of this kind the player holds now.
       :return: Always ``True``.
    """

@final
class FlagStatusDispatcher(EventDispatcher[FlagStatusDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off when a flag changes its state in a flag mode.

    It cannot be cancelled. It is raised by the function of the game module that builds the ``FLAG_STATUS`` stats
    message, so it needs no ``zmq_stats_enable``.

    ``name = "flag_status"``

    .. method:: dispatch(team, status, player) -> bool

       :param FlagTeam team: The flag, a member of :class:`~shinqlx.FlagTeam`. It is a string as well,
          ``team == "red"`` works.
       :param FlagStatus status: The state, a member of :class:`~shinqlx.FlagStatus`; ``status == "taken"`` works too.
       :param Player player: The player that took the flag, or ``None``: the game names nobody when the flag is back at
          its base or dropped.
       :return: Always ``True``.
    """

@final
class CvarChangedDispatcher(EventDispatcher[CvarChangedDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off after the value of a cvar changed.

    It makes no difference whether the engine, the console, a client with rcon access or a plugin changed it. The value
    is set already, so the event cannot be cancelled. Cvars that did not exist before and changes that do not change the
    value are not reported. Changes that a handler of this event causes itself are not reported again. The engine
    changes some cvars by itself, for example ``mapname``, ``nextmap`` and ``g_levelStartTime`` on every map change, so
    filter
    by the name early in the hook.

    ``name = "cvar_changed"``

    .. method:: dispatch(cvar_name, old_value, new_value) -> bool

       :param str cvar_name: The name of the cvar.
       :param str old_value: The value before the change.
       :param str new_value: The value after the change.
       :return: Always ``True``.
    """

@final
class ItemPickupDispatcher(EventDispatcher[ItemPickupDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off after a player has picked an item up.

    The game module already took the item away by then, so the event cannot be cancelled; use ``item_touch`` to keep a
    player from picking an item up. A pickup is recognised by the item being gone right after the touch.

    ``name = "item_pickup"``

    .. method:: dispatch(player, entity_id, classname) -> bool

       :param Player player: The player that picked the item up.
       :param int entity_id: The entity identifier of the item.
       :param str classname: The class name of the item, for example ``"item_armor_body"``.
       :return: Always ``True``.
    """

@final
class ItemTouchDispatcher(EventDispatcher[ItemTouchDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off when a player touches an item, before the game decides whether the player picks it up.

    The game calls this for every frame in which the player overlaps the item, also when the player cannot pick it up
    (full health, for example), so keep the hooks cheap. Stopping the event keeps the player from picking the item up.

    ``name = "item_touch"``

    .. method:: dispatch(player, entity_id, classname) -> bool

       :param Player player: The player that touches the item.
       :param int entity_id: The entity identifier of the item.
       :param str classname: The class name of the item.
       :return: Whether to pass on the event to the engine.
    """

@final
class KamikazeUseDispatcher(EventDispatcher[KamikazeUseDispatcher]):
    """Event that goes off when a player uses the kamikaze item.

    ``name = "kamikaze_use"``

    .. method:: dispatch(player) -> bool

       :param Player player: The player that used their kamikaze holdable.
       :return: Whether to pass on the event to the engine.
    """

@final
class KamikazeExplodeDispatcher(EventDispatcher[KamikazeExplodeDispatcher]):
    """Event that goes off when the kamikaze of a player explodes.

    ``name = "kamikaze_explode"``

    .. method:: dispatch(player, is_used_on_demand) -> bool

       :param Player player: The player that had their kamikaze holdable explode.
       :param bool is_used_on_demand: Whether the player used the kamikaze on their demand, or not.
       :return: Whether to pass on the event to the engine.
    """

@final
class DamageDispatcher(EventDispatcher[DamageDispatcher]):
    """
    .. shinqlx-only::

    Event that goes off when someone is inflicted with damage.

    This is a notification only: the event cannot be cancelled and the damage cannot be changed by a handler, whatever
    it returns.

    ``name = "damage"``

    .. method:: dispatch(target, attacker, damage, dflags, means_of_death) -> bool

       :param Player | int | None target: The target of the inflicted damage.
       :param Player | int | None attacker: The attacker for the inflicted damage.
       :param int damage: The raw damage amount before applying handicaps, etc.
       :param int dflags: The damage flags. See :ref:`damage_flags`.
       :param int means_of_death: The means of death used. See :ref:`means_of_death`.
       :return: The result of the dispatch. The engine ignores it.
    """

@final
class EventDispatcherManager:
    """Holds all the event dispatchers and provides access to them by event name.

    The dispatcher instances are accessed like in a dictionary with the event name as a key. Only one dispatcher can be
    used per event.
    """

    def __init__(self) -> None: ...
    @property
    def _dispatchers(self) -> dict[str, EventDispatcher]: ...
    @overload
    def __getitem__(self, key: Literal["console_print", Events.CONSOLE_PRINT], /) -> ConsolePrintDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["command", Events.COMMAND], /) -> CommandDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["client_command", Events.CLIENT_COMMAND], /) -> ClientCommandDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["server_command", Events.SERVER_COMMAND], /) -> ServerCommandDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["frame", Events.FRAME], /) -> FrameEventDispatcher: ...
    @overload
    def __getitem__(
        self, key: Literal["set_configstring", Events.SET_CONFIGSTRING], /
    ) -> SetConfigstringDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["chat", Events.CHAT], /) -> ChatEventDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["unload", Events.UNLOAD], /) -> UnloadDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["player_connect", Events.PLAYER_CONNECT], /) -> PlayerConnectDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["player_loaded", Events.PLAYER_LOADED], /) -> PlayerLoadedDispatcher: ...
    @overload
    def __getitem__(
        self, key: Literal["player_disconnect", Events.PLAYER_DISCONNECT], /
    ) -> PlayerDisconnectDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["player_spawn", Events.PLAYER_SPAWN], /) -> PlayerSpawnDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["stats", Events.STATS], /) -> StatsDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["vote_called", Events.VOTE_CALLED], /) -> VoteCalledDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["vote_started", Events.VOTE_STARTED], /) -> VoteStartedDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["vote_ended", Events.VOTE_ENDED], /) -> VoteEndedDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["vote", Events.VOTE], /) -> VoteDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["game_countdown", Events.GAME_COUNTDOWN], /) -> GameCountdownDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["game_start", Events.GAME_START], /) -> GameStartDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["game_end", Events.GAME_END], /) -> GameEndDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["round_countdown", Events.ROUND_COUNTDOWN], /) -> RoundCountdownDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["round_start", Events.ROUND_START], /) -> RoundStartDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["round_end", Events.ROUND_END], /) -> RoundEndDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["team_switch", Events.TEAM_SWITCH], /) -> TeamSwitchDispatcher: ...
    @overload
    def __getitem__(
        self, key: Literal["team_switch_attempt", Events.TEAM_SWITCH_ATTEMPT], /
    ) -> TeamSwitchAttemptDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["map", Events.MAP], /) -> MapDispatcher: ...
    @overload
    def __getitem__(
        self, key: Literal["map_change_attempt", Events.MAP_CHANGE_ATTEMPT], /
    ) -> MapChangeAttemptDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["catalog_ready", Events.CATALOG_READY], /) -> CatalogReadyDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["new_game", Events.NEW_GAME], /) -> NewGameDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["kill", Events.KILL], /) -> KillDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["death", Events.DEATH], /) -> DeathDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["demo_finished", Events.DEMO_FINISHED], /) -> DemoFinishedDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["userinfo", Events.USERINFO], /) -> UserinfoDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["objective", Events.OBJECTIVE], /) -> ObjectiveDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["medal", Events.MEDAL], /) -> MedalDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["flag_status", Events.FLAG_STATUS], /) -> FlagStatusDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["weapon_fired", Events.WEAPON_FIRED], /) -> WeaponFiredDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["cvar_changed", Events.CVAR_CHANGED], /) -> CvarChangedDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["item_pickup", Events.ITEM_PICKUP], /) -> ItemPickupDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["item_touch", Events.ITEM_TOUCH], /) -> ItemTouchDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["kamikaze_use", Events.KAMIKAZE_USE], /) -> KamikazeUseDispatcher: ...
    @overload
    def __getitem__(
        self, key: Literal["kamikaze_explode", Events.KAMIKAZE_EXPLODE], /
    ) -> KamikazeExplodeDispatcher: ...
    @overload
    def __getitem__(self, key: Literal["damage", Events.DAMAGE], /) -> DamageDispatcher: ...
    def __contains__(self, key: str, /) -> bool: ...
    def add_dispatcher(self, dispatcher: type[EventDispatcher]) -> None:
        """Adds a dispatcher.

        :param type[EventDispatcher] dispatcher: The class of the dispatcher to be added.
        :raises ValueError: if the event name is already taken or the dispatcher is not a subclass of
            :class:`~shinqlx.EventDispatcher`.
        """

    def remove_dispatcher(self, dispatcher: type[EventDispatcher]) -> None:
        """Removes a dispatcher.

        :param type[EventDispatcher] dispatcher: The class of the dispatcher to be removed.
        :raises ValueError: if the event name was not added.
        """

    def remove_dispatcher_by_name(self, event_name: str) -> None:
        """Removes a dispatcher by its event name.

        :param str event_name: The event name of the dispatcher to be removed.
        :raises ValueError: if the event name was not added.
        """

EVENT_DISPATCHERS: EventDispatcherManager
"""The central event dispatcher manager that holds all registered event dispatchers."""

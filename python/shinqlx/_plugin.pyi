import builtins
from collections.abc import Iterable, Mapping, Sequence
from logging import Logger
from typing import (
    Any,
    Callable,
    ClassVar,
    Generic,
    Literal,
    SupportsIndex,
    TypeVar,
    final,
    overload,
)

import shinqlx
from typing_extensions import Concatenate, Never, TypeAlias, Unpack, disjoint_base

from ._commands import AbstractChannel, Command, ReplyKwargs
from ._game import Game
from ._player import Player
from ._shinqlx import Events, FlagStatus, FlagTeam, GameStates, Medal, Objective, Recording, Teams
from .database import Redis

_PluginT = TypeVar("_PluginT", bound=Plugin)
_HandlerT = TypeVar("_HandlerT", bound=Callable[..., object])
_CvarT = TypeVar("_CvarT")

_ConsolePrintHookHandler: TypeAlias = Callable[[str], str | shinqlx.CancellableEventReturn]
_ConsolePrintHookMethod: TypeAlias = Callable[[_PluginT, str], str | shinqlx.CancellableEventReturn]
_CommandHookHandler: TypeAlias = Callable[[Player, Command, str], shinqlx.CancellableEventReturn]
_CommandHookMethod: TypeAlias = Callable[[_PluginT, Player, Command, str], shinqlx.CancellableEventReturn]
_ClientCommandHookHandler: TypeAlias = Callable[[Player | None, str], str | bool | shinqlx.CancellableEventReturn]
_ClientCommandHookMethod: TypeAlias = Callable[
    [_PluginT, Player | None, str], str | bool | shinqlx.CancellableEventReturn
]
_ServerCommandHookHandler: TypeAlias = Callable[[Player | None, str], str | shinqlx.CancellableEventReturn]
_ServerCommandHookMethod: TypeAlias = Callable[[_PluginT, Player | None, str], str | shinqlx.CancellableEventReturn]
_FrameHookHandler: TypeAlias = Callable[[], shinqlx.UncancellableEventReturn]
_FrameHookMethod: TypeAlias = Callable[[_PluginT], shinqlx.UncancellableEventReturn]
_SetConfigstringHookHandler: TypeAlias = Callable[[int, str], str | shinqlx.CancellableEventReturn]
_SetConfigstringHookMethod: TypeAlias = Callable[[_PluginT, int, str], str | shinqlx.CancellableEventReturn]
_ChatHookHandler: TypeAlias = Callable[[Player, str, AbstractChannel], str | shinqlx.CancellableEventReturn]
_ChatHookMethod: TypeAlias = Callable[[_PluginT, Player, str, AbstractChannel], str | shinqlx.CancellableEventReturn]
_UnloadHookHandler: TypeAlias = Callable[[Plugin], shinqlx.UncancellableEventReturn]
_UnloadHookMethod: TypeAlias = Callable[[_PluginT, Plugin], shinqlx.UncancellableEventReturn]
_PlayerConnectHookHandler: TypeAlias = Callable[[Player], str | shinqlx.CancellableEventReturn]
_PlayerConnectHookMethod: TypeAlias = Callable[[_PluginT, Player], str | shinqlx.CancellableEventReturn]
_PlayerLoadedHookHandler: TypeAlias = Callable[[Player], shinqlx.UncancellableEventReturn]
_PlayerLoadedHookMethod: TypeAlias = Callable[[_PluginT, Player], shinqlx.UncancellableEventReturn]
_PlayerDisconnectHookHandler: TypeAlias = Callable[[Player, str | None], shinqlx.UncancellableEventReturn]
_PlayerDisconnectHookMethod: TypeAlias = Callable[[_PluginT, Player, str | None], shinqlx.UncancellableEventReturn]
_PlayerSpawnHookHandler: TypeAlias = Callable[[Player], shinqlx.UncancellableEventReturn]
_PlayerSpawnHookMethod: TypeAlias = Callable[[_PluginT, Player], shinqlx.UncancellableEventReturn]
_StatsHookHandler: TypeAlias = Callable[[shinqlx.StatsData], shinqlx.UncancellableEventReturn]
_StatsHookMethod: TypeAlias = Callable[[_PluginT, shinqlx.StatsData], shinqlx.UncancellableEventReturn]
_VoteCalledHookHandler: TypeAlias = Callable[[Player, str, str | None], shinqlx.CancellableEventReturn]
_VoteCalledHookMethod: TypeAlias = Callable[[_PluginT, Player, str, str | None], shinqlx.CancellableEventReturn]
_VoteStartedHookHandler: TypeAlias = Callable[[Player, str, str | None], shinqlx.CancellableEventReturn]
_VoteStartedHookMethod: TypeAlias = Callable[[_PluginT, Player, str, str | None], shinqlx.CancellableEventReturn]
_VoteEndedHookHandler: TypeAlias = Callable[[tuple[int, int], str, str | None, bool], shinqlx.CancellableEventReturn]
_VoteEndedHookMethod: TypeAlias = Callable[
    [_PluginT, tuple[int, int], str, str | None, bool], shinqlx.CancellableEventReturn
]
_VoteHookHandler: TypeAlias = Callable[[Player, bool], shinqlx.CancellableEventReturn]
_VoteHookMethod: TypeAlias = Callable[[_PluginT, Player, bool], shinqlx.CancellableEventReturn]
_GameCountdownHookHandler: TypeAlias = Callable[[], shinqlx.CancellableEventReturn]
_GameCountdownHookMethod: TypeAlias = Callable[[_PluginT], shinqlx.CancellableEventReturn]
_GameStartHookHandler: TypeAlias = Callable[[shinqlx.GameStartData], shinqlx.CancellableEventReturn]
_GameStartHookMethod: TypeAlias = Callable[[_PluginT, shinqlx.GameStartData], shinqlx.CancellableEventReturn]
_GameEndHookHandler: TypeAlias = Callable[[shinqlx.GameEndData], shinqlx.CancellableEventReturn]
_GameEndHookMethod: TypeAlias = Callable[[_PluginT, shinqlx.GameEndData], shinqlx.CancellableEventReturn]
_RoundCountdownHookHandler: TypeAlias = Callable[[int], shinqlx.CancellableEventReturn]
_RoundCountdownHookMethod: TypeAlias = Callable[[_PluginT, int], shinqlx.CancellableEventReturn]
_RoundStartHookHandler: TypeAlias = Callable[[int], shinqlx.CancellableEventReturn]
_RoundStartHookMethod: TypeAlias = Callable[[_PluginT, int], shinqlx.CancellableEventReturn]
_RoundEndHookHandler: TypeAlias = Callable[[shinqlx.RoundEndData], shinqlx.CancellableEventReturn]
_RoundEndHookMethod: TypeAlias = Callable[[_PluginT, shinqlx.RoundEndData], shinqlx.CancellableEventReturn]
_TeamSwitchHookHandler: TypeAlias = Callable[[Player, str, str], shinqlx.CancellableEventReturn]
_TeamSwitchHookMethod: TypeAlias = Callable[[_PluginT, Player, str, str], shinqlx.CancellableEventReturn]
_TeamSwitchAttemptHookHandler: TypeAlias = Callable[[Player, str, str], shinqlx.CancellableEventReturn]
_TeamSwitchAttemptHookMethod: TypeAlias = Callable[[_PluginT, Player, str, str], shinqlx.CancellableEventReturn]
_MapHookHandler: TypeAlias = Callable[[str, str], shinqlx.CancellableEventReturn]
_MapHookMethod: TypeAlias = Callable[[_PluginT, str, str], shinqlx.CancellableEventReturn]
_MapChangeAttemptHookHandler: TypeAlias = Callable[[str, str | None], shinqlx.CancellableEventReturn]
_MapChangeAttemptHookMethod: TypeAlias = Callable[[_PluginT, str, str | None], shinqlx.CancellableEventReturn]
_CatalogReadyHookHandler: TypeAlias = Callable[[], shinqlx.CancellableEventReturn]
_CatalogReadyHookMethod: TypeAlias = Callable[[_PluginT], shinqlx.CancellableEventReturn]
_NewGameHookHandler: TypeAlias = Callable[[], shinqlx.CancellableEventReturn]
_NewGameHookMethod: TypeAlias = Callable[[_PluginT], shinqlx.CancellableEventReturn]
_KillHookHandler: TypeAlias = Callable[[Player, Player, shinqlx.KillData], shinqlx.CancellableEventReturn]
_KillHookMethod: TypeAlias = Callable[[_PluginT, Player, Player, shinqlx.KillData], shinqlx.CancellableEventReturn]
_DeathHookHandler: TypeAlias = Callable[[Player, Player | None, shinqlx.DeathData], shinqlx.CancellableEventReturn]
_DeathHookMethod: TypeAlias = Callable[
    [_PluginT, Player, Player | None, shinqlx.DeathData], shinqlx.CancellableEventReturn
]
_DemoFinishedHookHandler: TypeAlias = Callable[[Recording], shinqlx.CancellableEventReturn]
_DemoFinishedHookMethod: TypeAlias = Callable[[_PluginT, Recording], shinqlx.CancellableEventReturn]
_UserinfoHookHandler: TypeAlias = Callable[
    [Player, shinqlx.UserinfoEventInput], shinqlx.UserInfo | shinqlx.CancellableEventReturn
]
_UserinfoHookMethod: TypeAlias = Callable[
    [_PluginT, Player, shinqlx.UserinfoEventInput], shinqlx.UserInfo | shinqlx.CancellableEventReturn
]
_ObjectiveHookHandler: TypeAlias = Callable[[Player, Objective, int], shinqlx.CancellableEventReturn]
_ObjectiveHookMethod: TypeAlias = Callable[[_PluginT, Player, Objective, int], shinqlx.CancellableEventReturn]
_MedalHookHandler: TypeAlias = Callable[[Player, Medal, int], shinqlx.CancellableEventReturn]
_MedalHookMethod: TypeAlias = Callable[[_PluginT, Player, Medal, int], shinqlx.CancellableEventReturn]
_FlagStatusHookHandler: TypeAlias = Callable[[FlagTeam, FlagStatus, Player | None], shinqlx.CancellableEventReturn]
_FlagStatusHookMethod: TypeAlias = Callable[
    [_PluginT, FlagTeam, FlagStatus, Player | None], shinqlx.CancellableEventReturn
]
_WeaponFiredHookHandler: TypeAlias = Callable[[Player, int], shinqlx.CancellableEventReturn]
_WeaponFiredHookMethod: TypeAlias = Callable[[_PluginT, Player, int], shinqlx.CancellableEventReturn]
_CvarChangedHookHandler: TypeAlias = Callable[[str, str, str], shinqlx.CancellableEventReturn]
_CvarChangedHookMethod: TypeAlias = Callable[[_PluginT, str, str, str], shinqlx.CancellableEventReturn]
_ItemPickupHookHandler: TypeAlias = Callable[[Player, int, str], shinqlx.CancellableEventReturn]
_ItemPickupHookMethod: TypeAlias = Callable[[_PluginT, Player, int, str], shinqlx.CancellableEventReturn]
_ItemTouchHookHandler: TypeAlias = Callable[[Player, int, str], shinqlx.CancellableEventReturn]
_ItemTouchHookMethod: TypeAlias = Callable[[_PluginT, Player, int, str], shinqlx.CancellableEventReturn]
_KamikazeUseHookHandler: TypeAlias = Callable[[Player], shinqlx.CancellableEventReturn]
_KamikazeUseHookMethod: TypeAlias = Callable[[_PluginT, Player], shinqlx.CancellableEventReturn]
_KamikazeExplodeHookHandler: TypeAlias = Callable[[Player, bool], shinqlx.CancellableEventReturn]
_KamikazeExplodeHookMethod: TypeAlias = Callable[[_PluginT, Player, bool], shinqlx.CancellableEventReturn]
_DamageHookHandler: TypeAlias = Callable[
    [Player | int | None, Player | int | None, int, int, int], shinqlx.UncancellableEventReturn
]
_DamageHookMethod: TypeAlias = Callable[
    [_PluginT, Player | int | None, Player | int | None, int, int, int], shinqlx.UncancellableEventReturn
]

_CommandHandler: TypeAlias = Callable[[Player, list[str], AbstractChannel], int | None]
_CommandMethod: TypeAlias = Callable[[_PluginT, Player, list[str], AbstractChannel], int | None]
_ParsedCommandMethod: TypeAlias = Callable[Concatenate[_PluginT, Player, list[str], AbstractChannel, ...], int | None]
_GameStateName: TypeAlias = Literal["warmup", "countdown", "in_progress"]

@overload
def hook(
    event: Literal["console_print", Events.CONSOLE_PRINT], priority: SupportsIndex | None = ...
) -> Callable[[_ConsolePrintHookMethod[_PluginT]], _ConsolePrintHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["command", Events.COMMAND], priority: SupportsIndex | None = ...
) -> Callable[[_CommandHookMethod[_PluginT]], _CommandHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["client_command", Events.CLIENT_COMMAND], priority: SupportsIndex | None = ...
) -> Callable[[_ClientCommandHookMethod[_PluginT]], _ClientCommandHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["server_command", Events.SERVER_COMMAND], priority: SupportsIndex | None = ...
) -> Callable[[_ServerCommandHookMethod[_PluginT]], _ServerCommandHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["frame", Events.FRAME], priority: SupportsIndex | None = ...
) -> Callable[[_FrameHookMethod[_PluginT]], _FrameHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["set_configstring", Events.SET_CONFIGSTRING], priority: SupportsIndex | None = ...
) -> Callable[[_SetConfigstringHookMethod[_PluginT]], _SetConfigstringHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["chat", Events.CHAT], priority: SupportsIndex | None = ...
) -> Callable[[_ChatHookMethod[_PluginT]], _ChatHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["unload", Events.UNLOAD], priority: SupportsIndex | None = ...
) -> Callable[[_UnloadHookMethod[_PluginT]], _UnloadHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["player_connect", Events.PLAYER_CONNECT], priority: SupportsIndex | None = ...
) -> Callable[[_PlayerConnectHookMethod[_PluginT]], _PlayerConnectHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["player_loaded", Events.PLAYER_LOADED], priority: SupportsIndex | None = ...
) -> Callable[[_PlayerLoadedHookMethod[_PluginT]], _PlayerLoadedHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["player_disconnect", Events.PLAYER_DISCONNECT], priority: SupportsIndex | None = ...
) -> Callable[[_PlayerDisconnectHookMethod[_PluginT]], _PlayerDisconnectHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["player_spawn", Events.PLAYER_SPAWN], priority: SupportsIndex | None = ...
) -> Callable[[_PlayerSpawnHookMethod[_PluginT]], _PlayerSpawnHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["stats", Events.STATS], priority: SupportsIndex | None = ...
) -> Callable[[_StatsHookMethod[_PluginT]], _StatsHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["vote_called", Events.VOTE_CALLED], priority: SupportsIndex | None = ...
) -> Callable[[_VoteCalledHookMethod[_PluginT]], _VoteCalledHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["vote_started", Events.VOTE_STARTED], priority: SupportsIndex | None = ...
) -> Callable[[_VoteStartedHookMethod[_PluginT]], _VoteStartedHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["vote_ended", Events.VOTE_ENDED], priority: SupportsIndex | None = ...
) -> Callable[[_VoteEndedHookMethod[_PluginT]], _VoteEndedHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["vote", Events.VOTE], priority: SupportsIndex | None = ...
) -> Callable[[_VoteHookMethod[_PluginT]], _VoteHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["game_countdown", Events.GAME_COUNTDOWN], priority: SupportsIndex | None = ...
) -> Callable[[_GameCountdownHookMethod[_PluginT]], _GameCountdownHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["game_start", Events.GAME_START], priority: SupportsIndex | None = ...
) -> Callable[[_GameStartHookMethod[_PluginT]], _GameStartHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["game_end", Events.GAME_END], priority: SupportsIndex | None = ...
) -> Callable[[_GameEndHookMethod[_PluginT]], _GameEndHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["round_countdown", Events.ROUND_COUNTDOWN], priority: SupportsIndex | None = ...
) -> Callable[[_RoundCountdownHookMethod[_PluginT]], _RoundCountdownHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["round_start", Events.ROUND_START], priority: SupportsIndex | None = ...
) -> Callable[[_RoundStartHookMethod[_PluginT]], _RoundStartHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["round_end", Events.ROUND_END], priority: SupportsIndex | None = ...
) -> Callable[[_RoundEndHookMethod[_PluginT]], _RoundEndHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["team_switch", Events.TEAM_SWITCH], priority: SupportsIndex | None = ...
) -> Callable[[_TeamSwitchHookMethod[_PluginT]], _TeamSwitchHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["team_switch_attempt", Events.TEAM_SWITCH_ATTEMPT], priority: SupportsIndex | None = ...
) -> Callable[[_TeamSwitchAttemptHookMethod[_PluginT]], _TeamSwitchAttemptHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["map", Events.MAP], priority: SupportsIndex | None = ...
) -> Callable[[_MapHookMethod[_PluginT]], _MapHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["map_change_attempt", Events.MAP_CHANGE_ATTEMPT], priority: SupportsIndex | None = ...
) -> Callable[[_MapChangeAttemptHookMethod[_PluginT]], _MapChangeAttemptHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["catalog_ready", Events.CATALOG_READY], priority: SupportsIndex | None = ...
) -> Callable[[_CatalogReadyHookMethod[_PluginT]], _CatalogReadyHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["new_game", Events.NEW_GAME], priority: SupportsIndex | None = ...
) -> Callable[[_NewGameHookMethod[_PluginT]], _NewGameHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["kill", Events.KILL], priority: SupportsIndex | None = ...
) -> Callable[[_KillHookMethod[_PluginT]], _KillHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["death", Events.DEATH], priority: SupportsIndex | None = ...
) -> Callable[[_DeathHookMethod[_PluginT]], _DeathHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["demo_finished", Events.DEMO_FINISHED], priority: SupportsIndex | None = ...
) -> Callable[[_DemoFinishedHookMethod[_PluginT]], _DemoFinishedHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["userinfo", Events.USERINFO], priority: SupportsIndex | None = ...
) -> Callable[[_UserinfoHookMethod[_PluginT]], _UserinfoHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["objective", Events.OBJECTIVE], priority: SupportsIndex | None = ...
) -> Callable[[_ObjectiveHookMethod[_PluginT]], _ObjectiveHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["medal", Events.MEDAL], priority: SupportsIndex | None = ...
) -> Callable[[_MedalHookMethod[_PluginT]], _MedalHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["flag_status", Events.FLAG_STATUS], priority: SupportsIndex | None = ...
) -> Callable[[_FlagStatusHookMethod[_PluginT]], _FlagStatusHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["weapon_fired", Events.WEAPON_FIRED], priority: SupportsIndex | None = ...
) -> Callable[[_WeaponFiredHookMethod[_PluginT]], _WeaponFiredHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["cvar_changed", Events.CVAR_CHANGED], priority: SupportsIndex | None = ...
) -> Callable[[_CvarChangedHookMethod[_PluginT]], _CvarChangedHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["item_pickup", Events.ITEM_PICKUP], priority: SupportsIndex | None = ...
) -> Callable[[_ItemPickupHookMethod[_PluginT]], _ItemPickupHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["item_touch", Events.ITEM_TOUCH], priority: SupportsIndex | None = ...
) -> Callable[[_ItemTouchHookMethod[_PluginT]], _ItemTouchHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["kamikaze_use", Events.KAMIKAZE_USE], priority: SupportsIndex | None = ...
) -> Callable[[_KamikazeUseHookMethod[_PluginT]], _KamikazeUseHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["kamikaze_explode", Events.KAMIKAZE_EXPLODE], priority: SupportsIndex | None = ...
) -> Callable[[_KamikazeExplodeHookMethod[_PluginT]], _KamikazeExplodeHookMethod[_PluginT]]: ...
@overload
def hook(
    event: Literal["damage", Events.DAMAGE], priority: SupportsIndex | None = ...
) -> Callable[[_DamageHookMethod[_PluginT]], _DamageHookMethod[_PluginT]]:
    """
    .. shinqlx-only::

    Hooks the decorated method to an event.

    A method can be decorated multiple times to hook it to several events.

    :param str | Events event: The name of the event to hook the method to.
    :param int | Priorities priority: The priority of the hook. (default: ``PRI_NORMAL``)
    """

@final
class Cvar(Generic[_CvarT]):
    """
    .. shinqlx-only::

    Declares a cvar of the plugin as a read-only attribute of the plugin class.

    When the plugin is loaded, the cvar is created with the default value before the plugin is instantiated, so the
    constructor can already read it. A cvar that exists already, e.g. from the command line or the server
    configuration, keeps its value, exactly like :meth:`~shinqlx.Plugin.set_cvar_once`. The attribute returns the
    *current* value of the cvar on every access, so changes by an admin are seen. Type checkers know the type of the
    attribute: the type of the default, or the given ``type``.

    .. code-block:: python

       class announcer(shinqlx.Plugin):
           text = shinqlx.Cvar("qlx_announcerText", "Have fun!", flags=shinqlx.CvarFlags.ARCHIVE)
           repeat = shinqlx.Cvar("qlx_announcerRepeat", 3, minimum=1, maximum=10)

           def __init__(self):
               super().__init__()
               self.add_hook(shinqlx.Events.GAME_COUNTDOWN, self.announce)

           def announce(self):
               for _ in range(self.repeat):  # an int for mypy and ty
                   self.msg(self.text)  # a str

    :param str name: The name of the cvar.
    :param default: The value to create the cvar with. Without a default, the cvar is not created, which is useful to
       read a cvar of the server or of another plugin. A :class:`bool` is written as ``1`` or ``0``, lists, tuples and
       sets as comma separated values, everything else with :class:`str`.
    :param type | None type: The type the attribute returns: ``str``, ``int``, ``float``, ``bool``, ``list``,
       ``set`` or ``tuple``, as for :meth:`~shinqlx.Plugin.get_cvar`. Defaults to the type of the default value, or
       ``str``. Type checkers resolve ``list`` to ``list[str]``, ``set`` to ``set[str]`` and ``tuple`` to
       ``tuple[str, ...]``.
    :param int | CvarFlags flags: The flags to create the cvar with. (default: ``0``)
    :param minimum: The lower limit of the value. Needs ``maximum`` as well and creates the cvar like
       :meth:`~shinqlx.Plugin.set_cvar_limit_once`.
    :param maximum: The upper limit of the value. Needs ``minimum`` as well.
    :raises ValueError: if the name is empty, only one of ``minimum`` and ``maximum`` is given or the ``type`` is not
       one of the types above.

    The attribute is read-only: an assignment is reported by the type checker and raises an :class:`AttributeError`.
    Subclasses of a plugin inherit its declarations. A cvar cannot be removed from the engine, so it stays when the
    plugin is unloaded.
    """

    @overload
    def __new__(
        cls: builtins.type[Cvar[str]],
        name: str,
        default: str | None = ...,
        *,
        type: None = ...,
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[str]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[bool]],
        name: str,
        default: bool,
        *,
        type: None = ...,
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[bool]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[int]],
        name: str,
        default: int,
        *,
        type: None = ...,
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[int]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[float]],
        name: str,
        default: float,
        *,
        type: None = ...,
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[float]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[str]],
        name: str,
        default: object = ...,
        *,
        type: builtins.type[str],
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[str]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[int]],
        name: str,
        default: object = ...,
        *,
        type: builtins.type[int],
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[int]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[float]],
        name: str,
        default: object = ...,
        *,
        type: builtins.type[float],
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[float]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[bool]],
        name: str,
        default: object = ...,
        *,
        type: builtins.type[bool],
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[bool]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[list[str]]],
        name: str,
        default: object = ...,
        *,
        type: builtins.type[list[Any]],
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[list[str]]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[set[str]]],
        name: str,
        default: object = ...,
        *,
        type: builtins.type[set[Any]],
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[set[str]]: ...
    @overload
    def __new__(
        cls: builtins.type[Cvar[tuple[str, ...]]],
        name: str,
        default: object = ...,
        *,
        type: builtins.type[tuple[Any, ...]],
        flags: SupportsIndex = ...,
        minimum: float | None = ...,
        maximum: float | None = ...,
    ) -> Cvar[tuple[str, ...]]: ...
    @overload
    def __get__(self, instance: None, owner: builtins.type[object] | None = ..., /) -> Cvar[_CvarT]: ...
    @overload
    def __get__(self, instance: object, owner: builtins.type[object] | None = ..., /) -> _CvarT: ...
    def __set__(self, instance: object, value: Never, /) -> None: ...

@overload
def command(
    name: str | Iterable[str],
    *,
    permission: SupportsIndex = ...,
    channels: Iterable[AbstractChannel] | None = ...,
    exclude_channels: Iterable[AbstractChannel] | None = ...,
    priority: SupportsIndex = ...,
    client_cmd_pass: bool = ...,
    client_cmd_perm: SupportsIndex = ...,
    prefix: bool = ...,
    usage: str = ...,
) -> Callable[[_CommandMethod[_PluginT]], _CommandMethod[_PluginT]]: ...
@overload
def command(
    name: str | Iterable[str],
    *,
    args: Sequence[builtins.type[int | float | str | Player]],
    min_args: SupportsIndex = ...,
    permission: SupportsIndex = ...,
    channels: Iterable[AbstractChannel] | None = ...,
    exclude_channels: Iterable[AbstractChannel] | None = ...,
    priority: SupportsIndex = ...,
    client_cmd_pass: bool = ...,
    client_cmd_perm: SupportsIndex = ...,
    prefix: bool = ...,
    usage: str = ...,
) -> Callable[[_ParsedCommandMethod[_PluginT]], _ParsedCommandMethod[_PluginT]]:
    """
    .. shinqlx-only::

    Makes the decorated method a command.

    A method can be decorated multiple times.

    :param str | Iterable[str] name: The name or names of the command.
    :param options: The remaining arguments of :meth:`~shinqlx.Plugin.add_command`, i.e. ``permission``,
       ``channels``, ``exclude_channels``, ``priority``, ``client_cmd_pass``, ``client_cmd_perm``, ``prefix`` and
       ``usage``, and ``args`` and ``min_args`` below.

    The decorated method has the same prototype as the ``handler`` of :meth:`~shinqlx.Plugin.add_command`, unless
    ``args`` is given.

    :param args: The types of the arguments of the command, a sequence of ``int``, ``float``, ``str`` and
       :class:`~shinqlx.Player`. The words of the message after the command name are converted to these types, and the
       method is called with the converted values after ``channel``, so ``msg`` stays the whole message as before.
    :param int min_args: The number of arguments that have to be given, without the command name. Defaults to all of
       ``args``. The method needs defaults for the other parameters.

    The conversion follows these rules:

    - ``int`` and ``float`` accept what Python's ``int()`` and ``float()`` accept for plain numbers. ``float``
      rejects ``nan`` and ``inf``. A ``str`` is the word itself, and a :class:`~shinqlx.Player` is found by name or id
      like with :meth:`~shinqlx.Plugin.player`.
    - If there are fewer words than ``min_args``, a word cannot be converted or no player is found, the method is not
      called and the command returns :attr:`~shinqlx.ReturnCodes.USAGE`, so the player gets the ``usage`` as reply.
    - Words beyond ``args`` are ignored. They are still part of ``msg``.
    - The ``usage`` is the text after the command name, like ``"<n> [name]"``. If it is not given, it is made from the
      names of the parameters of the method: ``<n>`` for each required argument and ``[name]`` for each optional one.
    - Misuse is reported when the decorator is applied. A :class:`TypeError` is raised for ``min_args`` without
      ``args``, for a string as ``args`` and for a method that cannot take that many parameters, a
      :class:`ValueError` for a type that is none of the four and for a ``min_args`` larger than the number of
      ``args``.
    """

def requires_db(plugin_class: type[_PluginT]) -> type[_PluginT]:
    """
    .. shinqlx-only::

    Marks the decorated plugin class as one that cannot work without a database.

    Loading such a plugin on a server without a database driver fails with a :exc:`~shinqlx.PluginLoadError` that names
    the plugin, instead of the plugin failing later on its first use of :attr:`~shinqlx.Plugin.db`.

    :param plugin_class: The plugin class to mark.
    :return: The same plugin class.
    :raises TypeError: if it is not applied to a class.
    """

def game(
    state: GameStates | _GameStateName | Iterable[GameStates | _GameStateName] | None = ...,
    message: str | None = ...,
) -> Callable[[_HandlerT], _HandlerT]:
    """
    .. shinqlx-only::

    Runs the decorated method only while a game is running, and with ``state`` only in that state of the game.

    Otherwise the call is skipped and returns ``None``, so a skipped hook never stops the event for other plugins. It
    can be combined with :func:`~shinqlx.hook` and :func:`~shinqlx.command` in any order, and it works the same for a
    method that the plugin registers itself with :meth:`~shinqlx.Plugin.add_hook` or
    :meth:`~shinqlx.Plugin.add_command`, or that it calls directly. It can be applied once per method. If a command
    also has ``args``, the game is checked before the arguments are parsed.

    :param state: A :class:`~shinqlx.GameStates` member, one of the strings ``"warmup"``, ``"countdown"`` and
       ``"in_progress"``, or a list, tuple or set of them. Without a state, any running game is enough. An unknown
       string raises a :class:`ValueError` when the decorator is applied.
    :param str message: The reply of a skipped command, sent to the channel the command came from. Only commands get
       it, which are recognized by being called with the message as a list. Skipped hooks and methods that are called
       in another way never reply. Without a message, a skipped command stays silent.

    The name and the documentation of the method are kept.
    """

@disjoint_base
class Plugin:
    """The base plugin class.

    Every plugin must inherit this or a subclass of this. It does not support any database by itself, but it has a
    *database* static variable that must be a subclass of the abstract class
    :class:`~shinqlx.database.AbstractDatabase`. This abstract class requires a few methods that deal with
    permissions. This will make sure that simple plugins that only care about permissions can work on any database.
    Abstraction beyond that is hard, so any use of the database past that point will be uncharted territory, meaning
    the plugin will likely be database-specific unless you abstract it yourself.

    Permissions for commands can be overridden in the config. If you have a plugin called ``my_plugin`` with a command
    ``my_command``, you could override its permission requirement by adding ``perm_my_command: 3`` under a
    ``[my_plugin]`` header. This allows users to set custom permissions without having to edit the scripts.

    .. warning::
       I/O is the bane of single-threaded applications. You do **not** want blocking operations in code called by
       commands or events. That could make players lag. Helper decorators like :func:`~shinqlx.thread` can be useful.

    .. _plugin_threads:

    .. note::
       **Threads, deferred calls and unloading**

       * Hooks and commands run on the game thread, in the frame in which the event happens.
       * :func:`~shinqlx.thread` runs the function in a daemon thread. A function that is called from a thread that
         :func:`~shinqlx.thread` has started runs in this thread and does not start another one.
       * :func:`~shinqlx.next_frame`, :func:`~shinqlx.delay` and :func:`~shinqlx.later` queue the call. It runs on the
         game thread in the next frame, or when the delay is over.
       * Unloading a plugin first dispatches the ``unload`` event, then removes the hooks and the commands of the
         plugin and finally removes it from :attr:`~.Plugin.plugins`. It does **not** cancel calls that are queued by
         :func:`~shinqlx.next_frame`, :func:`~shinqlx.delay` or :func:`~shinqlx.later` and it does not stop a running
         thread. Both keep the plugin instance alive and still run after the unload, also on a reload. Stop them in a
         handler of the ``unload`` event, for example with a flag that they check.
    """

    _loaded_plugins: ClassVar[dict[str, Plugin]] = ...
    database: ClassVar[type[Redis] | None] = ...
    """The database driver class the plugin should use."""

    @classmethod
    @overload
    def get_cvar(cls, name: str, return_type: type[str] = ...) -> str | None: ...
    @classmethod
    @overload
    def get_cvar(cls, name: str, return_type: type[bool]) -> bool | None: ...
    @classmethod
    @overload
    def get_cvar(cls, name: str, return_type: type[int]) -> int | None: ...
    @classmethod
    @overload
    def get_cvar(cls, name: str, return_type: type[float]) -> float | None: ...
    @classmethod
    @overload
    def get_cvar(cls, name: str, return_type: type[list]) -> list[str] | None: ...
    @classmethod
    @overload
    def get_cvar(cls, name: str, return_type: type[set]) -> set[str] | None: ...
    @classmethod
    @overload
    def get_cvar(cls, name: str, return_type: type[tuple]) -> tuple[str, ...] | None:
        """Retrieve a cvar from the server and convert it to the ``return_type``.

        For ``list``, ``set`` and ``tuple`` the original cvar is split along commas and the whitespace around each item
        is removed. A missing, empty or whitespace-only cvar gives an empty collection.

        :param str name: The name of the cvar.
        :param type return_type: The type to convert to: :class:`str`, :class:`bool`, :class:`int`, :class:`float`,
            :class:`list`, :class:`set` or :class:`tuple`. (default: ``str``)
        :return: the converted cvar string.
        :raises ValueError: if ``return_type`` is none of these types.
        """

    @classmethod
    def set_cvar(
        cls,
        name: str,
        value: str | bool | float | list | set | tuple,
        flags: SupportsIndex = ...,
    ) -> bool:
        """Sets a cvar.

        If the cvar exists, it will be set as if set from the console, otherwise it is created.

        .. seealso::
           :ref:`cvar_flags` for an explanation of the different flag values.

        :param str name: The name of the cvar.
        :param value: The value to set the cvar to. Type can be anything that supports __str__().
        :param int | CvarFlags flags: The flags to set if, and only if, the cvar does not exist and has to be created.
            (default: ``0``)
        :return: ``True`` if a new cvar was created, ``False`` if an existing cvar was overwritten.
        """

    @classmethod
    def set_cvar_limit(
        cls,
        name: str,
        value: float,
        minimum: float,
        maximum: float,
        flags: SupportsIndex = ...,
    ) -> bool:
        """Sets a cvar with upper and lower limits.

        If the cvar exists, it will be set as if set from the console, otherwise it is created.

        .. seealso::
           :ref:`cvar_flags` for an explanation of the different flag values.

        :param str name: The name of the cvar.
        :param int | float value: The value to set the cvar to.
        :param int | float minimum: The minimum value of the cvar.
        :param int | float maximum: The maximum value of the cvar.
        :param int | CvarFlags flags: The flags to set if, and only if, the cvar does not exist and has to be created.
            (default: ``0``)
        """

    @classmethod
    def set_cvar_once(
        cls,
        name: str,
        value: str | bool | float | list | set | tuple,
        flags: SupportsIndex = ...,
    ) -> bool:
        """Sets a cvar unless it exists already.

        .. seealso::
           :ref:`cvar_flags` for an explanation of the different flag values.

        :param str name: The name of the cvar.
        :param value: The value to set the cvar to. Type can be anything that supports ``__str__()``.
        :param int | CvarFlags flags: The flags to set if, and only if, the cvar does not exist and has to be created.
            (default: ``0``)
        :return: ``True`` if a new cvar was created, ``False`` if the cvar existed already.
        """

    @classmethod
    def set_cvar_limit_once(
        cls,
        name: str,
        value: float,
        minimum: float,
        maximum: float,
        flags: SupportsIndex = ...,
    ) -> bool:
        """Sets a cvar with upper and lower limits unless it exists already.

        .. seealso::
           :ref:`cvar_flags` for an explanation of the different flag values.

        :param str name: The name of the cvar.
        :param int | float value: The value to set the cvar to.
        :param int | float minimum: The minimum value of the cvar.
        :param int | float maximum: The maximum value of the cvar.
        :param int | CvarFlags flags: The flags to set if, and only if, the cvar does not exist and has to be created.
            (default: ``0``)
        :return: ``True`` if a new cvar was created, ``False`` if the cvar existed already.
        """

    @classmethod
    def players(cls) -> list[Player]:
        """Get a list of all the players on the server.

        :return: a list of all players
        """

    @classmethod
    def player(cls, name: str | int | Player, player_list: Iterable[Player] | None = ...) -> Player | None:
        """Get a Player instance from the name, client ID, or Steam ID.

        Assumes [0, 64) to be a client ID and [64, inf) to be a Steam ID.

        :param str | int | Player name: The name, client ID, or Steam ID used to gather the player.
        :param Iterable[Player] | None player_list: the list of players to search for. If ``None``,
            :meth:`~.Plugin.players` is used. (default: ``None``)
        :return: The found player or ``None`` if none can be found.
        """

    @classmethod
    def msg(cls, msg: str, chat_channel: str = ..., **kwargs: Unpack[ReplyKwargs]) -> None:
        """Send a message to the chat, or any other channel.

        :param str msg: The message to send.
        :param str chat_channel: The channel to send the message to. Valid string values are ``"chat"``,
            ``"red_team_chat"``, ``"blue_team_chat"``, ``"console"``. (default: ``"chat"``)
        :raises ValueError: if the provided channel is not supported.
        """

    @classmethod
    def console(cls, text: str) -> None:
        """Prints text in the console.

        :param str text: The text to print in the console.
        """

    @classmethod
    def clean_text(cls, text: str) -> str:
        """Removes color tags from text.

        :param str text: The text that should be cleaned from color codes.
        :return: The cleaned text.
        """

    @classmethod
    def colored_name(cls, name: str | Player, player_list: Iterable[Player] | None = ...) -> str | None:
        """Get the colored name of a decolored name if the player can be found.

        :param str | Player name: The name of the player to search.
        :param Iterable[Player] | None player_list: the list of players to search for. If ``None``,
            :meth:`~.Plugin.players` is used. (default: ``None``)
        :return: The colored name of the first found player in ``player_list`` or ``None`` if no matching player
            could be found.
        """

    @classmethod
    def client_id(cls, name: str | int | Player, player_list: Iterable[Player] | None = ...) -> int | None:
        """Get a player's client id from the name, client ID, Player instance, or Steam ID.

        Assumes [0, 64) to be a client ID and [64, inf) to be a Steam ID.

        :param str | int | Player name: The name, client ID, or Player of the player to search.
        :param Iterable[Player] | None player_list: the list of players to search for. If ``None``,
            :meth:`~.Plugin.players` is used. (default: ``None``)
        :return: The client_id of the first found player in ``player_list`` or ``None`` if no matching player could
            be found.
        """

    @classmethod
    def find_player(cls, name: str, player_list: Iterable[Player] | None = ...) -> list[Player]:
        """Find a player based on part of a player's name.

        :param str name: Name or part of the name of the players to search.
        :param Iterable[Player] | None player_list: the list of players to search for. If ``None``,
            :meth:`~.Plugin.players` is used. (default: ``None``)
        :return: The list of matching players found in ``player_list``.
        """

    @classmethod
    def find_players(cls, *tokens: str, player_list: Iterable[Player] | None = ...) -> list[Player]:
        """
        .. shinqlx-only::

        Find the players that any of the tokens names, without a player twice.

        A token is a client ID (also ``id:5``), a Steam ID or part of a name, ignoring case and color codes. A name
        that several players have names all of them; a token that names nobody is ignored.

        :param str tokens: Client IDs, Steam IDs or names or parts of names.
        :param Iterable[Player] | None player_list: the list of players to search in. If ``None``,
            :meth:`~.Plugin.players` is used. (default: ``None``)
        :return: The matching players in the order in which the tokens found them.
        """

    @classmethod
    def find_by_name_or_id(
        cls,
        player: Player | None,
        target: str,
        player_list: Iterable[Player] | None = ...,
    ) -> Player | None:
        """
        .. shinqlx-only::

        Find exactly one player by client ID, Steam ID or name, for commands that should accept any of them.

        A client ID of a connected player always wins, and may also be written as ``id:5`` or ``id=5``. The Steam ID of
        a connected player names that player. Everything else is matched against part of the names of the players,
        ignoring case and color codes.

        If there is no matching player, or more than one, the calling ``player`` is told so, listing the candidates when
        there are several.

        :param Player | None player: The player that issued the command and who is told about problems. ``None`` to
            tell nobody.
        :param str target: Client ID, ``id:<client ID>``, Steam ID or name or part of the name of the player.
        :param Iterable[Player] | None player_list: the list of players to search in. If ``None``,
            :meth:`~.Plugin.players` is used. (default: ``None``)
        :return: The found player, or ``None`` if there was not exactly one matching player.
        """

    @classmethod
    def teams(cls, player_list: Iterable[Player] | None = ...) -> Mapping[str, list[Player]]:
        """Get a dictionary with the teams as keys and players as values.

        :param Iterable[Player] | None player_list: the list of players to search for. If ``None``,
            :meth:`~.Plugin.players` is used. (default: ``None``)
        :return: a dictionary mapping teams ``"red"``, ``"blue"``, ``"free"``, ``"spectator"`` to players.
        """

    @classmethod
    def center_print(cls, msg: str, recipient: str | int | Player | None = ...) -> None:
        """Center print the provided ``msg`` to all players or the provided ``recipient``.

        :param str msg: The message to center print.
        :param str | int | Player | None recipient: The recipient of the center print. Center prints to all players if
            ``None``. (default: ``None``)
        """

    @classmethod
    def tell(cls, msg: str, recipient: str | int | Player, **kwargs: Unpack[ReplyKwargs]) -> None:
        """Send a private message (tell) to someone.

        :param str msg: The message to be sent.
        :param str | int | Player recipient: The player that should receive the message.
        """

    @classmethod
    def is_vote_active(cls) -> bool:
        """Determines whether a vote is currently active on the server.

        :return: Whether a vote is currently active.
        """

    @classmethod
    def current_vote_count(cls) -> tuple[int, int] | None:
        """Retrieve the current vote count.

        The resulting tuple will contain ``(yes_votes, no_votes)``, or ``None`` if no vote is currently active.

        :return: The current vote count or ``None`` if no vote is active.
        """

    @classmethod
    def callvote(cls, vote: str, display: str, time: int = ...) -> bool:
        """Starts a new vote if none is active at the moment.

        :param str vote: The vote to execute.
        :param str display: How the vote is displayed for all players.
        :param int time: The vote time. (default: ``30``)
        :return: ``True`` if a new vote was started, ``False`` if a vote is currently running.
        """

    @classmethod
    def force_vote(cls, pass_it: bool) -> bool:
        """Forces a vote to pass or fail.

        :param bool pass_it: Whether to force a pass (``True``) or fail (``False``) for the current vote.
        :return: ``False`` if no vote is currently running, ``True`` if forcing the vote succeeded.
        :raises ValueError: if ``pass_it`` is neither ``True`` nor ``False``.
        """

    @classmethod
    def teamsize(cls, size: int) -> None:
        """Changes the team size to the given value.

        :param int size: the new teamsize to set.
        """

    @classmethod
    def kick(cls, player: str | int | Player, reason: str = ...) -> None:
        """Kicks the given player with the given reason.

        :param str | int | Player player: the player to kick.
        :param str reason: the reason to kick the player for. (default: ``""``)
        :raises ValueError: if the player can not be identified.
        """

    @classmethod
    def shuffle(cls) -> None:
        """Shuffle the players."""

    @classmethod
    def change_map(cls, new_map: str, factory: str | None = ...) -> None:
        """Change the current map.

        .. seealso::
           :data:`~shinqlx.GAMETYPES_SHORT` for the default quake live factory values.

        :param str new_map: The short name of the map to change to.
        :param str | None factory: The game factory to change to. If ``None`` use the same factory as the current map.
            (default: ``None``)
        """

    @classmethod
    def switch(cls, player: str | int | Player, other_player: str | int | Player) -> None:
        """Switch ``player`` with ``other_player`` on the respective teams.

        :param str | int | Player player: the first player to switch.
        :param str | int | Player other_player: the second player to switch.
        :raises ValueError: if either player is invalid or both players are on the same team.
        """

    @classmethod
    def play_sound(cls, sound_path: str, player: str | int | Player | None = ...) -> bool:
        """Play a sound to one player or all players.

        :param str sound_path: the path to the sound that shall be played.
        :param str | int | Player | None player: the player to play the sound to. If ``None``, the sound is played
            for all players. (default: ``None``)
        :return: ``False`` if ``sound_path`` starts with ``"music/"``, ``True`` otherwise.
        """

    @classmethod
    def play_music(cls, music_path: str, player: str | int | Player | None = ...) -> bool:
        """Play a music to one player or all players.

        :param str music_path: the path to the music file that shall be played.
        :param str | int | Player | None player: the player to play the music to. If ``None``, the music is played
            for all players. (default: ``None``)
        :return: ``False`` if ``music_path`` starts with ``"sound/"``, ``True`` otherwise.
        """

    @classmethod
    def stop_sound(cls, player: str | int | Player | None = ...) -> None:
        """Stop sounds playing for one or all players.

        :param str | int | Player | None player: the player to stop playing sounds to. If ``None``, sound playback is
            stopped for all players. (default: ``None``)
        """

    @classmethod
    def stop_music(cls, player: str | int | Player | None = ...) -> None:
        """Stop music playing for one or all players.

        :param str | int | Player | None player: the player to stop playing music to. If ``None``, music playback is
            stopped for all players. (default: ``None``)
        """

    @classmethod
    def slap(cls, player: str | int | Player, damage: int = ...) -> None:
        """Slap a player and deal the provided amount of damage.

        :param str | int | Player player: The player to slap.
        :param int damage: The amount of damage to deal to the player when slapping. (default: ``0``)
        :raises ValueError: if an invalid player is provided.
        """

    @classmethod
    def slay(cls, player: str | int | Player) -> None:
        """Slay (kill) a player instantly.

        :param str | int | Player player: The player to slay.
        :raises ValueError: if an invalid player is provided.
        """

    @classmethod
    def timeout(cls) -> None:
        """Time-out the game."""

    @classmethod
    def timein(cls) -> None:
        """Time-in a game that was :meth:`~.Plugin.timeout` ed."""

    @classmethod
    def allready(cls) -> None:
        """Set all players to ready-up."""

    @classmethod
    def pause(cls) -> None:
        """Pause the current game."""

    @classmethod
    def unpause(cls) -> None:
        """Unpause a :meth:`~.Plugin.pause` ed game."""

    @classmethod
    def lock(cls, team: str | Teams | None = ...) -> None:
        """Lock all teams or just the given team.

        :param str | Teams | None team: The team to lock. If ``None``, all teams will be locked. (default: ``None``)
        """

    @classmethod
    def unlock(cls, team: str | Teams | None = ...) -> None:
        """Unlock all teams or just the given team.

        :param str | Teams | None team: The team to unlock. If ``None``, all teams will be unlocked.
            (default: ``None``)
        """

    @classmethod
    def put(cls, player: str | int | Player, team: str | Teams) -> None:
        """Put a player on a specific team.

        :param str | int | Player player: The player to move.
        :param str | Teams team: The team the player should be put onto.
        """

    @classmethod
    def mute(cls, player: str | int | Player) -> None:
        """Mute the given player.

        Chat events will still be triggered, but chat messages will be blocked by the quake live engine.

        :param str | int | Player player: The player to mute.
        """

    @classmethod
    def unmute(cls, player: str | int | Player) -> None:
        """Unmute a :meth:`~.Plugin.mute` ed player.

        :param str | int | Player player: The player to unmute.
        """

    @classmethod
    def tempban(cls, player: str | int | Player) -> None:
        """Temporarily ban a player from the server.

        Upon map change, the player will be allowed to connect again.

        :param str | int | Player player: The player to temporarily ban.
        """

    @classmethod
    def ban(cls, player: str | int | Player) -> None:
        """Ban a player (permanently) from the server.

        :param str | int | Player player: The player to ban.
        """

    @classmethod
    def unban(cls, player: str | int | Player) -> None:
        """Unban a player from the server that was :meth:`~.Plugin.ban` ed before.

        :param str | int | Player player: The player to unban.
        """

    @classmethod
    def opsay(cls, msg: str) -> None:
        """Send a message as an operator of the server.

        :param str msg: The message to deliver.
        """

    @classmethod
    def addadmin(cls, player: str | int | Player) -> None:
        """Grant the given player admin permissions.

        :param str | int | Player player: The player to promote to an admin.
        """

    @classmethod
    def addmod(cls, player: str | int | Player) -> None:
        """Grant the given player moderation permissions.

        :param str | int | Player player: The player to promote to a moderator.
        """

    @classmethod
    def demote(cls, player: str | int | Player) -> None:
        """Demote a player, i.e. stripping away all their permissions.

        :param str | int | Player player: The player to demote.
        """

    @classmethod
    def abort(cls) -> None:
        """Abort the current game, setting it back to warm-up."""

    @classmethod
    def addscore(cls, player: str | int | Player, score: int) -> None:
        """Add the given score to the given player.

        :param str | int | Player player: The player to add score points to.
        :param int score: The amount of score points to add to the player. Can be negative.
        """

    @classmethod
    def addteamscore(cls, team: str | Teams, score: int) -> None:
        """Add the given score to the given team.

        :param str | Teams team: The team to add score points to.
        :param int score: The amount of score points to add to the team. Can be negative.
        """

    @classmethod
    def setmatchtime(cls, time: int) -> None:
        """Set the match time to the one provided.

        :param int time: The new match time.
        """

    _hooks: list[tuple[str, Callable, int]]
    _commands: list[Command]
    _db_instance: Redis | None

    def __init__(self) -> None: ...
    @property
    def db(self) -> Redis | None:
        """Read-only accessor for the database instance."""

    def require_db(self) -> Redis:
        """
        .. shinqlx-only::

        The database instance, for plugins that cannot work without one. Unlike :attr:`db`, the type checker knows
        that it is not ``None``.

        :raises RuntimeError: if the server has no database driver.
        """

    @property
    def name(self) -> str:
        """The name of this plugin.

        **Read-only**.
        """

    @property
    def plugins(self) -> Mapping[str, Plugin]:
        """A dictionary of all currently loaded plugins, with the plugin names as keys and the instances as values.

        **Read-only**.
        """

    @property
    def hooks(self) -> Iterable[tuple[str, Callable, int]]:
        """The list of all the hooks this plugin has via :meth:`~.Plugin.add_hook`.

        **Read-only**.
        """

    @property
    def commands(self) -> Iterable[Command]:
        """The list of all the commands this plugin has registered via :meth:`~.Plugin.add_command`.

        **Read-only**.
        """

    @property
    def game(self) -> Game | None:
        """The current Game instance.

        Might be ``None`` between matches. **Read-only**.
        """

    @property
    def logger(self) -> Logger:
        """An instance of :class:`logging.Logger` that is initialized for this plugin.

        **Read-only**.
        """

    @overload
    def add_hook(
        self,
        event: Literal["console_print", Events.CONSOLE_PRINT],
        handler: _ConsolePrintHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["command", Events.COMMAND],
        handler: _CommandHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["client_command", Events.CLIENT_COMMAND],
        handler: _ClientCommandHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["server_command", Events.SERVER_COMMAND],
        handler: _ServerCommandHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["frame", Events.FRAME],
        handler: _FrameHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["set_configstring", Events.SET_CONFIGSTRING],
        handler: _SetConfigstringHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["chat", Events.CHAT],
        handler: _ChatHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["unload", Events.UNLOAD],
        handler: _UnloadHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["player_connect", Events.PLAYER_CONNECT],
        handler: _PlayerConnectHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["player_loaded", Events.PLAYER_LOADED],
        handler: _PlayerLoadedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["player_disconnect", Events.PLAYER_DISCONNECT],
        handler: _PlayerDisconnectHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["player_spawn", Events.PLAYER_SPAWN],
        handler: _PlayerSpawnHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["stats", Events.STATS],
        handler: _StatsHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["vote_called", Events.VOTE_CALLED],
        handler: _VoteCalledHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["vote_started", Events.VOTE_STARTED],
        handler: _VoteStartedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["vote_ended", Events.VOTE_ENDED],
        handler: _VoteEndedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["vote", Events.VOTE],
        handler: _VoteHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["game_countdown", Events.GAME_COUNTDOWN],
        handler: _GameCountdownHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["game_start", Events.GAME_START],
        handler: _GameStartHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["game_end", Events.GAME_END],
        handler: _GameEndHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["round_countdown", Events.ROUND_COUNTDOWN],
        handler: _RoundCountdownHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["round_start", Events.ROUND_START],
        handler: _RoundStartHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["round_end", Events.ROUND_END],
        handler: _RoundEndHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["team_switch", Events.TEAM_SWITCH],
        handler: _TeamSwitchHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["team_switch_attempt", Events.TEAM_SWITCH_ATTEMPT],
        handler: _TeamSwitchAttemptHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["map", Events.MAP],
        handler: _MapHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["map_change_attempt", Events.MAP_CHANGE_ATTEMPT],
        handler: _MapChangeAttemptHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["catalog_ready", Events.CATALOG_READY],
        handler: _CatalogReadyHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["new_game", Events.NEW_GAME],
        handler: _NewGameHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["kill", Events.KILL],
        handler: _KillHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["death", Events.DEATH],
        handler: _DeathHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["demo_finished", Events.DEMO_FINISHED],
        handler: _DemoFinishedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["userinfo", Events.USERINFO],
        handler: _UserinfoHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["objective", Events.OBJECTIVE],
        handler: _ObjectiveHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["medal", Events.MEDAL],
        handler: _MedalHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["flag_status", Events.FLAG_STATUS],
        handler: _FlagStatusHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["weapon_fired", Events.WEAPON_FIRED],
        handler: _WeaponFiredHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["cvar_changed", Events.CVAR_CHANGED],
        handler: _CvarChangedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["item_pickup", Events.ITEM_PICKUP],
        handler: _ItemPickupHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["item_touch", Events.ITEM_TOUCH],
        handler: _ItemTouchHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["kamikaze_use", Events.KAMIKAZE_USE],
        handler: _KamikazeUseHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["kamikaze_explode", Events.KAMIKAZE_EXPLODE],
        handler: _KamikazeExplodeHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def add_hook(
        self,
        event: Literal["damage", Events.DAMAGE],
        handler: _DamageHookHandler,
        priority: SupportsIndex = ...,
    ) -> None:
        """Add a hook for this plugin.

        The supported events with their respective prototype handlers are listed under :ref:`event_hooks`.

        :param str | Events event: The event to hook the ``handler`` up for. A member of :class:`~shinqlx.Events` and
            its string are interchangeable.
        :param Callable handler: The handler for the ``event`` of this hook.
        :param int | Priorities priority: The priority for this hook, valid values:
            :const:`PRI_LOWEST <shinqlx.PRI_LOWEST>`, :const:`PRI_LOW <shinqlx.PRI_LOW>`,
            :const:`PRI_NORMAL <shinqlx.PRI_NORMAL>`,
            :const:`PRI_HIGH <shinqlx.PRI_HIGH>`,
            :const:`PRI_HIGHEST <shinqlx.PRI_HIGHEST>` (default: ``PRI_NORMAL``)
        """

    @overload
    def remove_hook(
        self,
        event: Literal["console_print", Events.CONSOLE_PRINT],
        handler: _ConsolePrintHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["command", Events.COMMAND],
        handler: _CommandHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["client_command", Events.CLIENT_COMMAND],
        handler: _ClientCommandHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["server_command", Events.SERVER_COMMAND],
        handler: _ServerCommandHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["frame", Events.FRAME],
        handler: _FrameHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["set_configstring", Events.SET_CONFIGSTRING],
        handler: _SetConfigstringHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["chat", Events.CHAT],
        handler: _ChatHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["unload", Events.UNLOAD],
        handler: _UnloadHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["player_connect", Events.PLAYER_CONNECT],
        handler: _PlayerConnectHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["player_loaded", Events.PLAYER_LOADED],
        handler: _PlayerLoadedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["player_disconnect", Events.PLAYER_DISCONNECT],
        handler: _PlayerDisconnectHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["player_spawn", Events.PLAYER_SPAWN],
        handler: _PlayerSpawnHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["stats", Events.STATS],
        handler: _StatsHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["vote_called", Events.VOTE_CALLED],
        handler: _VoteCalledHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["vote_started", Events.VOTE_STARTED],
        handler: _VoteStartedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["vote_ended", Events.VOTE_ENDED],
        handler: _VoteEndedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["vote", Events.VOTE],
        handler: _VoteHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["game_countdown", Events.GAME_COUNTDOWN],
        handler: _GameCountdownHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["game_start", Events.GAME_START],
        handler: _GameStartHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["game_end", Events.GAME_END],
        handler: _GameEndHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["round_countdown", Events.ROUND_COUNTDOWN],
        handler: _RoundCountdownHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["round_start", Events.ROUND_START],
        handler: _RoundStartHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["round_end", Events.ROUND_END],
        handler: _RoundEndHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["team_switch", Events.TEAM_SWITCH],
        handler: _TeamSwitchHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["team_switch_attempt", Events.TEAM_SWITCH_ATTEMPT],
        handler: _TeamSwitchAttemptHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["map", Events.MAP],
        handler: _MapHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["map_change_attempt", Events.MAP_CHANGE_ATTEMPT],
        handler: _MapChangeAttemptHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["catalog_ready", Events.CATALOG_READY],
        handler: _CatalogReadyHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["new_game", Events.NEW_GAME],
        handler: _NewGameHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["kill", Events.KILL],
        handler: _KillHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["death", Events.DEATH],
        handler: _DeathHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["demo_finished", Events.DEMO_FINISHED],
        handler: _DemoFinishedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["userinfo", Events.USERINFO],
        handler: _UserinfoHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["objective", Events.OBJECTIVE],
        handler: _ObjectiveHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["medal", Events.MEDAL],
        handler: _MedalHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["flag_status", Events.FLAG_STATUS],
        handler: _FlagStatusHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["weapon_fired", Events.WEAPON_FIRED],
        handler: _WeaponFiredHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["cvar_changed", Events.CVAR_CHANGED],
        handler: _CvarChangedHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["item_pickup", Events.ITEM_PICKUP],
        handler: _ItemPickupHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["item_touch", Events.ITEM_TOUCH],
        handler: _ItemTouchHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["kamikaze_use", Events.KAMIKAZE_USE],
        handler: _KamikazeUseHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["kamikaze_explode", Events.KAMIKAZE_EXPLODE],
        handler: _KamikazeExplodeHookHandler,
        priority: SupportsIndex = ...,
    ) -> None: ...
    @overload
    def remove_hook(
        self,
        event: Literal["damage", Events.DAMAGE],
        handler: _DamageHookHandler,
        priority: SupportsIndex = ...,
    ) -> None:
        """Remove a hook from this plugin.

        The supported events with their respective prototype handlers are the same as for :meth:`~.Plugin.add_hook`.

        :param str | Events event: The event to remove the hook for ``handler``.
        :param Callable handler: The handler for the ``event`` that should be removed from this hook.
        :param int | Priorities priority: The priority for this hook, as given to :meth:`~.Plugin.add_hook`.
            (default: ``PRI_NORMAL``)
        """

    def add_command(
        self,
        name: str | Iterable[str],
        handler: _CommandHandler,
        permission: SupportsIndex = ...,
        channels: Iterable[AbstractChannel] | None = ...,
        exclude_channels: Iterable[AbstractChannel] = ...,
        priority: SupportsIndex = ...,
        client_cmd_pass: bool = ...,
        client_cmd_perm: SupportsIndex = ...,
        prefix: bool = ...,
        usage: str = ...,
    ) -> None:
        """Add a command for this plugin.

        .. seealso::
           :ref:`privileges` for the different privilege levels.

        .. hint::
           Prototype for the ``handler`` Callable:

           .. code-block:: python

              def handle_cmd(
                  self,
                  player: Player,
                  msg: list[str],
                  channel: AbstractChannel
              ) -> None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL | RET_USAGE

        :param str | Iterable[str] name: The name or names for the added commands.
        :param Callable handler: The handler for the command. See above for a prototype.
        :param int | Permissions permission: The minimum permission level a player trying to invoke this command needs,
            see :class:`~shinqlx.Permissions`. (default: ``0``, i.e. everybody)
        :param Iterable[AbstractChannel] | None channels: The channels this command can be triggered from.
            (default: ``None``, command can be triggered from any channel)
        :param Iterable[AbstractChannel] exclude_channels: Explicit channels this command cannot be triggered from.
            (default: ``None``, no channels are excluded)
        :param int | Priorities priority: The priority for this command, valid values:
            :const:`PRI_LOWEST <shinqlx.PRI_LOWEST>`, :const:`PRI_LOW <shinqlx.PRI_LOW>`,
            :const:`PRI_NORMAL <shinqlx.PRI_NORMAL>`,
            :const:`PRI_HIGH <shinqlx.PRI_HIGH>`,
            :const:`PRI_HIGHEST <shinqlx.PRI_HIGHEST>` (default: ``PRI_NORMAL``)
        :param bool client_cmd_pass: Flag whether this command should be passed to ``client_command`` and the general
            quake live engine. (default: ``False``)
        :param int | Permissions client_cmd_perm: The minimum permission level needed when triggering this command via
            the ``client_command`` channel. (default: ``5``, i.e. the owner and super-admins.)
        :param bool prefix: Flag indicating whether this command needs to be prefixed with the character in
            ``qlx_commandPrefix``. (default: ``True``)
        :param str usage: Usage message shown to a player trying to invoke this command when the ``handler`` returns
            ``RET_USAGE``. (default: ``""``)
        """

    def remove_command(
        self,
        name: Iterable[str],
        handler: _CommandHandler,
    ) -> None:
        """Remove a command from this plugin.

        :param str | Iterable[str] name: The name or names for the removed commands. Has to be the same as used in
            :meth:`~.Plugin.add_command`.
        :param Callable handler: The handler for the command. Has to be the same as used in
            :meth:`~.Plugin.add_command`.
        """

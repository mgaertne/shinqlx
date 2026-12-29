import builtins
from collections.abc import Iterable, Iterator, Mapping
from enum import Enum
from os import PathLike
from typing import (
    Callable,
    ClassVar,
    Literal,
    SupportsIndex,
    TypedDict,
    final,
    overload,
)

from typing_extensions import Self, TypeAlias

# Variables with simple values
RET_NONE: int
"""Equal to a return of ``None`` from hooks and commands."""
RET_STOP: int
"""Stop execution of event handlers within Python."""
RET_STOP_EVENT: int
"""Only stop the event, but let other handlers process it."""
RET_STOP_ALL: int
"""Stop execution at an engine level. SCARY STUFF!"""
RET_USAGE: int
"""Used for commands: replies to the channel with the command's usage."""

PRI_HIGHEST: int
PRI_HIGH: int
PRI_NORMAL: int
PRI_LOW: int
PRI_LOWEST: int

# Cvar flags
CVAR_ARCHIVE: int
"""Set to cause the cvar to be saved to ``vars.rc``.

Used for system variables, not for player specific configurations.
"""
CVAR_USERINFO: int
"""Sent to the server on connect or change."""
CVAR_SERVERINFO: int
"""Sent in response to front end requests."""
CVAR_SYSTEMINFO: int
"""These cvars are duplicated on all clients."""
CVAR_INIT: int
"""Don't allow change from the console at all, but it can be set from the command line."""
CVAR_LATCH: int
"""Only changes when the C code next does a ``Cvar_Get()``, so it needs a proper initialization to change.

``modified`` is set, even though the value has not changed yet.
"""
CVAR_ROM: int
"""Display only, cannot be set by the user at all."""
CVAR_USER_CREATED: int
"""Created by a set command."""
CVAR_TEMP: int
"""Can be set even when cheats are disabled, but is not archived."""
CVAR_CHEAT: int
"""Cannot be changed if cheats are disabled."""
CVAR_NORESTART: int
"""Do not clear when a ``cvar_restart`` is issued."""

# Privileges
PRIV_NONE: int
PRIV_MOD: int
PRIV_ADMIN: int
PRIV_ROOT: int
PRIV_BANNED: int

# Connection states
CS_FREE: int
"""Can be reused for a new connection."""
CS_ZOMBIE: int
"""The client has been disconnected, but the connection isn't reused for a couple of seconds."""
CS_CONNECTED: int
"""Has been assigned to a ``client_t``, but has no gamestate yet."""
CS_PRIMED: int
"""The gamestate has been sent, but the client hasn't sent a usercmd."""
CS_ACTIVE: int
"""The client is fully in game."""

# Teams
TEAM_FREE: int
TEAM_RED: int
TEAM_BLUE: int
TEAM_SPECTATOR: int

# Means of death
MOD_UNKNOWN: int
MOD_SHOTGUN: int
MOD_GAUNTLET: int
MOD_MACHINEGUN: int
MOD_GRENADE: int
MOD_GRENADE_SPLASH: int
MOD_ROCKET: int
MOD_ROCKET_SPLASH: int
MOD_PLASMA: int
MOD_PLASMA_SPLASH: int
MOD_RAILGUN: int
MOD_LIGHTNING: int
MOD_BFG: int
MOD_BFG_SPLASH: int
MOD_WATER: int
MOD_SLIME: int
MOD_LAVA: int
MOD_CRUSH: int
MOD_TELEFRAG: int
MOD_FALLING: int
MOD_SUICIDE: int
MOD_TARGET_LASER: int
MOD_TRIGGER_HURT: int
MOD_NAIL: int
MOD_CHAINGUN: int
MOD_PROXIMITY_MINE: int
MOD_KAMIKAZE: int
MOD_JUICED: int
MOD_GRAPPLE: int
MOD_SWITCH_TEAMS: int
MOD_THAW: int
MOD_LIGHTNING_DISCHARGE: int
MOD_HMG: int
MOD_RAILGUN_HEADSHOT: int

# damage flags
DAMAGE_RADIUS: int
""".. shinqlx-only::

The damage was indirect."""
DAMAGE_NO_ARMOR: int
""".. shinqlx-only::

Armour does not protect from this damage."""
DAMAGE_NO_KNOCKBACK: int
""".. shinqlx-only::

Does not affect the velocity, just the view angles."""
DAMAGE_NO_PROTECTION: int
""".. shinqlx-only::

Armour, shields, invulnerability and godmode have no effect."""
DAMAGE_NO_TEAM_PROTECTION: int
""".. shinqlx-only::

Team protection has no effect."""

@final
class Vector3(tuple):
    """A three-dimensional vector."""

    def __new__(cls, values: tuple[int, int, int]) -> Self: ...
    x: int
    """The x coordinate."""
    y: int
    """The y coordinate."""
    z: int
    """The z coordinate."""

@final
class ConfigString:
    """
    .. shinqlx-only::

    The indices of the configstrings of the server.

    They are usable wherever :func:`~shinqlx.get_configstring` and :func:`~shinqlx.set_configstring` expect an index.
    The
    members are named like the engine's constants without the ``CS_`` prefix and compare equal to their index only.

    .. code-block:: python

       motd = shinqlx.get_configstring(shinqlx.ConfigString.MOTD)

    Members: ``SERVERINFO``, ``SYSTEMINFO``, ``MUSIC``, ``MESSAGE``, ``MOTD``, ``WARMUP``, ``SCORES1``, ``SCORES2``,
    ``VOTE_TIME``, ``VOTE_STRING``, ``VOTE_YES``, ``VOTE_NO``, ``GAME_VERSION``, ``LEVEL_START_TIME``,
    ``INTERMISSION``, ``ITEMS``, ``MODELS``, ``SOUNDS``, ``PLAYERS``, ``LOCATIONS``, ``PARTICLES``, ``FLAGSTATUS``,
    ``FIRSTPLACE``, ``SECONDPLACE``, ``ROUND_STATUS``, ``ROUND_TIME``, ``RED_PLAYERS_LEFT``, ``BLUE_PLAYERS_LEFT``,
    ``SHADERSTATE``, ``NEXTMAP``, ``PRACTICE``, ``FREECAM``, ``PAUSE_START_TIME``, ``PAUSE_END_TIME``,
    ``TIMEOUTS_RED``, ``TIMEOUTS_BLUE``, ``MODEL_OVERRIDE``, ``PLAYER_CYLINDERS``, ``DEBUGFLAGS``, ``ENABLEBREATH``,
    ``DMGTHROUGHDEPTH``, ``AUTHOR``, ``AUTHOR2``, ``ADVERT_DELAY``, ``PMOVEINFO``, ``ARMORINFO``, ``WEAPONINFO``,
    ``PLAYERINFO``, ``SCORE1STPLAYER``, ``SCORE2NDPLAYER``, ``CLIENTNUM1STPLAYER``, ``CLIENTNUM2NDPLAYER``,
    ``NAME1STPLAYER``, ``NAME2NDPLAYER``, ``ATMOSEFFECT`` and ``MOST_DAMAGEDEALT_PLYR``.
    """

    SERVERINFO: ClassVar[ConfigString]
    SYSTEMINFO: ClassVar[ConfigString]
    MUSIC: ClassVar[ConfigString]
    MESSAGE: ClassVar[ConfigString]
    MOTD: ClassVar[ConfigString]
    WARMUP: ClassVar[ConfigString]
    SCORES1: ClassVar[ConfigString]
    SCORES2: ClassVar[ConfigString]
    VOTE_TIME: ClassVar[ConfigString]
    VOTE_STRING: ClassVar[ConfigString]
    VOTE_YES: ClassVar[ConfigString]
    VOTE_NO: ClassVar[ConfigString]
    GAME_VERSION: ClassVar[ConfigString]
    LEVEL_START_TIME: ClassVar[ConfigString]
    INTERMISSION: ClassVar[ConfigString]
    ITEMS: ClassVar[ConfigString]
    MODELS: ClassVar[ConfigString]
    SOUNDS: ClassVar[ConfigString]
    PLAYERS: ClassVar[ConfigString]
    LOCATIONS: ClassVar[ConfigString]
    PARTICLES: ClassVar[ConfigString]
    FLAGSTATUS: ClassVar[ConfigString]
    FIRSTPLACE: ClassVar[ConfigString]
    SECONDPLACE: ClassVar[ConfigString]
    ROUND_STATUS: ClassVar[ConfigString]
    ROUND_TIME: ClassVar[ConfigString]
    RED_PLAYERS_LEFT: ClassVar[ConfigString]
    BLUE_PLAYERS_LEFT: ClassVar[ConfigString]
    SHADERSTATE: ClassVar[ConfigString]
    NEXTMAP: ClassVar[ConfigString]
    PRACTICE: ClassVar[ConfigString]
    FREECAM: ClassVar[ConfigString]
    PAUSE_START_TIME: ClassVar[ConfigString]
    PAUSE_END_TIME: ClassVar[ConfigString]
    TIMEOUTS_RED: ClassVar[ConfigString]
    TIMEOUTS_BLUE: ClassVar[ConfigString]
    MODEL_OVERRIDE: ClassVar[ConfigString]
    PLAYER_CYLINDERS: ClassVar[ConfigString]
    DEBUGFLAGS: ClassVar[ConfigString]
    ENABLEBREATH: ClassVar[ConfigString]
    DMGTHROUGHDEPTH: ClassVar[ConfigString]
    AUTHOR: ClassVar[ConfigString]
    AUTHOR2: ClassVar[ConfigString]
    ADVERT_DELAY: ClassVar[ConfigString]
    PMOVEINFO: ClassVar[ConfigString]
    ARMORINFO: ClassVar[ConfigString]
    WEAPONINFO: ClassVar[ConfigString]
    PLAYERINFO: ClassVar[ConfigString]
    SCORE1STPLAYER: ClassVar[ConfigString]
    SCORE2NDPLAYER: ClassVar[ConfigString]
    CLIENTNUM1STPLAYER: ClassVar[ConfigString]
    CLIENTNUM2NDPLAYER: ClassVar[ConfigString]
    NAME1STPLAYER: ClassVar[ConfigString]
    NAME2NDPLAYER: ClassVar[ConfigString]
    ATMOSEFFECT: ClassVar[ConfigString]
    MOST_DAMAGEDEALT_PLYR: ClassVar[ConfigString]
    MOST_ACCURATE_PLYR: ClassVar[ConfigString]
    REDTEAMBASE: ClassVar[ConfigString]
    BLUETEAMBASE: ClassVar[ConfigString]
    BEST_ITEMCONTROL_PLYR: ClassVar[ConfigString]
    MOST_VALUABLE_OFFENSIVE_PLYR: ClassVar[ConfigString]
    MOST_VALUABLE_DEFENSIVE_PLYR: ClassVar[ConfigString]
    MOST_VALUABLE_PLYR: ClassVar[ConfigString]
    GENERIC_COUNT_RED: ClassVar[ConfigString]
    GENERIC_COUNT_BLUE: ClassVar[ConfigString]
    AD_SCORES: ClassVar[ConfigString]
    ROUND_WINNER: ClassVar[ConfigString]
    CUSTOM_SETTINGS: ClassVar[ConfigString]
    ROTATIONMAPS: ClassVar[ConfigString]
    ROTATIONVOTES: ClassVar[ConfigString]
    DISABLE_VOTE_UI: ClassVar[ConfigString]
    ALLREADY_TIME: ClassVar[ConfigString]
    INFECTED_SURVIVOR_MINSPEED: ClassVar[ConfigString]
    RACE_POINTS: ClassVar[ConfigString]
    DISABLE_LOADOUT: ClassVar[ConfigString]
    MATCH_GUID: ClassVar[ConfigString]
    STARTING_WEAPONS: ClassVar[ConfigString]
    STEAM_ID: ClassVar[ConfigString]
    STEAM_WORKSHOP_IDS: ClassVar[ConfigString]
    def __index__(self) -> int: ...

@final
class Teams:
    """
    .. shinqlx-only::

    The teams of Quake Live.

    :class:`str` of a member is the name that :attr:`~shinqlx.Player.team` returns.
    """

    FREE: ClassVar[Teams]
    """``0``, equal to :data:`~shinqlx.TEAM_FREE`, ``"free"``."""
    RED: ClassVar[Teams]
    """``1``, equal to :data:`~shinqlx.TEAM_RED`, ``"red"``."""
    BLUE: ClassVar[Teams]
    """``2``, equal to :data:`~shinqlx.TEAM_BLUE`, ``"blue"``."""
    SPECTATOR: ClassVar[Teams]
    """``3``, equal to :data:`~shinqlx.TEAM_SPECTATOR`, ``"spectator"``."""
    def __index__(self) -> int: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

@final
class Privileges:
    """
    .. shinqlx-only::

    The privilege levels of a player.

    :class:`str` of a member is the name that :attr:`~shinqlx.Player.privileges` returns.
    """

    NONE: ClassVar[Privileges]
    """``0``, equal to :data:`~shinqlx.PRIV_NONE`, ``"none"``."""
    MOD: ClassVar[Privileges]
    """``1``, equal to :data:`~shinqlx.PRIV_MOD`, ``"mod"``."""
    ADMIN: ClassVar[Privileges]
    """``2``, equal to :data:`~shinqlx.PRIV_ADMIN`, ``"admin"``."""
    ROOT: ClassVar[Privileges]
    """``3``, equal to :data:`~shinqlx.PRIV_ROOT`, ``"root"``."""
    BANNED: ClassVar[Privileges]
    """``-1``, equal to :data:`~shinqlx.PRIV_BANNED`, ``"banned"``."""
    def __index__(self) -> int: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

@final
class ConnectionStates:
    """
    .. shinqlx-only::

    The connection states of a client, as in :attr:`~shinqlx.Player.connection_state`.

    :class:`str` of a member is the lower-case name, e.g. ``"active"``.
    """

    FREE: ClassVar[ConnectionStates]
    """``0``, equal to :data:`~shinqlx.CS_FREE`."""
    ZOMBIE: ClassVar[ConnectionStates]
    """``1``, equal to :data:`~shinqlx.CS_ZOMBIE`."""
    CONNECTED: ClassVar[ConnectionStates]
    """``2``, equal to :data:`~shinqlx.CS_CONNECTED`."""
    PRIMED: ClassVar[ConnectionStates]
    """``3``, equal to :data:`~shinqlx.CS_PRIMED`."""
    ACTIVE: ClassVar[ConnectionStates]
    """``4``, equal to :data:`~shinqlx.CS_ACTIVE`."""
    def __index__(self) -> int: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

@final
class Priorities:
    """
    .. shinqlx-only::

    The priorities of hooks and commands.

    The handler with the highest priority is called first.
    """

    HIGHEST: ClassVar[Priorities]
    """``0``, equal to :data:`~shinqlx.PRI_HIGHEST`."""
    HIGH: ClassVar[Priorities]
    """``1``, equal to :data:`~shinqlx.PRI_HIGH`."""
    NORMAL: ClassVar[Priorities]
    """``2``, equal to :data:`~shinqlx.PRI_NORMAL`."""
    LOW: ClassVar[Priorities]
    """``3``, equal to :data:`~shinqlx.PRI_LOW`."""
    LOWEST: ClassVar[Priorities]
    """``4``, equal to :data:`~shinqlx.PRI_LOWEST`."""
    def __index__(self) -> int: ...

@final
class ReturnCodes:
    """
    .. shinqlx-only::

    The values that handlers of hooks and commands can return.

    ``ReturnCodes.NONE`` is falsy and compares equal to ``None``, like the integer ``RET_NONE`` is falsy and a handler
    that returns nothing is treated as ``RET_NONE``. ``is`` cannot be overloaded in Python, so
    ``ReturnCodes.NONE is None`` stays false; use ``==`` or ``not``.
    """

    NONE: ClassVar[ReturnCodes]
    """``0``, equal to :data:`~shinqlx.RET_NONE`. Continue execution normally."""
    STOP: ClassVar[ReturnCodes]
    """``1``, equal to :data:`~shinqlx.RET_STOP`. Stop execution of event handlers within Python."""
    STOP_EVENT: ClassVar[ReturnCodes]
    """``2``, equal to :data:`~shinqlx.RET_STOP_EVENT`. Only stop the event, but let other handlers process it."""
    STOP_ALL: ClassVar[ReturnCodes]
    """``3``, equal to :data:`~shinqlx.RET_STOP_ALL`. Stop execution at an engine
    level."""
    USAGE: ClassVar[ReturnCodes]
    """``4``, equal to :data:`~shinqlx.RET_USAGE`. Used for commands: replies to the channel with the command's
    usage."""
    def __index__(self) -> int: ...
    def __bool__(self) -> bool: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

@final
class VoteStates:
    """
    .. shinqlx-only::

    The states of a vote on the server.
    """

    NONE: ClassVar[VoteStates]
    """``0``"""
    PENDING: ClassVar[VoteStates]
    """``1``"""
    YES: ClassVar[VoteStates]
    """``2``"""
    NO: ClassVar[VoteStates]
    """``3``"""
    FORCE_PASS: ClassVar[VoteStates]
    """``4``"""
    FORCE_FAIL: ClassVar[VoteStates]
    """``5``"""
    EXPIRED: ClassVar[VoteStates]
    """``6``"""
    def __index__(self) -> int: ...

@final
class Weapon:
    """
    .. shinqlx-only::

    The weapons of Quake Live.

    :class:`str` of a member is the short name that :meth:`~shinqlx.Player.weapon` accepts and that the fields of
    :class:`~shinqlx.Weapons` use, so ``getattr(player.weapons(), str(Weapon.ROCKET_LAUNCHER))`` is the amount of
    rockets the player has. The integer value is the key of :data:`~shinqlx.WEAPONS`.

    .. list-table::
       :header-rows: 1

       * - Member
         - Value
         - Short name
       * - ``NONE``
         - 0
         - ``"none"``
       * - ``GAUNTLET``
         - 1
         - ``"g"``
       * - ``MACHINEGUN``
         - 2
         - ``"mg"``
       * - ``SHOTGUN``
         - 3
         - ``"sg"``
       * - ``GRENADE_LAUNCHER``
         - 4
         - ``"gl"``
       * - ``ROCKET_LAUNCHER``
         - 5
         - ``"rl"``
       * - ``LIGHTNING``
         - 6
         - ``"lg"``
       * - ``RAILGUN``
         - 7
         - ``"rg"``
       * - ``PLASMAGUN``
         - 8
         - ``"pg"``
       * - ``BFG``
         - 9
         - ``"bfg"``
       * - ``GRAPPLING_HOOK``
         - 10
         - ``"gh"``
       * - ``NAILGUN``
         - 11
         - ``"ng"``
       * - ``PROX_LAUNCHER``
         - 12
         - ``"pl"``
       * - ``CHAINGUN``
         - 13
         - ``"cg"``
       * - ``HMG``
         - 14
         - ``"hmg"``
       * - ``HANDS``
         - 15
         - ``"hands"``
    """

    NONE: ClassVar[Weapon]
    GAUNTLET: ClassVar[Weapon]
    MACHINEGUN: ClassVar[Weapon]
    SHOTGUN: ClassVar[Weapon]
    GRENADE_LAUNCHER: ClassVar[Weapon]
    ROCKET_LAUNCHER: ClassVar[Weapon]
    LIGHTNING: ClassVar[Weapon]
    RAILGUN: ClassVar[Weapon]
    PLASMAGUN: ClassVar[Weapon]
    BFG: ClassVar[Weapon]
    GRAPPLING_HOOK: ClassVar[Weapon]
    NAILGUN: ClassVar[Weapon]
    PROX_LAUNCHER: ClassVar[Weapon]
    CHAINGUN: ClassVar[Weapon]
    HMG: ClassVar[Weapon]
    HANDS: ClassVar[Weapon]
    def __index__(self) -> int: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

@final
class Permissions:
    """
    .. shinqlx-only::

    The permission levels of the commands of the plugins.

    The level of a player is stored in the database (:meth:`~shinqlx.database.AbstractDatabase.set_permission`) and
    compared with the ``permission`` of a command. This is not the same as :class:`~shinqlx.Privileges`, which are the
    rights the engine gives to a player.

    Any integer is a valid permission level, the members name the levels that the built-in plugins use. Members
    compare to each other and to integers, including ordering (``player_level >= Permissions.MODERATOR``), and work as
    integers wherever the API expects a level. The functions that return a level, like
    :meth:`~shinqlx.database.AbstractDatabase.get_permission`, still return an :class:`int`. The owner (``qlx_owner``)
    has all permissions, whatever level is stored for them.

    .. list-table::
       :header-rows: 1

       * - Member
         - Value
         - Typical commands
       * - ``PLAYER``
         - 0
         - Information and the settings of oneself: ``!seen``, ``!time``, ``!mappool``, ``!name``, ``!clan``, ``!motd``
       * - ``MODERATOR``
         - 1
         - Directing the running game: ``!id``, ``!players``, ``!shuffle``, ``!pause``, ``!switch``, ``!red``,
           ``!mute``, ``!lock``
       * - ``GAME_ADMIN``
         - 2
         - Enforcing the rules of a game: ``!kick``, ``!ban``, ``!silence``, ``!slap``, ``!slay``, ``!map``,
           ``!teamsize``, ``!abort``
       * - ``COMMUNITY_ADMIN``
         - 3
         - Managing data of the community, e.g. ratings. Not used by the built-in plugins.
       * - ``SERVER_ADMIN``
         - 4
         - Managing what the players see on the server: ``!setmotd``, ``!addmotd``, ``!setmotdall``
       * - ``GOD``
         - 5
         - Controlling the bot itself: ``!setperm``, ``!addadmin``, ``!rcon``, ``!db``, ``!load``

    .. code-block:: python

       @shinqlx.command("kick", permission=shinqlx.Permissions.GAME_ADMIN, usage="<player>")
       def cmd_kick(self, player, msg, channel): ...

    The permission of a single command can be overridden in the configuration of the server with
    ``perm_<command>`` under the header of the plugin, which is why the levels carry no fixed meaning for the engine.
    """

    PLAYER: ClassVar[Permissions]
    MODERATOR: ClassVar[Permissions]
    GAME_ADMIN: ClassVar[Permissions]
    COMMUNITY_ADMIN: ClassVar[Permissions]
    SERVER_ADMIN: ClassVar[Permissions]
    GOD: ClassVar[Permissions]
    def __index__(self) -> int: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...
    def __lt__(self, other: object, /) -> bool: ...
    def __le__(self, other: object, /) -> bool: ...
    def __gt__(self, other: object, /) -> bool: ...
    def __ge__(self, other: object, /) -> bool: ...

@final
class Holdable:
    """
    .. shinqlx-only::

    The holdable items.

    ``str(member)`` is the name that :attr:`~shinqlx.Player.holdable` returns and accepts, the integer value is the item
    index of the engine. A member compares equal to its name, to the index and to nothing else.

    .. code-block:: python

       player.holdable = shinqlx.Holdable.TELEPORTER
       assert player.holdable == shinqlx.Holdable.TELEPORTER
    """

    NONE: ClassVar[Holdable]
    """``0``"""
    TELEPORTER: ClassVar[Holdable]
    """``27``"""
    MEDKIT: ClassVar[Holdable]
    """``28``"""
    FLIGHT: ClassVar[Holdable]
    """``34``"""
    KAMIKAZE: ClassVar[Holdable]
    """``37``"""
    PORTAL: ClassVar[Holdable]
    """``38``"""
    INVULNERABILITY: ClassVar[Holdable]
    """``39``"""
    UNKNOWN: ClassVar[Holdable]
    """``666``: An item that the plugin API does not know."""
    def __index__(self) -> int: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

class Objective(str, Enum):
    """The objectives of the team modes that the event ``objective`` reports; the members are strings.

    .. shinqlx-only::

    ``CAPTURE = "capture"``, ``RETURN = "return"``, ``ASSIST = "assist"``, ``BASE_DEFENSE = "base_defense"``,
    ``CARRIER_DEFENSE = "carrier_defense"``, ``FRAG_CARRIER = "frag_carrier"`` and ``UNKNOWN = "unknown"``, which
    stands for a counter that this build cannot name and is not reported at the moment.
    """

    CAPTURE = "capture"
    RETURN = "return"
    ASSIST = "assist"
    BASE_DEFENSE = "base_defense"
    CARRIER_DEFENSE = "carrier_defense"
    FRAG_CARRIER = "frag_carrier"
    UNKNOWN = "unknown"

class FlagTeam(str, Enum):
    """The flags that the event ``flag_status`` reports; the members are strings.

    .. shinqlx-only::

    ``RED = "red"``, ``BLUE = "blue"`` and ``NEUTRAL = "neutral"``.
    """

    RED = "red"
    BLUE = "blue"
    NEUTRAL = "neutral"

class Medal(str, Enum):
    """The medals that the event ``medal`` reports, named as the game module names them; the members are strings.

    .. shinqlx-only::

    ``ACCURACY``, ``ASSIST``, ``COMBOKILL``, ``DEFENSE``, ``EXCELLENT``, ``FIRSTFRAG``, ``HUMILIATION``,
    ``IMPRESSIVE``, ``MIDAIR``, ``PERFECT``, ``PERFORATED``, ``QUADGOD``, ``RAMPAGE`` and ``REVENGE``.
    """

    ACCURACY = "ACCURACY"
    ASSIST = "ASSIST"
    COMBOKILL = "COMBOKILL"
    DEFENSE = "DEFENSE"
    EXCELLENT = "EXCELLENT"
    FIRSTFRAG = "FIRSTFRAG"
    HUMILIATION = "HUMILIATION"
    IMPRESSIVE = "IMPRESSIVE"
    MIDAIR = "MIDAIR"
    PERFECT = "PERFECT"
    PERFORATED = "PERFORATED"
    QUADGOD = "QUADGOD"
    RAMPAGE = "RAMPAGE"
    REVENGE = "REVENGE"

class FlagStatus(str, Enum):
    """The states of a flag that the event ``flag_status`` reports; the members are strings.

    .. shinqlx-only::

    ``AT_BASE = "at_base"``, ``TAKEN = "taken"`` and ``DROPPED = "dropped"``.
    """

    AT_BASE = "at_base"
    TAKEN = "taken"
    DROPPED = "dropped"

class GameTypes(str, Enum):
    """
    .. shinqlx-only::

    The game types, as the short names that :attr:`~shinqlx.Game.type_short` returns.

    .. code-block:: python

       if self.game.type_short == shinqlx.GameTypes.CLAN_ARENA: ...

    The members are ``FREE_FOR_ALL`` (``"ffa"``), ``DUEL`` (``"duel"``), ``RACE`` (``"race"``), ``TEAM_DEATHMATCH``
    (``"tdm"``), ``CLAN_ARENA`` (``"ca"``), ``CAPTURE_THE_FLAG`` (``"ctf"``), ``ONE_FLAG`` (``"1f"``), ``HARVESTER``
    (``"har"``), ``FREEZE_TAG`` (``"ft"``), ``DOMINATION`` (``"dom"``), ``ATTACK_AND_DEFEND`` (``"ad"``), ``RED_ROVER``
    (``"rr"``) and ``UNKNOWN`` (``"N/A"``).
    """

    FREE_FOR_ALL = "ffa"
    DUEL = "duel"
    RACE = "race"
    TEAM_DEATHMATCH = "tdm"
    CLAN_ARENA = "ca"
    CAPTURE_THE_FLAG = "ctf"
    ONE_FLAG = "1f"
    HARVESTER = "har"
    FREEZE_TAG = "ft"
    DOMINATION = "dom"
    ATTACK_AND_DEFEND = "ad"
    RED_ROVER = "rr"
    UNKNOWN = "N/A"
    @property
    def long_name(self) -> str:
        """The name that :attr:`~shinqlx.Game.type` and :attr:`~shinqlx.Game.gametype` return.

        For example ``"Clan Arena"`` for ``CLAN_ARENA``.
        """

class VoteTypes(str, Enum):
    """
    .. shinqlx-only::

    The votes of the game itself, as the event ``vote_called`` passes them.

    Custom votes of plugins are not members and stay plain strings.

    The members are ``MAP``, ``MAP_RESTART``, ``NEXTMAP``, ``KICK``, ``CLIENTKICK``, ``SHUFFLE``, ``TEAMSIZE``,
    ``TIMELIMIT``, ``FRAGLIMIT``, ``ROUNDLIMIT``, ``SCORELIMIT``, ``CAPTURELIMIT``, ``WEAPRESPAWN``, ``COINTOSS``,
    ``ALLREADY``, ``ABORT``, ``LOCK``, ``UNLOCK``, ``PAUSE``, ``UNPAUSE`` and ``FORFEIT``, with the lower-case name as
    value.

    .. code-block:: python

       def handle_vote_called(self, player, vote, args):
           if vote == shinqlx.VoteTypes.SHUFFLE: ...
    """

    MAP = "map"
    MAP_RESTART = "map_restart"
    NEXTMAP = "nextmap"
    KICK = "kick"
    CLIENTKICK = "clientkick"
    SHUFFLE = "shuffle"
    TEAMSIZE = "teamsize"
    TIMELIMIT = "timelimit"
    FRAGLIMIT = "fraglimit"
    ROUNDLIMIT = "roundlimit"
    SCORELIMIT = "scorelimit"
    CAPTURELIMIT = "capturelimit"
    WEAPRESPAWN = "weaprespawn"
    COINTOSS = "cointoss"
    ALLREADY = "allready"
    ABORT = "abort"
    LOCK = "lock"
    UNLOCK = "unlock"
    PAUSE = "pause"
    UNPAUSE = "unpause"
    FORFEIT = "forfeit"

class StatsTypes(str, Enum):
    """
    .. shinqlx-only::

    The values of ``TYPE`` in the data of the stats events, see :ref:`event_data`.

    The members are ``FLAG_STATUS``, ``MATCH_REPORT``, ``MATCH_STARTED``, ``PLAYER_CONNECT``, ``PLAYER_DEATH``,
    ``PLAYER_DISCONNECT``, ``PLAYER_KILL``, ``PLAYER_MEDAL``, ``PLAYER_STATS``, ``PLAYER_SWITCHTEAM`` and
    ``ROUND_OVER``.
    The value of a member is its name.
    """

    FLAG_STATUS = "FLAG_STATUS"
    MATCH_REPORT = "MATCH_REPORT"
    MATCH_STARTED = "MATCH_STARTED"
    PLAYER_CONNECT = "PLAYER_CONNECT"
    PLAYER_DEATH = "PLAYER_DEATH"
    PLAYER_DISCONNECT = "PLAYER_DISCONNECT"
    PLAYER_KILL = "PLAYER_KILL"
    PLAYER_MEDAL = "PLAYER_MEDAL"
    PLAYER_STATS = "PLAYER_STATS"
    PLAYER_SWITCHTEAM = "PLAYER_SWITCHTEAM"
    ROUND_OVER = "ROUND_OVER"

class ChatChannels(str, Enum):
    """
    .. shinqlx-only::

    The names of the channels of the framework, as :attr:`~shinqlx.AbstractChannel.name` returns them.

    ``CONSOLE`` (``"console"``), ``CHAT`` (``"chat"``), ``TELL`` (``"tell"``), ``RED_TEAM_CHAT`` (``"red_team_chat"``),
    ``BLUE_TEAM_CHAT`` (``"blue_team_chat"``), ``FREE_CHAT`` (``"free_chat"``) and ``SPECTATOR_CHAT``
    (``"spectator_chat"``).
    """

    CONSOLE = "console"
    CHAT = "chat"
    TELL = "tell"
    RED_TEAM_CHAT = "red_team_chat"
    BLUE_TEAM_CHAT = "blue_team_chat"
    FREE_CHAT = "free_chat"
    SPECTATOR_CHAT = "spectator_chat"

class EntityTypes(str, Enum):
    """
    .. shinqlx-only::

    The types of the entities of the game, as the entity API reports them.

    ``GENERAL``, ``PLAYER``, ``ITEM``, ``MISSILE``, ``MOVER``, ``BEAM``, ``PORTAL``, ``SPEAKER``, ``PUSH_TRIGGER``,
    ``TELEPORT_TRIGGER``, ``INVISIBLE``, ``GRAPPLE``, ``TEAM`` and ``EVENTS``, with the lower-case name as value.
    """

    GENERAL = "general"
    PLAYER = "player"
    ITEM = "item"
    MISSILE = "missile"
    MOVER = "mover"
    BEAM = "beam"
    PORTAL = "portal"
    SPEAKER = "speaker"
    PUSH_TRIGGER = "push_trigger"
    TELEPORT_TRIGGER = "teleport_trigger"
    INVISIBLE = "invisible"
    GRAPPLE = "grapple"
    TEAM = "team"
    EVENTS = "events"

class Factories(str, Enum):
    """
    .. shinqlx-only::

    The ids of the factories of the base game, as :attr:`~shinqlx.FactoryInfo.id` reports them.

    ``TRAINING`` (``"_training"``), ``RJ`` (``"_rj"``), ``SJ`` (``"_sj"``), ``ACTF``, ``ATTACK_AND_DEFEND``,
    ``CLAN_ARENA``, ``CAPTURE_THE_FLAG``, ``DOMINATION``, ``DUEL``, ``ONE_FLAG``, ``FREE_FOR_ALL``, ``FREEZE_TAG``,
    ``HARVESTER``, ``INSTAGIB_CTF``, ``INSTAGIB_FFA``, ``INSTAGIB_FREEZE_TAG``, ``INFECTED``, ``QUADHOG``, ``RACE``,
    ``RED_ROVER``, ``TEAM_DEATHMATCH`` and ``VCA``, with the id as value. A factory of a server of its own has an id
    that is no member, and :attr:`~shinqlx.FactoryInfo.id` then returns the plain string.
    """

    TRAINING = "_training"
    RJ = "_rj"
    SJ = "_sj"
    ACTF = "actf"
    ATTACK_AND_DEFEND = "ad"
    CLAN_ARENA = "ca"
    CAPTURE_THE_FLAG = "ctf"
    DOMINATION = "dom"
    DUEL = "duel"
    ONE_FLAG = "oneflag"
    FREE_FOR_ALL = "ffa"
    FREEZE_TAG = "ft"
    HARVESTER = "har"
    INSTAGIB_CTF = "ictf"
    INSTAGIB_FFA = "iffa"
    INSTAGIB_FREEZE_TAG = "ift"
    INFECTED = "infected"
    QUADHOG = "quadhog"
    RACE = "race"
    RED_ROVER = "rr"
    TEAM_DEATHMATCH = "tdm"
    VCA = "vca"

class MapSourceKind(str, Enum):
    """
    .. shinqlx-only::

    Where a file of the map information lies, as :attr:`~shinqlx.MapSource.kind` reports it.

    ``BASE`` (``"base"``, the archives and directories of the game), ``HOME`` (``"home"``, below ``fs_homepath``) and
    ``WORKSHOP`` (``"workshop"``, a workshop item).
    """

    BASE = "base"
    HOME = "home"
    WORKSHOP = "workshop"

class DemoStates(str, Enum):
    """
    .. shinqlx-only::

    .. cargo-feature:: demo-recording

    What the recorder of the matches is doing, as :attr:`~shinqlx.DemoStatus.state` reports it.

    ``UNAVAILABLE`` (``"unavailable"``, built without the feature), ``DISABLED`` (``"disabled"``), ``WAITING``
    (``"waiting"``, switched on, nothing to record), ``RECORDING`` (``"recording"``) and ``DISK_FULL`` (``"disk_full"``,
    paused until there is room again).
    """

    UNAVAILABLE = "unavailable"
    DISABLED = "disabled"
    WAITING = "waiting"
    RECORDING = "recording"
    DISK_FULL = "disk_full"

class Events(str, Enum):
    """
    .. shinqlx-only::

    The names of the events that plugins can hook; the members are strings.

    For example ``Events.PLAYER_CONNECT`` is ``"player_connect"``. Unlike the other enumerations, ``Events`` is a string
    enumeration (``class Events(str, enum.Enum)``): a member *is* the string, so it is accepted wherever the event name
    is, hashes like it and ``str(member)`` and f-strings give the name.

    .. code-block:: python

       class greeter(shinqlx.Plugin):
           def __init__(self):
               super().__init__()
               self.add_hook(shinqlx.Events.PLAYER_LOADED, self.handle_player_loaded)

           @shinqlx.hook(shinqlx.Events.CHAT)
           def handle_chat(self, player, msg, channel): ...

    There is a member for every event of :ref:`events`, named like the event in upper case.
    """

    CATALOG_READY = "catalog_ready"
    CHAT = "chat"
    CLIENT_COMMAND = "client_command"
    COMMAND = "command"
    CONSOLE_PRINT = "console_print"
    DAMAGE = "damage"
    DEATH = "death"
    DEMO_FINISHED = "demo_finished"
    FRAME = "frame"
    GAME_COUNTDOWN = "game_countdown"
    GAME_END = "game_end"
    GAME_START = "game_start"
    OBJECTIVE = "objective"
    MEDAL = "medal"
    FLAG_STATUS = "flag_status"
    WEAPON_FIRED = "weapon_fired"
    CVAR_CHANGED = "cvar_changed"
    ITEM_PICKUP = "item_pickup"
    ITEM_TOUCH = "item_touch"
    KAMIKAZE_EXPLODE = "kamikaze_explode"
    KAMIKAZE_USE = "kamikaze_use"
    KILL = "kill"
    MAP = "map"
    MAP_CHANGE_ATTEMPT = "map_change_attempt"
    NEW_GAME = "new_game"
    PLAYER_CONNECT = "player_connect"
    PLAYER_DISCONNECT = "player_disconnect"
    PLAYER_LOADED = "player_loaded"
    PLAYER_SPAWN = "player_spawn"
    ROUND_COUNTDOWN = "round_countdown"
    ROUND_END = "round_end"
    ROUND_START = "round_start"
    SERVER_COMMAND = "server_command"
    SET_CONFIGSTRING = "set_configstring"
    STATS = "stats"
    TEAM_SWITCH = "team_switch"
    TEAM_SWITCH_ATTEMPT = "team_switch_attempt"
    UNLOAD = "unload"
    USERINFO = "userinfo"
    VOTE = "vote"
    VOTE_CALLED = "vote_called"
    VOTE_ENDED = "vote_ended"
    VOTE_STARTED = "vote_started"

@final
class GameStates:
    """
    .. shinqlx-only::

    The states of a game, as :attr:`~shinqlx.Game.state` returns them.

    A member compares equal to that string and has the hash of it, so unlike the other enumerations a dictionary keyed
    by the strings can be searched with a member and vice versa.

    .. code-block:: python

       if self.game.state == shinqlx.GameStates.IN_PROGRESS: ...
    """

    WARMUP: ClassVar[GameStates]
    """``"warmup"``: The game has yet to start and is waiting for players to ready up."""
    COUNTDOWN: ClassVar[GameStates]
    """``"countdown"``: Players recently readied up, and it is counting down until the game starts."""
    IN_PROGRESS: ClassVar[GameStates]
    """``"in_progress"``: The game is in progress."""
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

@final
class RoundStates:
    """
    .. shinqlx-only::

    The round state of the engine, as :attr:`~shinqlx.Game.round_state` returns it.

    It is read from the game module on every access, so it needs neither ``zmq_stats_enable`` nor an event. A member
    compares equal to its string and has the hash of it, like the members of :class:`~shinqlx.GameStates`. Only
    round-based game types (Clan Arena, Attack & Defend, Freeze Tag, Red Rover) move through the states; every other
    game type stays in ``PREGAME``.

    .. code-block:: python

       if self.game.round_state == shinqlx.RoundStates.ROUND_BEGUN: ...
    """

    PREGAME: ClassVar[RoundStates]
    """``"pregame"``: No round is running: warmup, the time between maps and every game type without rounds."""
    ROUND_WARMUP: ClassVar[RoundStates]
    """``"round_warmup"``: The countdown before a round, the time of :class:`~shinqlx.Events` ``round_countdown``."""
    ROUND_SHUFFLE: ClassVar[RoundStates]
    """``"round_shuffle"``: Engine state between the countdown and the begin of a round. It has not been seen on a live
    server yet."""
    ROUND_BEGUN: ClassVar[RoundStates]
    """``"round_begun"``: A round is being played, the time of :class:`~shinqlx.Events` ``round_start``."""
    ROUND_OVER: ClassVar[RoundStates]
    """``"round_over"``: The round has ended and the next one has not begun yet, the time of
    :class:`~shinqlx.Events` ``round_end``."""
    POSTGAME: ClassVar[RoundStates]
    """``"postgame"``: The last round has ended and the game is about to end."""
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...

@final
class CvarFlags:
    """
    .. shinqlx-only::

    The flags of a cvar, e.g. for :meth:`~shinqlx.Plugin.set_cvar`.

    A value is a set of flags, as :class:`enum.IntFlag` of the standard library: members combine with ``|``, ``&``,
    ``^`` and ``~``, ``flag in flags`` tests one flag, iterating gives the members that are set, and ``int(flags)`` or
    ``CvarFlags(33)`` converts from and to an integer. Bits that are not members are kept. See :ref:`cvar_flags` for the
    meaning of the flags.

    .. code-block:: python

       flags = shinqlx.CvarFlags.ARCHIVE | shinqlx.CvarFlags.LATCH
       shinqlx.Plugin.set_cvar("qlx_myCvar", "1", flags)

       assert flags == shinqlx.CvarFlags(33)
       assert shinqlx.CvarFlags.LATCH in flags
       print(flags)  # ARCHIVE | LATCH
       print(repr(flags))  # CvarFlags.ARCHIVE|CvarFlags.LATCH

    Members: ``ARCHIVE`` (1), ``USERINFO`` (2), ``SERVERINFO`` (4), ``SYSTEMINFO`` (8), ``INIT`` (16), ``LATCH`` (32),
    ``ROM`` (64), ``USER_CREATED`` (128), ``TEMP`` (256), ``CHEAT`` (512) and ``NORESTART`` (1024). They are equal to
    the constants ``CVAR_*``.
    """

    ARCHIVE: ClassVar[CvarFlags]
    USERINFO: ClassVar[CvarFlags]
    SERVERINFO: ClassVar[CvarFlags]
    SYSTEMINFO: ClassVar[CvarFlags]
    INIT: ClassVar[CvarFlags]
    LATCH: ClassVar[CvarFlags]
    ROM: ClassVar[CvarFlags]
    USER_CREATED: ClassVar[CvarFlags]
    TEMP: ClassVar[CvarFlags]
    CHEAT: ClassVar[CvarFlags]
    NORESTART: ClassVar[CvarFlags]
    def __new__(cls, value: SupportsIndex = 0) -> Self: ...
    def __index__(self) -> int: ...
    def __int__(self) -> int: ...
    def __bool__(self) -> bool: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...
    def __or__(self, other: SupportsIndex, /) -> CvarFlags: ...
    def __ror__(self, other: SupportsIndex, /) -> CvarFlags: ...
    def __and__(self, other: SupportsIndex, /) -> CvarFlags: ...
    def __rand__(self, other: SupportsIndex, /) -> CvarFlags: ...
    def __xor__(self, other: SupportsIndex, /) -> CvarFlags: ...
    def __rxor__(self, other: SupportsIndex, /) -> CvarFlags: ...
    def __invert__(self) -> CvarFlags: ...
    def __contains__(self, other: SupportsIndex, /) -> bool: ...
    def __iter__(self) -> Iterator[CvarFlags]: ...

@final
class DamageFlags:
    """
    .. shinqlx-only::

    The flags of the damage that a player takes, as passed to the ``damage`` event.

    A value is a set of flags that works like :class:`~shinqlx.CvarFlags`: ``DamageFlags(3)`` is
    ``DamageFlags.RADIUS | DamageFlags.NO_ARMOR``. See :ref:`damage_flags` for the meaning of the flags.

    Members: ``RADIUS`` (1), ``NO_ARMOR`` (2), ``NO_KNOCKBACK`` (4), ``NO_PROTECTION`` (8) and
    ``NO_TEAM_PROTECTION`` (16). They are equal to the constants ``DAMAGE_*``.
    """

    RADIUS: ClassVar[DamageFlags]
    NO_ARMOR: ClassVar[DamageFlags]
    NO_KNOCKBACK: ClassVar[DamageFlags]
    NO_PROTECTION: ClassVar[DamageFlags]
    NO_TEAM_PROTECTION: ClassVar[DamageFlags]
    def __new__(cls, value: SupportsIndex = 0) -> Self: ...
    def __index__(self) -> int: ...
    def __int__(self) -> int: ...
    def __bool__(self) -> bool: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...
    def __or__(self, other: SupportsIndex, /) -> DamageFlags: ...
    def __ror__(self, other: SupportsIndex, /) -> DamageFlags: ...
    def __and__(self, other: SupportsIndex, /) -> DamageFlags: ...
    def __rand__(self, other: SupportsIndex, /) -> DamageFlags: ...
    def __xor__(self, other: SupportsIndex, /) -> DamageFlags: ...
    def __rxor__(self, other: SupportsIndex, /) -> DamageFlags: ...
    def __invert__(self) -> DamageFlags: ...
    def __contains__(self, other: SupportsIndex, /) -> bool: ...
    def __iter__(self) -> Iterator[DamageFlags]: ...

@final
class VoteFlags:
    """
    .. shinqlx-only::

    The bits of the cvar ``g_voteFlags``. A set flag disables the vote for players without privileges; mods and admins
    can still call it.

    A value is a set of flags that works like :class:`~shinqlx.CvarFlags`:

    .. code-block:: python

       flags = shinqlx.VoteFlags(int(shinqlx.get_cvar("g_voteFlags") or 0))
       if shinqlx.VoteFlags.MAP in flags: ...

    Members: ``MAP`` (1), ``MAP_RESTART`` (2), ``NEXTMAP`` (4), ``GAMETYPE`` (8, a map vote that also changes the
    factory), ``KICK`` (16, also ``clientkick``), ``TIMELIMIT`` (32), ``FRAGLIMIT`` (64), ``SHUFFLE`` (128),
    ``TEAMSIZE`` (256), ``COINTOSS`` (512, also ``random``), ``LOADOUTS`` (1024), ``ENDMAP_VOTING`` (2048, the map vote
    at the end of a match), ``AMMO`` (4096), ``TIMERS`` (8192) and ``WEAPRESPAWN`` (16384).
    """

    MAP: ClassVar[VoteFlags]
    MAP_RESTART: ClassVar[VoteFlags]
    NEXTMAP: ClassVar[VoteFlags]
    GAMETYPE: ClassVar[VoteFlags]
    KICK: ClassVar[VoteFlags]
    TIMELIMIT: ClassVar[VoteFlags]
    FRAGLIMIT: ClassVar[VoteFlags]
    SHUFFLE: ClassVar[VoteFlags]
    TEAMSIZE: ClassVar[VoteFlags]
    COINTOSS: ClassVar[VoteFlags]
    LOADOUTS: ClassVar[VoteFlags]
    ENDMAP_VOTING: ClassVar[VoteFlags]
    AMMO: ClassVar[VoteFlags]
    TIMERS: ClassVar[VoteFlags]
    WEAPRESPAWN: ClassVar[VoteFlags]
    def __new__(cls, value: SupportsIndex = 0) -> Self: ...
    def __index__(self) -> int: ...
    def __int__(self) -> int: ...
    def __bool__(self) -> bool: ...
    def __hash__(self) -> int: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...
    def __or__(self, other: SupportsIndex, /) -> VoteFlags: ...
    def __ror__(self, other: SupportsIndex, /) -> VoteFlags: ...
    def __and__(self, other: SupportsIndex, /) -> VoteFlags: ...
    def __rand__(self, other: SupportsIndex, /) -> VoteFlags: ...
    def __xor__(self, other: SupportsIndex, /) -> VoteFlags: ...
    def __rxor__(self, other: SupportsIndex, /) -> VoteFlags: ...
    def __invert__(self) -> VoteFlags: ...
    def __contains__(self, other: SupportsIndex, /) -> bool: ...
    def __iter__(self) -> Iterator[VoteFlags]: ...

@final
class MeansOfDeath:
    """
    .. shinqlx-only::

    The causes of a death, e.g. the argument of :func:`~shinqlx.slay_with_mod`.

    See :ref:`means_of_death` for the meaning of the values. The members are named like the constants ``MOD_*``
    without the prefix, e.g. ``MeansOfDeath.ROCKET_SPLASH`` is equal to :data:`~shinqlx.MOD_ROCKET_SPLASH`.

    Members: ``UNKNOWN``, ``SHOTGUN``, ``GAUNTLET``, ``MACHINEGUN``, ``GRENADE``, ``GRENADE_SPLASH``, ``ROCKET``,
    ``ROCKET_SPLASH``, ``PLASMA``, ``PLASMA_SPLASH``, ``RAILGUN``, ``LIGHTNING``, ``BFG``, ``BFG_SPLASH``,
    ``WATER``, ``SLIME``, ``LAVA``, ``CRUSH``, ``TELEFRAG``, ``FALLING``, ``SUICIDE``, ``TARGET_LASER``,
    ``TRIGGER_HURT``, ``NAIL``, ``CHAINGUN``, ``PROXIMITY_MINE``, ``KAMIKAZE``, ``JUICED``, ``GRAPPLE``,
    ``SWITCH_TEAMS``, ``THAW``, ``LIGHTNING_DISCHARGE``, ``HMG`` and ``RAILGUN_HEADSHOT``.
    """

    UNKNOWN: ClassVar[MeansOfDeath]
    SHOTGUN: ClassVar[MeansOfDeath]
    GAUNTLET: ClassVar[MeansOfDeath]
    MACHINEGUN: ClassVar[MeansOfDeath]
    GRENADE: ClassVar[MeansOfDeath]
    GRENADE_SPLASH: ClassVar[MeansOfDeath]
    ROCKET: ClassVar[MeansOfDeath]
    ROCKET_SPLASH: ClassVar[MeansOfDeath]
    PLASMA: ClassVar[MeansOfDeath]
    PLASMA_SPLASH: ClassVar[MeansOfDeath]
    RAILGUN: ClassVar[MeansOfDeath]
    LIGHTNING: ClassVar[MeansOfDeath]
    BFG: ClassVar[MeansOfDeath]
    BFG_SPLASH: ClassVar[MeansOfDeath]
    WATER: ClassVar[MeansOfDeath]
    SLIME: ClassVar[MeansOfDeath]
    LAVA: ClassVar[MeansOfDeath]
    CRUSH: ClassVar[MeansOfDeath]
    TELEFRAG: ClassVar[MeansOfDeath]
    FALLING: ClassVar[MeansOfDeath]
    SUICIDE: ClassVar[MeansOfDeath]
    TARGET_LASER: ClassVar[MeansOfDeath]
    TRIGGER_HURT: ClassVar[MeansOfDeath]
    NAIL: ClassVar[MeansOfDeath]
    CHAINGUN: ClassVar[MeansOfDeath]
    PROXIMITY_MINE: ClassVar[MeansOfDeath]
    KAMIKAZE: ClassVar[MeansOfDeath]
    JUICED: ClassVar[MeansOfDeath]
    GRAPPLE: ClassVar[MeansOfDeath]
    SWITCH_TEAMS: ClassVar[MeansOfDeath]
    THAW: ClassVar[MeansOfDeath]
    LIGHTNING_DISCHARGE: ClassVar[MeansOfDeath]
    HMG: ClassVar[MeansOfDeath]
    RAILGUN_HEADSHOT: ClassVar[MeansOfDeath]
    def __index__(self) -> int: ...

@final
class Flight(tuple):
    """A struct sequence containing the parameters of the flight holdable item."""

    def __new__(cls, values: tuple[int, int, int, int]) -> Self: ...
    fuel: int
    """The fuel that is left."""
    max_fuel: int
    """The maximum amount of fuel."""
    thrust: int
    """The thrust."""
    refuel: int
    """The speed of refuelling."""

@final
class Powerups(tuple):
    """A struct sequence containing all the powerups of the game."""

    def __new__(cls, values: tuple[int, int, int, int, int, int]) -> Self: ...
    quad: int
    """Quad Damage"""
    battlesuit: int
    """Battle Suit"""
    haste: int
    """Haste"""
    invisibility: int
    """Invisibility"""
    regeneration: int
    """Regeneration"""
    invulnerability: int
    """Invulnerability"""

@final
class Weapons(tuple):
    """A struct sequence containing all the weapons of the game."""

    def __new__(
        cls, values: tuple[int, int, int, int, int, int, int, int, int, int, int, int, int, int, int]
    ) -> Self: ...
    g: int
    """Gauntlet"""
    mg: int
    """Machinegun"""
    sg: int
    """Shotgun"""
    gl: int
    """Grenade launcher"""
    rl: int
    """Rocket launcher"""
    lg: int
    """Lightning gun"""
    rg: int
    """Railgun"""
    pg: int
    """Plasma gun"""
    bfg: int
    """BFG"""
    gh: int
    """Grappling hook"""
    ng: int
    """Nailgun"""
    pl: int
    """Proximity mine launcher"""
    cg: int
    """Chaingun"""
    hmg: int
    """Heavy machinegun"""
    hands: int
    """Hands"""

@final
class EntityInfo:
    """A snapshot of an entity.

    .. shinqlx-only::

    It does not change when the entity does, so call :func:`entities` again for the current state. Changes go through
    functions that take the number of the entity, e.g. :func:`remove_entity`.
    """

    @property
    def id(self) -> int:
        """The number of the entity."""
    @property
    def classname(self) -> str:
        """The classname of the entity, e.g. ``"item_armor_body"``; empty for a slot that is not in use."""
    @property
    def etype(self) -> str:
        """The type of the entity, which equals a member of :class:`EntityTypes`."""
    @property
    def type_id(self) -> int:
        """The number of the type in the engine; for events ``ET_EVENTS`` (13) plus the number of the event."""
    @property
    def position(self) -> Vector3:
        """The position of the entity."""
    @property
    def in_use(self) -> bool:
        """Whether the entity is in use."""

@final
class DemoPlayer:
    """A player of a recording.

    .. shinqlx-only::

    .. cargo-feature:: demo-recording
    """

    @property
    def steam_id(self) -> int:
        """The SteamID, which the engine makes up for a bot."""
    @property
    def name(self) -> str:
        """The name with its color codes."""
    @property
    def client_id(self) -> int:
        """The client ID of the player."""

@final
class DemoRequest:
    """A request to keep a recording.

    .. shinqlx-only::

    .. cargo-feature:: demo-recording
    """

    @property
    def requested_by(self) -> int | None:
        """The SteamID of the player who asked, if one is named."""
    @property
    def reason(self) -> str:
        """Why the recording was requested."""
    @property
    def time(self) -> int:
        """The time of the request, in seconds since the Unix epoch."""
    @property
    def source(self) -> Literal["manual", "auto"]:
        """``auto`` if the review of the server asked, ``manual`` for players and plugins."""

@final
class DemoFinding:
    """A moment the review of a finished recording noted for the admins.

    A hint, never a verdict.

    .. shinqlx-only::

    .. cargo-feature:: demo-recording
    """

    @property
    def kind(self) -> str:
        """The kind: ``afk``, ``team_damage``, ``connection``, ``rail_first_command`` or ``tracking``."""
    @property
    def suspicious(self) -> bool:
        """Whether it hints at a broken rule; such a finding asks to keep the recording."""
    @property
    def steam_id(self) -> int | None:
        """The SteamID of the player, ``None`` if the game told none."""
    @property
    def name(self) -> str:
        """The name of the player without color codes."""
    @property
    def client_id(self) -> int:
        """The client ID of the player."""
    @property
    def text(self) -> str:
        """What was measured, like ``no input, longest 16 s``."""
    @property
    def moments(self) -> tuple[int, ...]:
        """The moments to look at, in milliseconds since the begin of the recording."""

@final
class DemoResult:
    """How a recorded match ended.

    .. shinqlx-only::

    .. cargo-feature:: demo-recording
    """

    @property
    def aborted(self) -> bool:
        """Whether the match was aborted."""
    @property
    def red_score(self) -> int:
        """The score of the red team, only meaningful in team games."""
    @property
    def blue_score(self) -> int:
        """The score of the blue team, only meaningful in team games."""

@final
class DemoScore:
    """What the game reported about a player of a recorded match.

    .. shinqlx-only::

    .. cargo-feature:: demo-recording
    """

    @property
    def steam_id(self) -> int:
        """The SteamID, ``0`` for bots."""
    @property
    def name(self) -> str:
        """The name of the player."""
    @property
    def team(self) -> str:
        """The team: ``free``, ``red``, ``blue`` or ``spectator``."""
    @property
    def score(self) -> int:
        """The score of the player."""

@final
class Recording:
    """A snapshot of a recording of the matches.

    .. shinqlx-only::

    .. cargo-feature:: demo-recording
    """

    @property
    def name(self) -> str:
        """The file name without ``.dm_sqx``, which identifies the recording."""
    @property
    def path(self) -> str:
        """The path of the file."""
    @property
    def map(self) -> str:
        """The map of the recording."""
    @property
    def factory(self) -> str:
        """The factory of the recording."""
    @property
    def gametype(self) -> str:
        """The short name of the game type, like ``ca``."""
    @property
    def started(self) -> int:
        """The start, in seconds since the Unix epoch."""
    @property
    def ended(self) -> int | None:
        """The end, or ``None`` while the recording runs and if the server stopped without ending it."""
    @property
    def size(self) -> int:
        """The size of the file in bytes."""
    @property
    def match_played(self) -> bool:
        """Whether a match was played during the recording, not only the warmup."""
    @property
    def players(self) -> tuple[DemoPlayer, ...]:
        """Everyone who was in the game, spectators included.

        The list is brought up to date once a second.
        """
    @property
    def requests(self) -> tuple[DemoRequest, ...]:
        """The requests to keep the recording."""
    @property
    def match_guid(self) -> str | None:
        """The identifier the stats of the game give the match, ``None`` without a match."""
    @property
    def result(self) -> DemoResult | None:
        """How the match ended, ``None`` until the game has reported it."""
    @property
    def scores(self) -> tuple[DemoScore, ...]:
        """What the game reported about the players at the end of the match, or when they left it."""
    @property
    def reviewed(self) -> bool:
        """Whether the server looked through the finished recording for moments worth a review."""
    @property
    def findings(self) -> tuple[DemoFinding, ...]:
        """What the review noted, empty without a review."""

@final
class DemoStatus:
    """The state of the recorder of the matches.

    .. shinqlx-only::

    .. cargo-feature:: demo-recording
    """

    @property
    def state(self) -> DemoStates:
        """What the recorder is doing."""
    @property
    def current(self) -> Recording | None:
        """The running recording, if there is one."""

@final
class ExportedDemo:
    """A demo that an export has written.

    .. shinqlx-only::

    .. cargo-feature:: demo-recording
    """

    @property
    def path(self) -> str:
        """The path of the demo."""
    @property
    def player(self) -> DemoPlayer:
        """The player whose view the demo shows."""

@final
class MapSource:
    """The archive or directory that a file of the map information comes from.

    .. shinqlx-only::

    The full path is only in the log, so the server's directory layout does not reach the plugins.
    """

    @property
    def kind(self) -> MapSourceKind:
        """Where it lies: the base game, the home directory or a workshop item."""
    @property
    def pk3_path(self) -> str:
        """The archive, e.g. ``"pak00.pk3"``, or the directory, e.g. ``"baseq3"``.

        For a workshop item it is the id and the file name, e.g. ``"123456789/map-charon3dm12.pk3"``.
        """
    @property
    def workshop_id(self) -> int | None:
        """The id of the workshop item, if the file comes from one."""
    @property
    def has_aas(self) -> bool:
        """Whether the bot file of the map, as the game uses it, comes from here.

        Only set for the entries of :attr:`MapInfo.sources`.
        """
    @property
    def has_levelshot(self) -> bool:
        """Whether the levelshot picture of the map comes from here."""
    @property
    def has_preview(self) -> bool:
        """Whether the picture for the map-end vote comes from here."""

@final
class ArenaInfo:
    """One arena block of a map, as a ``.arena`` file or ``arenas.txt`` has it.

    .. shinqlx-only::
    """

    @property
    def map(self) -> str:
        """The short name of the map the block is for."""
    @property
    def longname(self) -> str | None:
        """The long name of the block, if it has one."""
    @property
    def author(self) -> str | None:
        """The author of the block, if it has one."""
    @property
    def author2(self) -> str | None:
        """The second author line of the block, if it has one."""
    @property
    def gametypes(self) -> tuple[GameTypes, ...]:
        """The game types the block names that the game understands, without repeats."""
    @property
    def type_tokens(self) -> tuple[str, ...]:
        """All tokens of the ``type`` value as written."""
    @property
    def fraglimit(self) -> int | None:
        """The frag limit of the block, if it has one."""
    @property
    def timelimit(self) -> int | None:
        """The time limit of the block, if it has one."""
    @property
    def capturelimit(self) -> int | None:
        """The capture limit of the block, if it has one."""
    @property
    def raw(self) -> Mapping[str, str]:
        """Every key of the block as written, as a read-only mapping."""
    @property
    def source(self) -> MapSource | None:
        """The file the block comes from, if known."""

@final
class MapInfo:
    """Everything known about an installed map.

    .. shinqlx-only::

    The texts of the BSP are more binding than those of an arena block; the game types come from the first arena
    block. They can contain colour codes, see :meth:`Plugin.clean_text`.
    """

    @property
    def name(self) -> str:
        """The name as the archive spells it."""
    @property
    def longname(self) -> str:
        """The long name, e.g. ``"Campgrounds"``; the name of the map if no file has one."""
    @property
    def author(self) -> str | None:
        """The author of the map, if a file names one."""
    @property
    def author2(self) -> str | None:
        """The second author line of the map, if a file has one."""
    @property
    def gametypes(self) -> tuple[GameTypes, ...]:
        """The game types the map runs in: those of the first arena block, every game type for a map without one."""
    @property
    def type_tokens(self) -> tuple[str, ...]:
        """The ``type`` tokens of the first arena block as written, including the ones the game ignores."""
    @property
    def arenas(self) -> tuple[ArenaInfo, ...]:
        """All arena blocks of the map, the most important first.

        A map without an arena block has an empty tuple, which a plugin tests with ``len(info.arenas) == 0``.
        """
    @property
    def sources(self) -> tuple[MapSource, ...]:
        """The archives that contain the BSP of the map, the most important first."""
    @property
    def workshop_ids(self) -> tuple[int, ...]:
        """The ids of the workshop items that bring the map, the most important first; empty for a base game map.

        Several items can bring a map of the same name, possibly with different contents. The engine reads the map from
        the item that was mounted last, so the order here only says which item :meth:`mount` tries first: the one with
        the highest id. A map of the base game is always read from the base game.
        """
    @property
    def items(self) -> tuple[WorkshopItem, ...]:
        """The workshop items that bring the map, the most important first; empty for a base game map.

        The order is that of :attr:`workshop_ids`.
        """
    @property
    def mounted(self) -> bool:
        """Whether the engine can load the map now.

        That is the case if the map comes from the base game or one of its workshop items is mounted. The answer follows
        the table of mounted items (:func:`mounted_workshop_items`) at the time of the call, not the time of the scan.
        """
    def mount(self) -> bool:
        """Makes the map loadable by mounting the first of its items that can be mounted.

        Nothing happens if the engine can load the map already. An item that is not installed is only requested from
        Steam, so it does not count. Call it from the main thread of the server, see :func:`mount_workshop_item`.

        :return: ``True`` if the engine can load the map now.
        """
    @property
    def has_levelshot(self) -> bool:
        """Whether a levelshot picture exists for the map."""
    @property
    def has_preview(self) -> bool:
        """Whether a picture for the map-end vote exists for the map."""
    @property
    def has_aas(self) -> bool:
        """Whether the bot file ``maps/<name>.aas`` exists, without which the map has no bot support."""

@final
class WorkshopItem:
    """A workshop item of the Steam workshop, known by its id, whether it is mounted or only on the disk.

    .. shinqlx-only::

    It holds nothing but the id, every property reads the engine or the maps catalog when it is asked, and two items
    with the same id are equal and have the same hash. It is a convenient way to use :func:`mount_workshop_item`,
    :func:`unmount_workshop_item` and :func:`mounted_workshop_items`; :attr:`MapInfo.items` returns the items of a map.
    """

    def __new__(cls, item_id: int) -> Self: ...
    @property
    def id(self) -> int:
        """The id of the item."""
    @property
    def mounted(self) -> bool:
        """Whether the engine has the item mounted now."""
    @property
    def maps(self) -> tuple[MapInfo, ...]:
        """The maps of the catalog that the item brings, sorted by name; empty if the item has none or the first scan
        has not finished.

        An item with sounds or pictures only has no maps, and the catalog does not know it, so this says nothing about
        whether it is installed.
        """
    def mount(self) -> bool:
        """Mounts the item, see :func:`mount_workshop_item`."""
    def unmount(self) -> bool:
        """Takes the item out of the table of mounted items, see :func:`unmount_workshop_item`."""

@final
class FactoryInfo:
    """A factory of a ``.factories`` file: a game type with changed settings.

    .. shinqlx-only::
    """

    @property
    def id(self) -> Factories | str:
        """The id that ``map <name> <id>`` takes.

        It is a member of :class:`Factories` for a factory of the base game, otherwise the string of the file.
        """
    @property
    def title(self) -> str | None:
        """The title of the factory, if it has one."""
    @property
    def author(self) -> str | None:
        """The author of the factory, if it has one."""
    @property
    def description(self) -> str | None:
        """The description of the factory, if it has one."""
    @property
    def basegt(self) -> GameTypes | str | None:
        """The game type the factory is based on.

        It is a member of :class:`GameTypes` if the game knows it, otherwise the string of the file.
        """
    @property
    def cvars(self) -> Mapping[str, str]:
        """The cvars the factory sets, as a read-only mapping."""
    @property
    def source(self) -> MapSource | None:
        """The file the factory comes from, if known."""

@final
class PlayerInfo(tuple):
    """Information about a player, such as the name, the client ID and the SteamID."""

    def __new__(cls, tuple: builtins.tuple[int, str, int, str, int, int, int]) -> Self: ...
    @property
    def client_id(self) -> int:
        """The player's client ID."""
    @property
    def name(self) -> str:
        """The player's name."""
    @property
    def connection_state(self) -> int:
        """The player's connection state, see :ref:`connection_states`."""
    @property
    def userinfo(self) -> str:
        """The player's userinfo."""
    @property
    def steam_id(self) -> int:
        """The player's 64-bit representation of the SteamID."""
    @property
    def team(self) -> int:
        """The player's team, see :ref:`teams`."""
    @property
    def privileges(self) -> int:
        """The player's privileges, see :ref:`privileges`."""

@final
class PlayerState(tuple):
    """Information about a player's state in the game."""

    is_alive: bool
    """Whether the player is alive."""
    position: Vector3
    """The player's position."""
    velocity: Vector3
    """The player's velocity."""
    health: int
    """The player's health."""
    armor: int
    """The player's armor."""
    noclip: bool
    """Whether the player has noclip."""
    weapon: int
    """The weapon the player is currently using."""
    weapons: Weapons
    """The player's weapons."""
    ammo: Weapons
    """The player's ammo."""
    powerups: Powerups
    """The player's powerups."""
    holdable: Holdable
    """The player's holdable item."""
    flight: Flight
    """The flight parameters."""
    is_chatting: bool
    """.. shinqlx-only::

    Whether the player is currently chatting."""
    is_frozen: bool
    """Whether the player is frozen (Freeze Tag)."""

@final
class PlayerStats(tuple):
    """A player's score and some basic stats."""

    score: int
    """The player's primary score."""
    kills: int
    """The player's number of kills."""
    deaths: int
    """The player's number of deaths."""
    damage_dealt: int
    """The player's total damage dealt."""
    damage_taken: int
    """The player's total damage taken."""
    time: int
    """The time in milliseconds the player has been on a team since the game started."""
    ping: int
    """The player's ping."""

def player_info(client_id: int) -> PlayerInfo | None:
    """Returns a :class:`PlayerInfo` with information about a player by ID.

    :param int client_id: The ``client_id`` to retrieve the information from.
    :return: The :class:`PlayerInfo` for the given player, or ``None`` if no player could be found.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def players_info() -> Iterable[PlayerInfo]:
    """Returns a list with the :class:`PlayerInfo` of all the players on the server.

    :return: A list with information about all the players on the server.
    """

def get_userinfo(client_id: int) -> str | None:
    """Returns a string with a player's userinfo.

    :param int client_id: The ``client_id`` to retrieve the userinfo from.
    :return: The userinfo string for the given player, or ``None`` if no player could be found.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def send_server_command(client_id: int | None, cmd: str) -> bool | None:
    """Sends a server command to either one specific client or all the clients.

    The server takes a ``%`` for a printf placeholder and does not show such text. In commands that show text
    (``print``, ``chat``, ``tchat`` and ``cp``), every ``%`` is therefore replaced by the full width percent sign
    U+FF05. This also applies to everything that ends up here, such as ``Plugin.msg``, ``Player.tell``
    and ``Plugin.center_print``.

    :param int | None client_id: The (optional) ``client_id`` to send the server command to. If ``None``, the server
        command is sent to all players.
    :param str cmd: The server command to send.
    :return: ``False`` if the client for the ``client_id`` is not an active player, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not ``None`` and not in the range between ``0`` and ``sv_maxclients``.
    """

def client_command(client_id: int, cmd: str) -> bool | None:
    """Tells the server to process a command from a specific client.

    :param int client_id: The ``client_id`` to send the client command to.
    :param str cmd: The client command to send.
    :return: ``False`` if the client for the ``client_id`` is not an active player, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def console_command(cmd: str) -> None:
    """Executes a command as if it was executed from the server console.

    :param str cmd: The command to execute.
    """

def get_cvar(cvar: str) -> str | None:
    """Gets a cvar.

    :param str cvar: The name of the cvar to get.
    :return: The cvar string, or ``None`` if the cvar is not set.
    """

def set_cvar(cvar: str, value: str, flags: SupportsIndex | None = ...) -> bool:
    """Sets a cvar.

    .. seealso::
       :ref:`cvar_flags` for an explanation of the different flag values.

    :param str cvar: The name of the cvar to set.
    :param str value: The value to set the cvar to.
    :param int | None flags: The flags to set if, and only if, the cvar does not exist and has to be created.
        (default: ``None``)
    :return: ``True`` if a new cvar was created, ``False`` if an existing cvar was overwritten.
    """

def set_cvar_limit(cvar: str, value: float, min: float, max: float, flags: SupportsIndex | None = ...) -> None:
    """Sets a cvar with minimum and maximum values.

    .. seealso::
       :ref:`cvar_flags` for an explanation of the different flag values.

    :param str cvar: The name of the cvar to set.
    :param str value: The value to set the cvar to.
    :param int | float min: The minimum value of the cvar.
    :param int | float max: The maximum value of the cvar.
    :param int | None flags: The flags to set if, and only if, the cvar does not exist and has to be created.
        (default: ``None``)
    """

def kick(client_id: int, reason: str | None = None) -> None:
    """Kicks a player, optionally with a reason.

    :param int client_id: The ``client_id`` of the player to kick.
    :param str | None reason: The reason for the kick. (default: ``None``)
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def console_print(text: str) -> None:
    """Prints text on the console.

    If used during an RCON command, it is printed in the player's console.

    :param str text: The text to print.
    """

def get_configstring(config_id: SupportsIndex) -> str:
    """Gets a configstring.

    :param int config_id: The id of the configstring to get.
    :return: The value of the configstring.
    :raises ValueError: if the ``config_id`` is not between ``0`` and ``MAX_CONFIGSTRINGS`` (``1024``).
    """

def set_configstring(config_id: SupportsIndex, value: str) -> None:
    """Sets a configstring and sends it to all the players on the server.

    :param int config_id: The id of the configstring to set.
    :param str value: The value the configstring is set to.
    :raises ValueError: if the ``config_id`` is not between ``0`` and ``MAX_CONFIGSTRINGS`` (``1024``).
    """

def force_vote(_pass: bool) -> bool:
    """Forces the current vote to either fail or pass.

    :param bool _pass: Whether to pass (``True``) or fail (``False``) the vote.
    :return: ``False`` if no vote is in progress, ``True`` otherwise.
    """

def add_console_command(command: str) -> None:
    """Adds a console command that will be handled by Python code.

    :param str command: The command trigger to add.
    """

@overload
def register_handler(event: Literal["rcon"], handler: Callable[[str], bool | None] | None = ...) -> None: ...
@overload
def register_handler(
    event: Literal["client_command"],
    handler: Callable[[int, str], bool | str] | None = ...,
) -> None: ...
@overload
def register_handler(
    event: Literal["server_command"],
    handler: Callable[[int, str], bool | str] | None = ...,
) -> None: ...
@overload
def register_handler(event: Literal["new_game"], handler: Callable[[bool], bool | None] | None = ...) -> None: ...
@overload
def register_handler(
    event: Literal["set_configstring"],
    handler: Callable[[int, str], bool | None] | None = ...,
) -> None: ...
@overload
def register_handler(
    event: Literal["console_print"],
    handler: Callable[[str | None], bool | str | None] | None = ...,
) -> None: ...
@overload
def register_handler(event: Literal["frame"], handler: Callable[[], bool | None] | None = ...) -> None: ...
@overload
def register_handler(
    event: Literal["player_connect"],
    handler: Callable[[int, bool], bool | None] | None = ...,
) -> None: ...
@overload
def register_handler(
    event: Literal["player_loaded"],
    handler: Callable[[int], bool | None] | None = ...,
) -> None: ...
@overload
def register_handler(
    event: Literal["player_disconnect"],
    handler: Callable[[int, str | None], bool | None] | None = ...,
) -> None: ...
@overload
def register_handler(event: Literal["player_spawn"], handler: Callable[[int], bool | None] | None = ...) -> None: ...
@overload
def register_handler(
    event: Literal["objective"], handler: Callable[[int, str, int], bool | None] | None = ...
) -> None: ...
@overload
def register_handler(event: Literal["medal"], handler: Callable[[int, str, int], bool | None] | None = ...) -> None: ...
@overload
def register_handler(
    event: Literal["flag_status"], handler: Callable[[int, int, int | None], bool | None] | None = ...
) -> None: ...
@overload
def register_handler(
    event: Literal["weapon_fired"], handler: Callable[[int, int], bool | None] | None = ...
) -> None: ...
@overload
def register_handler(
    event: Literal["cvar_changed"], handler: Callable[[str, str, str], bool | None] | None = ...
) -> None: ...
@overload
def register_handler(
    event: Literal["item_pickup"], handler: Callable[[int, int, str], bool | None] | None = ...
) -> None: ...
@overload
def register_handler(
    event: Literal["item_touch"], handler: Callable[[int, int, str], bool | None] | None = ...
) -> None: ...
@overload
def register_handler(event: Literal["kamikaze_use"], handler: Callable[[int], bool | None] | None = ...) -> None: ...
@overload
def register_handler(
    event: Literal["kamikaze_explode"],
    handler: Callable[[int, bool], bool | None] | None = ...,
) -> None: ...
@overload
def register_handler(
    event: Literal["damage"],
    handler: Callable[[int, int | None, int, int, int], bool | None] | None = ...,
) -> None:
    """Registers the handler of an engine event.

    It can be called more than once per event, but only the last handler is used.

    :param str event: The event to register the handler for. Valid values: ``"rcon"``, ``"client_command"``,
        ``"server_command"``, ``"new_game"``, ``"set_configstring"``, ``"console_print"``, ``"frame"``,
        ``"player_connect"``, ``"player_loaded"``, ``"player_disconnect"``, ``"player_spawn"``, ``"objective"``,
        ``"medal"``, ``"flag_status"``, ``"weapon_fired"``, ``"cvar_changed"``, ``"item_pickup"``,
        ``"item_touch"``, ``"kamikaze_use"``, ``"kamikaze_explode"`` and ``"damage"``.
    :param Callable | None handler: The handler for the event. If ``None``, the handler is removed and no plugin
        gets the related events anymore. (default: ``None``)
    :raises ValueError: if the event is none of the supported values.
    :raises TypeError: if the handler is not ``None`` and not callable.
    """

def player_state(client_id: int) -> PlayerState | None:
    """Gets information about the player's state in the game.

    :param int client_id: The ``client_id`` of the player to gather the player's state from.
    :return: The :class:`PlayerState` of the player, or ``None`` if no player exists or is not valid (yet).
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def player_stats(client_id: int) -> PlayerStats | None:
    """Gets the score and some basic stats of a player.

    :param int client_id: The ``client_id`` of the player to gather the player's stats from.
    :return: The :class:`PlayerStats` of the player, or ``None`` if no player exists or is not valid (yet).
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_position(client_id: int, position: Vector3) -> bool:
    """Sets a player's position vector.

    :param int client_id: The ``client_id`` of the player.
    :param Vector3 position: The new position for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_velocity(client_id: int, velocity: Vector3) -> bool:
    """Sets a player's velocity vector.

    :param int client_id: The ``client_id`` of the player.
    :param Vector3 velocity: The new velocity for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def noclip(client_id: int, activate: bool) -> bool:
    """Sets noclip for a player.

    :param int client_id: The ``client_id`` of the player.
    :param bool activate: Whether to activate (``True``) or deactivate (``False``) it for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_health(client_id: int, health: int) -> bool:
    """Sets a player's health.

    :param int client_id: The ``client_id`` of the player.
    :param int health: The new health value.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_armor(client_id: int, armor: int) -> bool:
    """Sets a player's armor.

    :param int client_id: The ``client_id`` of the player.
    :param int armor: The new armor value.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_weapons(client_id: int, weapons: Weapons) -> bool:
    """Sets a player's weapons.

    :param int client_id: The ``client_id`` of the player.
    :param Weapons weapons: The weapons to set. Any weapon with a non-zero value is given to the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_weapon(client_id: int, weapon: int | Weapon) -> bool:
    """Sets the weapon of a player.

    .. seealso::
       :data:`WEAPONS` for the different weapon values.

    :param int client_id: The ``client_id`` of the player.
    :param int weapon: The weapon to set for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_ammo(client_id: int, ammos: Weapons) -> bool:
    """Sets a player's ammo.

    :param int client_id: The ``client_id`` of the player.
    :param Weapons ammos: The ammo values to set for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_powerups(client_id: int, powerups: Powerups) -> bool:
    """Sets a player's powerups.

    :param int client_id: The ``client_id`` of the player.
    :param Powerups powerups: The powerups to set for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_holdable(client_id: int, holdable: SupportsIndex) -> bool:
    """Sets a player's holdable item.

    :param int client_id: The ``client_id`` of the player.
    :param int holdable: The holdable to set for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def drop_holdable(client_id: int) -> bool:
    """Drops a player's holdable item.

    :param int client_id: The ``client_id`` of the player.
    :return: ``False`` if no valid player could be determined or the player does not hold a holdable item,
        ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_flight(client_id: int, flight: Flight) -> bool:
    """Sets a player's flight parameters, such as current fuel, max fuel and so on.

    :param int client_id: The ``client_id`` of the player.
    :param Flight flight: The flight values to set for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_invulnerability(client_id: int, time: int) -> bool:
    """Makes a player invulnerable for a limited time.

    :param int client_id: The ``client_id`` of the player.
    :param int time: Time in seconds the invulnerability is active.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_score(client_id: int, score: int) -> bool:
    """Sets a player's score.

    :param int client_id: The ``client_id`` of the player.
    :param int score: The new score value for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def callvote(vote: str, vote_disp: str, vote_time: int | None = ...) -> None:
    """Calls a vote as if started by the server and not a player.

    :param str vote: The vote command that is executed when the vote is passed.
    :param str vote_disp: The text that prompts the players during the voting period.
    :param int | None vote_time: The vote time. (default: ``None``)
    """

def allow_single_player(allow: bool) -> None:
    """Allows or disallows a game with a single player to go on without forfeiting, e.g. for race.

    :param bool allow: Whether to allow a single player.
    """

def player_spawn(client_id: int) -> bool:
    """Spawns a player.

    :param int client_id: The ``client_id`` of the player to spawn.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def set_privileges(client_id: int, privileges: int) -> bool:
    """Sets the privileges of a player, which does not persist.

    .. seealso::
       :ref:`privileges` for the different privilege levels.

    :param int client_id: The ``client_id`` of the player.
    :param int privileges: The new privileges for the player.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def destroy_kamikaze_timers() -> bool:
    """Removes all current kamikaze timers.

    :return: ``True``.
    """

def spawn_item(item_id: int, x: int, y: int, z: int) -> bool:
    """Spawns an item at the given coordinates.

    .. seealso::
       :func:`dev_print_items` for the different items in the current map.

    :param int item_id: The id of the item to spawn.
    :param int x: The x coordinate of the spawned item.
    :param int y: The y coordinate of the spawned item.
    :param int z: The z coordinate of the spawned item.
    :return: ``True``.
    :raises ValueError: if the ``item_id`` is not in the range between ``0`` and the maximum number of items on the
        current map and game type.
    """

def remove_dropped_items() -> bool:
    """Removes all dropped items.

    :return: ``True``.
    """

def slay_with_mod(client_id: int, mean_of_death: SupportsIndex) -> bool:
    """Kills a player in the game with a means of death.

    The player stays connected to the server.

    .. seealso::
       :ref:`means_of_death` for the different means of death.

    :param int client_id: The ``client_id`` of the player to slay.
    :param int mean_of_death: The means of death to slay the player with.
    :return: ``False`` if no valid player could be determined, ``True`` otherwise.
    :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
    """

def replace_items(item1: int | str, item2: int | str) -> bool:
    """Replaces the item of the target entities with another one.

    .. seealso::
       :func:`dev_print_items` for the different items in the current map.

    :param int | str item1: The item to be replaced, as an item id or as a classname to replace several items of the
        same classname.
    :param int | str item2: The item to replace ``item1`` with, by id or classname. If ``0``, ``item1`` is removed.
    :return: ``False`` if no valid item for ``item1`` could be determined, ``True`` otherwise.
    :raises ValueError: if ``item1`` or ``item2`` is invalid, i.e. an invalid item id or classname or of an improper
        type.
    """

def dev_print_items() -> None:
    """Prints all items and entity numbers to the server console."""

def force_weapon_respawn_time(respawn_time: int) -> bool:
    """Forces all weapons to a respawn time, overriding custom respawn times of the map.

    :param int respawn_time: The new respawn time. Must be ``0`` or greater.
    :return: ``True``.
    :raises ValueError: if ``respawn_time`` is negative.
    """

def get_targetting_entities(entity_id: int) -> list[int]:
    """Gets a list of the entities that target a given entity.

    .. shinqlx-only::

    .. seealso::
       :func:`dev_print_items` for the different items in the current map.

    :param int entity_id: The entity to determine the entities targeting it for.
    :return: The list of the ids of the entities that target the given ``entity_id``.
    """

def entities(in_use: bool = True, etype: str | EntityTypes | None = None) -> list[EntityInfo]:
    """.. shinqlx-only::

    Snapshots of the entities of the game, in the order of their numbers.

    :param bool in_use: ``True`` lists only the entities in use, ``False`` lists every slot of the entity list too.
    :param etype: Limits the list to the entities of this type, a member of :class:`EntityTypes` or its string.
    :return: The list of :class:`EntityInfo`.
    """

def remove_entity(entity_id: int) -> bool:
    """.. shinqlx-only::

    Frees an entity of the game, e.g. an item or a trigger.

    :param int entity_id: The number of the entity, from 64 on: the slots below belong to the players.
    :return: ``True`` if an entity in use was freed, ``False`` if the slot was not in use.
    :raises ValueError: if ``entity_id`` is not between 64 and 1023.
    """

def maps(gametype: str | GameTypes | None = None) -> tuple[MapInfo, ...]:
    """.. shinqlx-only::

    The installed maps, one :class:`MapInfo` per map, sorted by name.

    :param gametype: Limits the list to the maps that run in this game type, a member of :class:`GameTypes` or its
        short name, e.g. ``"ca"``. A map without an arena block runs in every game type.
    :return: The tuple of :class:`MapInfo`; empty until the first scan has finished.
    :raises ValueError: if ``gametype`` is not a short name of :class:`GameTypes`.
    """

def map_info(name: str) -> MapInfo | None:
    """.. shinqlx-only::

    The information about one map.

    The name is looked up without regard to upper and lower case, and a map has one :class:`MapInfo` however many
    archives contain it: they are all in :attr:`MapInfo.sources` and :attr:`MapInfo.arenas`.

    :param str name: The name of the map, e.g. ``"campgrounds"``.
    :return: The :class:`MapInfo`, or ``None`` if no such map is installed or the first scan has not finished.
    """

def catalog_ready() -> bool:
    """.. shinqlx-only::

    Whether a scan of the maps has finished, so that the catalog can be read.

    The ``catalog_ready`` event tells when a scan has finished. A plugin that is loaded later asks here, because it
    does not see the event of a scan that is over. The guard against map changes without a mounted item works only
    while this is ``True``.

    :return: ``True`` once the first scan has finished.
    """

def catalog_maps(gametype: str | GameTypes | None = None) -> tuple[MapInfo, ...]:
    """.. shinqlx-only::

    Every map that is installed or can be mounted from a workshop item on the disk, sorted by name.

    :func:`maps` only knows what the engine has mounted. The catalog adds the maps of all items below
    ``steamapps/workshop/content/282440`` that are not mounted, so a plugin can tell which item to mount for a map:
    :attr:`MapInfo.workshop_ids` names the items and :attr:`MapInfo.mounted` whether one of them is mounted now. The
    catalog also holds items that were left on the disk on purpose, a plugin filters by the ids it manages. It is made
    by the same scan as :func:`maps` and renewed by :func:`reload_maps`.

    :param gametype: Limits the list to the maps that run in this game type, a member of :class:`GameTypes` or its
        short name, e.g. ``"ca"``.
    :return: The tuple of :class:`MapInfo`; empty until the first scan has finished.
    :raises ValueError: if ``gametype`` is not a short name of :class:`GameTypes`.
    """

def catalog_map_info(name: str) -> MapInfo | None:
    """.. shinqlx-only::

    The information about one map of the catalog, wherever it comes from.

    :param str name: The name of the map, e.g. ``"campgrounds"``, without regard to upper and lower case.
    :return: The :class:`MapInfo`, or ``None`` if neither the engine nor a workshop item on the disk has the map or the
        first scan has not finished.
    """

def factories() -> tuple[FactoryInfo, ...]:
    """.. shinqlx-only::

    The factories of all installed ``.factories`` files, the most important first.

    :return: The tuple of :class:`FactoryInfo`; empty until the first scan has finished.
    """

def factory_info(factory_id: str | Factories) -> FactoryInfo | None:
    """.. shinqlx-only::

    The factory with an id.

    :param factory_id: The id of the factory, a member of :class:`Factories` or a string, without regard to upper and
        lower case.
    :return: The factory; if several files define the id, the most important one. ``None`` if there is none.
    """

def reload_maps() -> bool:
    """.. shinqlx-only::

    Asks for a new scan of the maps in the background and returns at once.

    The search paths of the game are read anew with the next frame, so workshop items that were installed since the
    last scan are found; the old information stays valid until the new one is ready. A request while a scan is running
    is answered when it has finished.

    :return: ``True`` if the scan was requested, ``False`` if the search paths of the game are not known yet.
    """

def mounted_workshop_items() -> tuple[int, ...]:
    """.. shinqlx-only::

    The ids of the workshop items that the engine has mounted, in the order of its table.

    This is the table the engine builds its search path from, not the list in ``workshop.txt``. It holds the items of
    that list, the ones mounted later with ``steam_downloadugc`` and the one of the running map. Call it from the main
    thread of the server, i.e. from event handlers, commands, :func:`delay` or :func:`next_frame`.

    :return: The ids; empty if the table of the engine was not found.
    """

def mount_workshop_item(item_id: int) -> bool:
    """.. shinqlx-only::

    Mounts a workshop item that is installed, which restarts the file system of the engine. Fails without a command
    while all slots of the engine's table are taken, because the restart would not bring the item in either.

    This runs ``steam_downloadugc`` for the item and reports whether it is in the table of the engine afterwards. It
    takes a fraction of a second for an installed item and nothing for one that is mounted already. An item that is not
    installed is only requested from Steam, which downloads it in the background, so the result is ``False``. The maps
    catalog does not learn of such a download by itself; call :func:`reload_maps` once the item has arrived. Call it
    from the main thread of the server, e.g. in a handler of the ``map_change_attempt`` event.

    :param item_id: The id of the workshop item.
    :return: ``True`` if the item is mounted, ``False`` if it is not or the table of the engine was not found.
    """

def unmount_workshop_item(item_id: int) -> bool:
    """.. shinqlx-only::

    Takes a workshop item out of the engine's table of mounted items.

    The files of the item stay where they are, and the items behind it in the table move up, because the engine reads
    the table only up to the first free slot. The item leaves the search path with the next restart of the file system
    of the engine, which happens with every ``map`` and whenever the engine mounts an item, e.g. with
    ``steam_downloadugc`` for an installed one. The map that the engine loads next must come from an item that is
    mounted at that time (or from the base game), otherwise the engine stops the server with an error. The running map
    may lose its item before a ``map`` to another one. Mount the item of the next map in a handler of the
    ``map_change_attempt`` event, which goes off before the engine looks for the map. Call it from the main thread
    of the server.

    :param item_id: The id of the workshop item.
    :return: ``True`` if the item was in the table, ``False`` if it was not or the table was not found.
    """

def demo_status() -> DemoStatus:
    """.. shinqlx-only::

    .. cargo-feature:: demo-recording

    What the recorder is doing.
    """

def recordings() -> tuple[Recording, ...]:
    """.. shinqlx-only::

    .. cargo-feature:: demo-recording

    All recordings, the oldest first, the running one included.

    :raises OSError: if the directory of the recordings cannot be read.
    """

def recording(name: str) -> Recording | None:
    """.. shinqlx-only::

    .. cargo-feature:: demo-recording

    The recording of a name.

    :param str name: The file name without ``.dm_sqx``, as :attr:`Recording.name` returns it.
    :return: The recording, or ``None`` if there is none of this name.
    """

def request_demo(name: str | None = None, *, requested_by: int | None = None, reason: str = "") -> Recording | None:
    """.. shinqlx-only::

    .. cargo-feature:: demo-recording

    Asks to keep a recording.

    Without a name this is the running recording if a match is counting down, is being played or was played in it,
    otherwise the last one with a match, so a request in the warmup after a match means that match. If no recording
    holds a match, it is the running one. Each requester has one request per recording, a new one replaces it.

    :param str name: The name of the recording.
    :param int requested_by: The SteamID of the player who asks.
    :param str reason: Why, for whoever looks at the recording.
    :return: The recording with the request, or ``None`` if there is no such recording.
    :raises OSError: if the request cannot be stored.
    """

def export_demo(
    name: str,
    directory: str | PathLike[str],
    *,
    steam_ids: Iterable[int] | None = None,
    include_private: bool = True,
) -> tuple[ExportedDemo, ...]:
    """.. shinqlx-only::

    .. cargo-feature:: demo-recording

    Writes demos (``.dm_91``) of a recording into a directory, which is created if needed.

    There is one demo for each stay of each player in the game. This takes seconds, so it raises on the game thread;
    call it from a function decorated with :func:`thread`. Existing files are never overwritten, and a failure leaves
    no new files behind. Cleaning up the directory is the task of the plugin.

    :param str name: The name of the recording.
    :param directory: The folder for the demos.
    :type directory: str | os.PathLike
    :param steam_ids: Limits the demos to these players.
    :type steam_ids: Iterable[int] | None
    :param bool include_private: Whether the demos contain team chat and tells. Messages that a server plugin sends to
        a single player stay in them either way.
    :return: The new demos with the player whose view each one shows.
    :raises FileNotFoundError: if there is no such recording.
    :raises FileExistsError: if one of the demos exists already.
    :raises OSError: if the directory cannot be written.
    :raises RuntimeError: on the game thread, if the recording cannot be converted, or in a build without the feature.
    """

def move_entity(entity_id: int, x: float, y: float, z: float) -> bool:
    """.. shinqlx-only::

    Puts an entity at a standstill at a new position, e.g. an item or a trigger.

    The engine is told about it, so that the entity is found there. Like :func:`remove_entity`, it leaves the slots of
    the players alone: they move with :attr:`Player.location`.

    :param int entity_id: The number of the entity, from 64 on.
    :param float x: The new x coordinate.
    :param float y: The new y coordinate.
    :param float z: The new z coordinate.
    :return: ``True`` if an entity in use was moved, ``False`` if the slot was not in use or the engine could not be
        told.
    :raises ValueError: if ``entity_id`` is not between 64 and 1023, or a coordinate is not a finite number.
    """

# BEGIN spawn_entity (generated from entity_classes.rs, see its test)
_SpawnValue: TypeAlias = str | int | float

class _CommonSpawnKeys(TypedDict, total=False):
    origin: _SpawnValue
    angle: _SpawnValue
    angles: _SpawnValue
    spawnflags: int
    target: _SpawnValue
    targetname: _SpawnValue
    model: _SpawnValue
    model2: _SpawnValue
    team: _SpawnValue
    speed: _SpawnValue
    message: _SpawnValue
    wait: _SpawnValue
    random: _SpawnValue
    count: _SpawnValue
    health: _SpawnValue
    light: _SpawnValue
    dmg: _SpawnValue
    gametype: _SpawnValue
    not_gametype: _SpawnValue
    notfree: _SpawnValue
    notteam: _SpawnValue
    notsingle: _SpawnValue
    notbot: _SpawnValue
    nohumans: _SpawnValue
    nobots: _SpawnValue
    targetShaderName: _SpawnValue
    targetShaderNewName: _SpawnValue

class _AdvertisementKeys(_CommonSpawnKeys, total=False):
    cellId: _SpawnValue
    color: _SpawnValue

class _FuncBobbingKeys(_CommonSpawnKeys, total=False):
    color: _SpawnValue
    height: _SpawnValue
    noise: _SpawnValue
    phase: _SpawnValue

class _FuncButtonKeys(_CommonSpawnKeys, total=False):
    color: _SpawnValue
    lip: _SpawnValue

class _FuncDoorKeys(_CommonSpawnKeys, total=False):
    color: _SpawnValue
    endsound: _SpawnValue
    lip: _SpawnValue
    startsound: _SpawnValue

class _FuncPendulumKeys(_CommonSpawnKeys, total=False):
    color: _SpawnValue
    noise: _SpawnValue
    phase: _SpawnValue

class _FuncPlatKeys(_CommonSpawnKeys, total=False):
    color: _SpawnValue
    height: _SpawnValue
    lip: _SpawnValue

class _FuncRotatingKeys(_CommonSpawnKeys, total=False):
    color: _SpawnValue
    noise: _SpawnValue

class _FuncStaticKeys(_CommonSpawnKeys, total=False):
    color: _SpawnValue

class _FuncTrainKeys(_CommonSpawnKeys, total=False):
    color: _SpawnValue

class _InfoCampKeys(_CommonSpawnKeys, total=False):
    range: _SpawnValue
    weight: _SpawnValue

class _InfoTourPointKeys(_CommonSpawnKeys, total=False):
    cvar: _SpawnValue
    cvarValue: _SpawnValue
    ignorePlayerLocation: _SpawnValue
    printChatTextTime: _SpawnValue
    radius: _SpawnValue
    tourPointTarget: _SpawnValue
    tourPointTargetName: _SpawnValue

class _ItemBotroamKeys(_CommonSpawnKeys, total=False):
    weight: _SpawnValue

class _MiscPortalCameraKeys(_CommonSpawnKeys, total=False):
    roll: _SpawnValue

class _TargetDelayKeys(_CommonSpawnKeys, total=False):
    delay: _SpawnValue

class _TargetSpeakerKeys(_CommonSpawnKeys, total=False):
    noise: _SpawnValue

class _TargetCvarKeys(_CommonSpawnKeys, total=False):
    cvar: _SpawnValue
    cvarValue: _SpawnValue

class _TeamDomPointKeys(_CommonSpawnKeys, total=False):
    identifier: _SpawnValue

@overload
def spawn_entity(
    classname: Literal["advertisement"],
    keys: _AdvertisementKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_pack"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_bfg"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_belt"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_hmg"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_bullets"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_cells"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_grenades"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_lightning"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_nails"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_mines"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_rockets"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_shells"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["ammo_slugs"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_bobbing"],
    keys: _FuncBobbingKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_button"],
    keys: _FuncButtonKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_door"],
    keys: _FuncDoorKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_pendulum"],
    keys: _FuncPendulumKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_plat"],
    keys: _FuncPlatKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_rotating"],
    keys: _FuncRotatingKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_static"],
    keys: _FuncStaticKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_timer"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["func_train"],
    keys: _FuncTrainKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["holdable_invulnerability"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["holdable_kamikaze"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["holdable_medkit"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["holdable_teleporter"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["info_camp"],
    keys: _InfoCampKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["info_tour_point"],
    keys: _InfoTourPointKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["info_notnull"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["info_null"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["info_player_deathmatch"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["info_player_intermission"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["info_player_start"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_armor_body"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_armor_combat"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_armor_jacket"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_armor_shard"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_botroam"],
    keys: _ItemBotroamKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_enviro"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_flight"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_haste"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_health"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_health_large"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_health_mega"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_health_small"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_key_silver"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_key_gold"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_key_master"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_invis"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_quad"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_regen"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["misc_portal_camera"],
    keys: _MiscPortalCameraKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["misc_portal_surface"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["misc_teleporter_dest"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["path_corner"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_scout"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_guard"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_doubler"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["item_ammoregen"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["race_point"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["shooter_grenade"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["shooter_plasma"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["shooter_rocket"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_delay"],
    keys: _TargetDelayKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_give"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_kill"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_location"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_position"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_print"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_push"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_relay"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_remove_powerups"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_score"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_speaker"],
    keys: _TargetSpeakerKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_teleporter"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["target_cvar"],
    keys: _TargetCvarKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_dom_point"],
    keys: _TeamDomPointKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_blueobelisk"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_CTF_blueflag"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_CTF_blueplayer"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_CTF_bluespawn"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_CTF_neutralflag"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_CTF_redflag"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_CTF_redplayer"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_CTF_redspawn"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_neutralobelisk"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["team_redobelisk"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["trigger_always"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["trigger_hurt"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["trigger_multiple"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["trigger_push"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["trigger_teleport"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_bfg"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_chaingun"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_gauntlet"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_grapplinghook"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_grenadelauncher"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_lightning"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_machinegun"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_nailgun"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_plasmagun"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_prox_launcher"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_railgun"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_rocketlauncher"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_shotgun"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: Literal["weapon_hmg"],
    keys: _CommonSpawnKeys | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None: ...
@overload
def spawn_entity(
    classname: str,
    keys: dict[str, _SpawnValue] | None = None,
    *,
    strict: bool = True,
) -> EntityInfo | None:
    """Spawns an entity of the game like the entity string of a map does.

    .. shinqlx-only::

    Such an entity is e.g. an item, a trigger or an ``info_notnull`` marker. The game reads the keys as a map has
    them, so ``origin`` is a string like ``"0 0 100"``.

    .. code-block:: python

       armor = shinqlx.spawn_entity("item_armor_body", {"origin": "100 200 300"})

    The type stubs have one overload per entity class of the map editor, with the keys of the class, so an editor
    completes the keys; a classname that is not in the list is accepted with any keys.

    Call it from the events of the game, not from another thread. Some entities finish their set-up in the next frame:
    an item still has the type ``general`` in the returned snapshot and is an ``item`` after that.

    :param str classname: The classname of the entity, e.g. ``"item_health_large"``.
    :param dict keys: The keys of the entity; the values are turned into strings. At most 63 keys fit, with 4000
        characters together.
    :param bool strict: For a classname of the map editor, refuse a key that the class does not read, e.g. a typo.
        A classname that is not known takes any keys.
    :return: The snapshot of the new entity, or ``None`` if the game did not create one, e.g. because it has no spawn
        function for ``classname``, the keys do not fit or the entity is not meant for the game type.
    :raises ValueError: if ``classname`` is empty, ``classname`` is also a key, a string has a NUL character, or
        ``strict`` refuses a key.
    """

# END spawn_entity
def set_cvar_once(name: str, value: str, flags: SupportsIndex = ...) -> bool:
    """Sets a cvar if no cvar is already set.

    .. seealso::
       :ref:`cvar_flags` for an explanation of the different flag values.

    :param str name: The name of the cvar to set.
    :param str value: The value to set the cvar to.
    :param int | None flags: The flags to set if, and only if, the cvar does not exist and has to be created.
        (default: ``None``)
    :return: ``True`` if a new cvar was created, ``False`` if an existing cvar was left unchanged.
    """

def set_cvar_limit_once(
    name: str,
    value: float,
    minimum: float,
    maximum: float,
    flags: SupportsIndex = ...,
) -> bool:
    """Sets a cvar with minimum and maximum values if no cvar is already set.

    .. seealso::
       :ref:`cvar_flags` for an explanation of the different flag values.

    :param str name: The name of the cvar to set.
    :param str value: The value to set the cvar to.
    :param int | float minimum: The minimum value of the cvar.
    :param int | float maximum: The maximum value of the cvar.
    :param int | None flags: The flags to set if, and only if, the cvar does not exist and has to be created.
        (default: ``None``)
    :return: ``True`` if a new cvar was created, ``False`` if an existing cvar was left unchanged.
    """

import sys
from collections.abc import Iterable
from typing import Literal, SupportsIndex, TypedDict, final

import shinqlx
from typing_extensions import Self, disjoint_base

from ._commands import AbstractChannel, ReplyKwargs
from ._shinqlx import (
    Flight,
    Holdable,
    PlayerInfo,
    PlayerState,
    PlayerStats,
    Powerups,
    Privileges,
    Teams,
    Vector3,
    Weapon,
    Weapons,
)

if sys.version_info >= (3, 11):
    from typing import NotRequired, Unpack
else:
    from typing_extensions import NotRequired, Unpack

class Vector3Kwargs(TypedDict):
    x: NotRequired[float]
    y: NotRequired[float]
    z: NotRequired[float]

class WeaponsKwargs(TypedDict):
    g: NotRequired[bool | int]
    mg: NotRequired[bool | int]
    sg: NotRequired[bool | int]
    gl: NotRequired[bool | int]
    rl: NotRequired[bool | int]
    lg: NotRequired[bool | int]
    rg: NotRequired[bool | int]
    pg: NotRequired[bool | int]
    bfg: NotRequired[bool | int]
    gh: NotRequired[bool | int]
    ng: NotRequired[bool | int]
    pl: NotRequired[bool | int]
    cg: NotRequired[bool | int]
    hmg: NotRequired[bool | int]
    hands: NotRequired[bool | int]

class AmmoKwargs(TypedDict):
    g: NotRequired[int]
    mg: NotRequired[int]
    sg: NotRequired[int]
    gl: NotRequired[int]
    rl: NotRequired[int]
    lg: NotRequired[int]
    rg: NotRequired[int]
    pg: NotRequired[int]
    bfg: NotRequired[int]
    gh: NotRequired[int]
    ng: NotRequired[int]
    pl: NotRequired[int]
    cg: NotRequired[int]
    hmg: NotRequired[int]
    hands: NotRequired[int]

class PowerupsKwargs(TypedDict):
    quad: NotRequired[str | float]
    battlesuit: NotRequired[str | float]
    haste: NotRequired[str | float]
    invisibility: NotRequired[str | float]
    regeneration: NotRequired[str | float]
    invulnerability: NotRequired[str | float]

class FlightKwargs(TypedDict):
    fuel: NotRequired[int]
    max_fuel: NotRequired[int]
    thrust: NotRequired[int]
    refuel: NotRequired[int]

class NonexistentPlayerError(Exception):
    """An exception that is raised when a player that disconnected is being used as if the player were still present."""

@disjoint_base
class Player:
    """A class that represents a player on the server.

    Attributes are all the values from when the class was instantiated. This means for instance if a player is on the
    blue team when you check, but then moves to red, it will still be blue when you check a second time. To update it,
    use :meth:`~.Player.update`. Note that if you update it and the player has disconnected, it will raise a
    :exc:`NonexistentPlayerError` exception.

    :param int client_id: the ``client_id`` of the player
    :param PlayerInfo | None info: the player's pre-determined player info. (default: ``None``)
    """

    @classmethod
    def all_players(cls) -> list[Player]:
        """Retrieve all players.

        :return: a list of all players currently connected.
        """

    _valid: bool
    _id: int
    _info: PlayerInfo | None
    _userinfo: shinqlx.UserInfo | None
    _steam_id = int
    _name: str

    def __new__(cls, client_id: int, info: PlayerInfo | None = ...) -> Self: ...
    def __contains__(self, key: str, /) -> bool: ...
    def __getitem__(self, key: str, /) -> str: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...
    def update(self) -> None:
        """Update the player information with the latest data. If the player disconnected it will raise an exception
        and invalidates a player.

        The player's name and Steam ID can still be accessed after being invalidated, but anything else will make it
        throw an exception too.

        :raises NonexistentPlayerError: if the player has become invalid.
        """

    def _invalidate(self, e: str = ...) -> None: ...
    @property
    def cvars(self) -> dict[str, str | int]:
        """The cvars the player has set."""

    @cvars.setter
    def cvars(self, new_cvars: dict[str, str | int]) -> None: ...
    @property
    def steam_id(self) -> int:
        """The ``steam_id`` of the player. **Read-only**."""

    @property
    def id(self) -> int:
        """The ``id`` on the server of the player. **Read-only**."""

    @property
    def ip(self) -> str:
        """The ip of the player. **Read-only**."""

    @property
    def clan(self) -> str:
        """The clan of the player."""

    @clan.setter
    def clan(self, tag: str) -> None: ...
    @property
    def name(self) -> str:
        """The name of the player."""

    @name.setter
    def name(self, value: str) -> None: ...
    @property
    def clean_name(self) -> str:
        """The cleaned name of the player, stripped by color codes. **Read-only**."""

    @property
    def qport(self) -> int:
        """The port the player is connecting from. **Read-only**."""

    @property
    def team(self) -> Literal["free", "red", "blue", "spectator"]:
        """The team of the player. Can be set to the name of a team or a member of :class:`Teams`, e.g.
        ``player.team = Teams.RED``.
        """

    @team.setter
    def team(self, new_team: Literal["free", "red", "blue", "spectator"] | Teams) -> None: ...
    @property
    def colors(self) -> tuple[float, float]:
        """The values of ``color1`` and ``color2`` in the player's :attr:`~.Player.cvars`. Assign two integers to
        change them.
        """

    @colors.setter
    def colors(self, value: tuple[int, int]) -> None: ...
    @property
    def model(self) -> str:
        """The model of the player."""

    @model.setter
    def model(self, value: str) -> None: ...
    @property
    def headmodel(self) -> str:
        """The headmodel of the player."""

    @headmodel.setter
    def headmodel(self, value: str) -> None: ...
    @property
    def handicap(self) -> str:
        """The handicap of the player. Assign a number or its text."""

    @handicap.setter
    def handicap(self, value: str | int) -> None: ...
    @property
    def autohop(self) -> int:
        """The autohop setting of the player."""

    @autohop.setter
    def autohop(self, value: bool | int | str) -> None: ...
    @property
    def autoaction(self) -> int:
        """The autoaction setting of the player."""

    @autoaction.setter
    def autoaction(self, value: int | str) -> None: ...
    @property
    def predictitems(self) -> int:
        """The predictitems setting of the player."""

    @predictitems.setter
    def predictitems(self, value: bool | int | str) -> None: ...
    @property
    def connection_state(
        self,
    ) -> Literal["free", "zombie", "connected", "primed", "active"]:
        """The connection state of the player. To check that a player is in the game, compare with ``"active"``.

        .. seealso::
           :ref:`connection_states` for the different connection states.
        """

    @property
    def state(self) -> PlayerState | None:
        """The :class:`PlayerState` of the player. **Read-only**."""

    @property
    def privileges(self) -> Literal["mod", "admin", "root", "banned"] | None:
        """The privileges of the player, ``None`` without any. Can be set to the name of a privilege level or a member
        of :class:`Privileges`.
        """

    @privileges.setter
    def privileges(self, value: Literal["none", "mod", "admin"] | Privileges | None) -> None: ...
    @property
    def country(self) -> str:
        """The country of the player."""

    @country.setter
    def country(self, value: str) -> None: ...
    @property
    def valid(self) -> bool:
        """Whether the player is valid. **Read-only**."""

    @property
    def stats(self) -> PlayerStats | None:
        """The player's stats. **Read-only**."""

    @property
    def ping(self) -> int:
        """The player's current ping. **Read-only**."""

    @property
    def is_bot(self) -> bool:
        """Whether the player is a bot of the server. **Read-only**.

        .. shinqlx-only::
        """

    @property
    def permission(self) -> int:
        """The permission level of the player, 0 to 5. **Read-only**.

        The owner of the server has 5, a player that nobody gave a level 0. The level comes from the database
        of the plugins, so it is 0 for everybody while there is none.

        .. shinqlx-only::
        """

    def position(self, reset: bool = ..., **kwargs: Unpack[Vector3Kwargs]) -> Vector3 | bool:
        """Gather or set the player's position.

        .. note::
           Kept for compatibility with minqlx. Prefer the property :attr:`~.Player.location`, which reads and
           writes the same value and always has one type.

        When called without any arguments, it returns the current position of the player.

        When ``reset`` is set to ``True``, the player position is set to `0` for any coordinates that were not
        provided. Otherwise the current position coordinates are used to position the player.

        :param bool reset: Whether to reset the player's position. (default: ``False``)
        :param float x: The x-coordinate to set the player to. Keyword-only argument.
        :param float y: The y-coordinate to set the player to. Keyword-only argument.
        :param float z: The z-coordinate to set the player to. Keyword-only argument.
        :return:
           When called without any arguments, the current position of the player is returned.
           Otherwise returns ``False`` if the player is no longer valid, ``True`` otherwise.
        """

    def velocity(self, reset: bool = ..., **kwargs: Unpack[Vector3Kwargs]) -> bool | Vector3:
        """Gather or set the player's velocity.

        .. note::
           Kept for compatibility with minqlx. Prefer the property :attr:`~.Player.speed`, which reads and
           writes the same value and always has one type.

        When called without any arguments, it returns the current velocity of the player.

        When ``reset`` is set to ``True``, the player's velocity is set to `0` for any coordinates that were not
        provided. Otherwise the current velocity coordinates are used to set the player's velocity.

        :param bool reset: Whether to reset the player's velocity. (default: ``False``)
        :param float x: The x-coordinate to set the player's velocity. Keyword-only argument.
        :param float y: The y-coordinate to set the player's velocity. Keyword-only argument.
        :param float z: The z-coordinate to set the player's velocity. Keyword-only argument.
        :return:
           When called without any arguments, the current velocity of the player is returned.
           Otherwise returns ``False`` if the player is no longer valid, ``True`` otherwise.
        """

    def weapons(self, reset: bool = ..., **kwargs: Unpack[WeaponsKwargs]) -> bool | Weapons:
        """Gather or set the player's weapons.

        .. note::
           Kept for compatibility with minqlx. Prefer the property :attr:`~.Player.weapon_loadout`, which reads and
           writes the same value and always has one type.

        When called without any arguments, it returns the current weapons of the player.

        When ``reset`` is set to ``True``, the player's weapons are reset for any weapon not provided. Otherwise the
        current weapons the player is holding will be used as a basis.

        :param bool reset: Whether to reset player's weapons. (default: ``False``)
        :param bool g: Gauntlet. Keyword-only argument.
        :param bool mg: Machine-gun. Keyword-only argument.
        :param bool sg: Shotgun. Keyword-only argument.
        :param bool gl: Grenade launcher. Keyword-only argument.
        :param bool rl: Rocket launcher. Keyword-only argument.
        :param bool lg: Lightning gun. Keyword-only argument.
        :param bool rg: Railgun. Keyword-only argument.
        :param bool pg: Plasma gun. Keyword-only argument.
        :param bool bfg: BFG. Keyword-only argument.
        :param bool gh: Grappling hook. Keyword-only argument.
        :param bool ng: Nailgun. Keyword-only argument.
        :param bool pl: Proximity-mine launcher. Keyword-only argument.
        :param bool cg: Chaingun. Keyword-only argument.
        :param bool hmg: Heavy machinegun. Keyword-only argument.
        :param bool hands: Hands. Keyword-only argument.
        :return:
           When called without any arguments, the current weapons of the player are returned.
           Otherwise returns ``False`` if the player is no longer valid, ``True`` otherwise.
        """

    def weapon(
        self,
        new_weapon: (
            Literal[
                1,
                2,
                3,
                4,
                5,
                6,
                7,
                8,
                9,
                10,
                11,
                12,
                13,
                14,
                15,
                "g",
                "mg",
                "sg",
                "gl",
                "rl",
                "lg",
                "rg",
                "pg",
                "bfg",
                "gh",
                "ng",
                "pl",
                "cg",
                "hmg",
                "hands",
            ]
            | Weapon
            | None
        ) = ...,
    ) -> bool | Literal[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]:
        """Gather or set the player's currently held weapon.

        When called without any arguments, it returns the weapon the player is currently holding.

        When ``new_weapon`` is provided, the player's weapon is switched.

        .. seealso::
           :class:`Weapon` and :data:`WEAPONS <shinqlx.WEAPONS>` for the different weapon integer and string values.

        :param int | str | Weapon new_weapon: The new weapons to switch to.
        :return:
           When called without any arguments, the currently held weapon of the player is returned.
           Otherwise returns ``False`` if the player is no longer valid, ``True`` otherwise.
        """

    def ammo(self, reset: bool = ..., **kwargs: Unpack[AmmoKwargs]) -> bool | Weapons:
        """Gather or set the player's ammos.

        .. note::
           Kept for compatibility with minqlx. Prefer the property :attr:`~.Player.ammo_counts`, which reads and
           writes the same value and always has one type.

        When called without any arguments, it returns the current ammos of the player.

        When ``reset`` is set to ``True``, the player's ammos are reset for any weapon not provided. Otherwise the
        current ammos the player is holding will be used as a basis.

        :param bool reset: Whether to reset player's ammos. (default: ``False``)
        :param int g: Gauntlet. Keyword-only argument.
        :param int mg: Machine-gun. Keyword-only argument.
        :param int sg: Shotgun. Keyword-only argument.
        :param int gl: Grenade launcher. Keyword-only argument.
        :param int rl: Rocket launcher. Keyword-only argument.
        :param int lg: Lightning gun. Keyword-only argument.
        :param int rg: Railgun. Keyword-only argument.
        :param int pg: Plasma gun. Keyword-only argument.
        :param int bfg: BFG. Keyword-only argument.
        :param int gh: Grappling hook. Keyword-only argument.
        :param int ng: Nailgun. Keyword-only argument.
        :param int pl: Proximity-mine launcher. Keyword-only argument.
        :param int cg: Chaingun. Keyword-only argument.
        :param int hmg: Heavy machinegun. Keyword-only argument.
        :param int hands: Hands. Keyword-only argument.
        :return:
           When called without any arguments, the current ammos of the player are returned.
           Otherwise returns ``False`` if the player is no longer valid, ``True`` otherwise.
        """

    def powerups(self, reset: bool = ..., **kwargs: Unpack[PowerupsKwargs]) -> bool | Powerups:
        """Gather or set the player's powerups.

        .. note::
           Kept for compatibility with minqlx. Prefer the property :attr:`~.Player.powerup_times`, which reads and
           writes the same value and always has one type.

        When called without any arguments, it returns the current powerups of the player.

        When ``reset`` is set to ``True``, the player's powerups are reset for any powerups not provided. Otherwise the
        current powerups the player is holding will be used as a basis.

        :param bool reset: Whether to reset player's powerups. (default: ``False``)
        :param float quad: Quad damage duration in seconds. Keyword-only argument.
        :param float battlesuit: Battlesuit duration in seconds. Keyword-only argument.
        :param float haste: Haste duration in seconds. Keyword-only argument.
        :param float invisibility: Invisibility duration in seconds. Keyword-only argument.
        :param float regeneration: Regeneration duration in seconds. Keyword-only argument.
        :param float invulnerability: Invulnerability duration in seconds. Keyword-only argument.
        :return:
           When called without any arguments, the current powerups of the player are returned.
           Otherwise returns ``False`` if the player is no longer valid, ``True`` otherwise.
        """

    @property
    def holdable(
        self,
    ) -> Literal["teleporter", "medkit", "flight", "kamikaze", "portal", "invulnerability"] | None:
        """The holdable of the player as the name of a :class:`Holdable`. Assign a name or a :class:`Holdable` member,
        or ``None`` to take it away.
        """

    @holdable.setter
    def holdable(
        self,
        value: (
            Literal[
                "teleporter",
                "medkit",
                "flight",
                "kamikaze",
                "portal",
                "invulnerability",
                "none",
            ]
            | Holdable
            | None
        ),
    ) -> None: ...
    def drop_holdable(self) -> None:
        """Drop the player's holdable."""

    def flight(self, reset: bool = ..., **kwargs: Unpack[FlightKwargs]) -> bool | Flight:
        """Gather or set the player's flight parameters.

        .. note::
           Kept for compatibility with minqlx. Prefer the property :attr:`~.Player.flight_state`, which reads and
           writes the same value and always has one type.

        When called without any arguments, it returns the current flight parameters of the player.

        When ``reset`` is set to ``True``, the player's flight parameters are reset for any non-provided value.
        Otherwise the current flight parameters of the player will be used as a basis.

        :param bool reset: Whether to reset player's flight parameters. (default: ``False``)
        :param int fuel: Fuel. Keyword-only argument.
        :param int max_fuel: Maximum fuel. Keyword-only argument.
        :param int thrust: Thrust. Keyword-only argument.
        :param int refuel: Refuel. Keyword-only argument.
        :return:
           When called without any arguments, the current flight parameters of the player are returned.
           Otherwise returns ``False`` if the player is no longer valid, ``True`` otherwise.
        """

    @property
    def location(self) -> Vector3:
        """
        .. shinqlx-only::

        Where the player is. Assign a :class:`Vector3` to teleport the player. The method :meth:`~.Player.position`
        reads and writes the same value.
        """

    @location.setter
    def location(self, value: Vector3) -> None: ...
    @property
    def speed(self) -> Vector3:
        """
        .. shinqlx-only::

        The velocity of the player. Assign a :class:`Vector3` to change it. The method :meth:`~.Player.velocity` reads
        and writes the same value.
        """

    @speed.setter
    def speed(self, value: Vector3) -> None: ...
    @property
    def weapon_loadout(self) -> Weapons:
        """
        .. shinqlx-only::

        The weapons that the player carries. Assign a :class:`Weapons` object to change them. The method
        :meth:`~.Player.weapons` reads and writes the same value.
        """

    @weapon_loadout.setter
    def weapon_loadout(self, value: Weapons) -> None: ...
    @property
    def ammo_counts(self) -> Weapons:
        """
        .. shinqlx-only::

        How much ammunition the player has for each weapon. Assign a :class:`Weapons` object to change it. The method
        :meth:`~.Player.ammo` reads and writes the same value.
        """

    @ammo_counts.setter
    def ammo_counts(self, value: Weapons) -> None: ...
    @property
    def powerup_times(self) -> Powerups:
        """
        .. shinqlx-only::

        How long each powerup of the player lasts. Assign a :class:`Powerups` object to change it. The method
        :meth:`~.Player.powerups` reads and writes the same value.
        """

    @powerup_times.setter
    def powerup_times(self, value: Powerups) -> None: ...
    @property
    def flight_state(self) -> Flight:
        """
        .. shinqlx-only::

        The flight parameters of the player. Assigning a :class:`Flight` object gives the player the flight holdable
        first, if they do not have it. The method :meth:`~.Player.flight` reads and writes the same value.
        """

    @flight_state.setter
    def flight_state(self, value: Flight) -> None: ...
    @property
    def noclip(self) -> bool:
        """The noclip setting of the player."""

    @noclip.setter
    def noclip(self, value: bool | int | str) -> None: ...
    @property
    def health(self) -> int:
        """The health value of the player."""

    @health.setter
    def health(self, value: int) -> None: ...
    @property
    def armor(self) -> int:
        """The armor value of the player."""

    @armor.setter
    def armor(self, value: int) -> None: ...
    @property
    def is_alive(self) -> bool:
        """Whether the player is alive or not."""

    @is_alive.setter
    def is_alive(self, value: bool) -> None: ...
    @property
    def is_frozen(self) -> bool:
        """Whether the player is frozen."""

    @property
    def is_chatting(self) -> bool:
        """Whether the player is typing a chat message. **Read-only**."""

    @property
    def score(self) -> int:
        """The player's score."""

    @score.setter
    def score(self, value: int) -> None: ...
    @property
    def channel(self) -> AbstractChannel:
        """The player's client channel. **Read-only**."""

    def center_print(self, msg: str) -> None:
        """Center print the provided ``msg`` to this player.

        :param str msg: The message to center print.
        """

    def play_sound(self, sound_path: str) -> bool:
        """
        .. shinqlx-only::

        Play a sound to this player.

        :param str sound_path: The path of the sound, for example ``sound/vo/midair.ogg``.
        :return: ``False`` for an empty path or one that names music, ``True`` otherwise.
        """

    def play_music(self, music_path: str) -> bool:
        """
        .. shinqlx-only::

        Play a music to this player.

        :param str music_path: The path of the music, for example ``music/sonic1.ogg``.
        :return: ``False`` for an empty path or one that names a sound, ``True`` otherwise.
        """

    def stop_sound(self) -> None:
        """
        .. shinqlx-only::

        Stop the sounds playing for this player.
        """

    def stop_music(self) -> None:
        """
        .. shinqlx-only::

        Stop the music playing for this player.
        """

    def tell(self, msg: str, **kwargs: Unpack[ReplyKwargs]) -> None:
        """Send this player a message only visible to them.

        :param str msg: The message to send.
        """

    def kick(self, reason: str = ...) -> None:
        """Kick the player with an optional reason.

        :param str reason: The reason to display. (default: ``""``)
        """

    def ban(self) -> None:
        """Ban the player (permanently) from the server."""

    def tempban(self) -> None:
        """Temporarily ban the player from the server. Upon map change, the player will be allowed to connect again."""

    def addadmin(self) -> None:
        """Grant the player admin permissions."""

    def addmod(self) -> None:
        """Grant the player moderation permissions."""

    def demote(self) -> None:
        """Demote the player, i.e. stripping away all their permissions."""

    def mute(self) -> None:
        """Mute the player. Chat events will still be triggered, but chat messages will be blocked by the quake live
        engine.
        """

    def unmute(self) -> None:
        """Unmute the player."""

    def put(self, team: Literal["free", "red", "blue", "spectator"] | Teams) -> None:
        """Put a player on a specific team.

        :param str | Teams team: The team the player should be put onto.
        """

    def addscore(self, score: int) -> None:
        """Add the given score to the player.

        :param int score: The amount of score points to add to the player. Can be negative.
        """

    def switch(self, other_player: Player) -> None:
        """Switch the player with ``other_player`` on the respective teams.

        :param Player other_player: the other player to switch.
        :raises ValueError: if either player is invalid or both players are on the same team.
        """

    def slap(self, damage: int = ...) -> None:
        """Slap the player and deal the provided amount of damage.

        :param int damage: The amount of damage to deal to the player when slapping. (default: ``0``)
        """

    def slay(self) -> None:
        """Slay (kill) the player instantly. Use :meth:`Plugin.slay <shinqlx.Plugin.slay>` to slay a player given by
        name, client id or :class:`Player`.
        """

    def slay_with_mod(self, means_of_death: SupportsIndex) -> None:
        """Kill the player in the game with a means of death. The player stays connected to the server. Other than in
        minqlx the method returns ``None``, see :ref:`migration_slay`.

        .. seealso::
           :ref:`means_of_death` for the different means of death value.

        :param int means_of_death: The means of death to slay the player with.
        :raises ValueError: if the ``client_id`` is not in the range between ``0`` and ``sv_maxclients``.
        """

_DUMMY_USERINFO: Iterable[str]

class AbstractDummyPlayer(Player):
    """The base of players that are not on the server, such as the one that stands for rcon.

    :param str name: The name for the dummy player. (default: ``"DummyPlayer"``)
    """

    def __init__(self, name: str = ...) -> None: ...
    @property
    def id(self) -> int: ...
    @property
    def steam_id(self) -> int: ...
    def update(self) -> None: ...
    @property
    def channel(self) -> AbstractChannel: ...
    def tell(self, msg: str, **kwargs: Unpack[ReplyKwargs]) -> None: ...

@final
class RconDummyPlayer(AbstractDummyPlayer):
    """A dummy player that stands for rcon and has the owner status.

    Its :attr:`steam_id <Player.steam_id>` is set to the server owner. Handle with care.
    """

    def __init__(self) -> None: ...
    @property
    def steam_id(self) -> int: ...
    @property
    def channel(self) -> AbstractChannel: ...
    def tell(self, msg: str, **kwargs: Unpack[ReplyKwargs]) -> None: ...

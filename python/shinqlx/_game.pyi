from collections.abc import Iterable, Mapping
from typing import final

from typing_extensions import Self

from ._player import Player
from ._shinqlx import MapInfo, Teams

class NonexistentGameError(Exception):
    """An exception raised when accessing properties on an invalid game."""

@final
class Game:
    """A class representing the game.

    That is, stuff like what map is being played, if it's in warmup, and so on. It also has methods to call in
    timeins, aborts, pauses, and so on.

    :param bool cached:
       .. deprecated:: 0.5.11
          will be removed in future versions
    """

    def __new__(cls, cached: bool = ...) -> Self: ...
    @property
    def cached(self) -> bool:
        """Whether this instance was created with ``cached = True``.

        **Read-only**.

        .. deprecated:: 0.5.11
           will be removed in future versions
        """

    @property
    def _valid(self) -> bool: ...
    def __contains__(self, key: str, /) -> bool: ...
    def __getitem__(self, key: str, /) -> str: ...
    @property
    def cvars(self) -> Mapping[str, str]:
        """A dictionary of unprocessed cvars.

        Use attributes whenever possible, but since some cvars might not have attributes on this class, this could be
        useful. **Read-only**.
        """

    @property
    def gametype(self) -> str:
        """The same as :attr:`~.Game.type`, the (long) gametype of this game.

        **Read-only**.
        """

    @property
    def type(self) -> str:
        """The (long) gametype of this game.

        **Read-only**.

        .. seealso::
           :data:`GAMETYPES <shinqlx.GAMETYPES>` for the different game types.
        """

    @property
    def type_short(self) -> str:
        """The (short) gametype of this game.

        **Read-only**.
        """

    @property
    def map(self) -> str:
        """The (short) map name of the game."""

    # noinspection PyUnresolvedReferences
    @map.setter
    def map(self, value: str) -> None: ...
    @property
    def map_title(self) -> str:
        """The full name of the map.

        Ex.: ``Longest Yard``. **Read-only**.
        """

    @property
    def map_subtitle1(self) -> str:
        """The map's subtitle.

        Usually either empty or has the author's name. **Read-only**.
        """

    @property
    def map_subtitle2(self) -> str:
        """The map's second subtitle.

        Usually either empty or has the author's name. **Read-only**.
        """

    @property
    def map_info(self) -> MapInfo | None:
        """
        .. shinqlx-only::

        What the installed files say about the running map.

        See :func:`~shinqlx.map_info`. ``None`` while the maps are still being scanned or if the map is not installed.
        **Read-only**.
        """

    @property
    def red_score(self) -> int:
        """The current score for the red team.

        **Read-only**.
        """

    @property
    def blue_score(self) -> int:
        """The current score for the blue team.

        **Read-only**.
        """

    @property
    def state(self) -> str:
        """A string describing the state of the game, equal to the member of :class:`GameStates`.

        **Read-only**. Possible values:

        * ``"warmup"`` -- The game has yet to start and is waiting for players to ready up.
        * ``"countdown"`` -- Players recently readied up, and it's counting down until the game starts.
        * ``"in_progress"`` -- The game is in progress.
        """

    @property
    def round_state(self) -> str:
        """
        .. shinqlx-only::

        A string with the round state of the engine, equal to the member of :class:`RoundStates`.

        One of ``"pregame"``, ``"round_warmup"``, ``"round_shuffle"``, ``"round_begun"``, ``"round_over"`` or
        ``"postgame"``. **Read-only**.
        """

    @property
    def factory(self) -> str:
        """The (short) factory the current game runs on."""

    # noinspection PyUnresolvedReferences
    @factory.setter
    def factory(self, value: str) -> None: ...
    @property
    def factory_title(self) -> str:
        """The (long) factory title the current game runs on.

        **Read-only**.
        """

    @property
    def hostname(self) -> str:
        """The hostname as set in ``sv_hostname``."""

    # noinspection PyUnresolvedReferences
    @hostname.setter
    def hostname(self, value: str) -> None: ...
    @property
    def instagib(self) -> bool:
        """The instagib setting in the current game."""

    # noinspection PyUnresolvedReferences
    @instagib.setter
    def instagib(self, value: bool | int) -> None: ...
    @property
    def loadout(self) -> bool:
        """The loadout setting in the current game."""

    # noinspection PyUnresolvedReferences
    @loadout.setter
    def loadout(self, value: bool | int) -> None: ...
    @property
    def maxclients(self) -> int:
        """The maximum amount of players allowed on the server."""

    # noinspection PyUnresolvedReferences
    @maxclients.setter
    def maxclients(self, new_limit: int) -> None: ...
    @property
    def timelimit(self) -> int:
        """The time limit for the current game."""

    # noinspection PyUnresolvedReferences
    @timelimit.setter
    def timelimit(self, new_limit: int) -> None: ...
    @property
    def fraglimit(self) -> int:
        """The frag limit for the current game."""

    # noinspection PyUnresolvedReferences
    @fraglimit.setter
    def fraglimit(self, new_limit: int) -> None: ...
    @property
    def roundlimit(self) -> int:
        """The round limit for the current game."""

    # noinspection PyUnresolvedReferences
    @roundlimit.setter
    def roundlimit(self, new_limit: int) -> None: ...
    @property
    def roundtimelimit(self) -> int:
        """The round time limit for the current game."""

    # noinspection PyUnresolvedReferences
    @roundtimelimit.setter
    def roundtimelimit(self, new_limit: int) -> None: ...
    @property
    def scorelimit(self) -> int:
        """The score limit for the current game."""

    # noinspection PyUnresolvedReferences
    @scorelimit.setter
    def scorelimit(self, new_limit: int) -> None: ...
    @property
    def capturelimit(self) -> int:
        """The capture limit for the current game."""

    # noinspection PyUnresolvedReferences
    @capturelimit.setter
    def capturelimit(self, new_limit: int) -> None: ...
    @property
    def teamsize(self) -> int:
        """The team size for the current game."""

    # noinspection PyUnresolvedReferences
    @teamsize.setter
    def teamsize(self, new_size: int) -> None: ...
    @property
    def tags(self) -> Iterable[str]:
        """The tags for the current game."""

    # noinspection PyUnresolvedReferences
    @tags.setter
    def tags(self, new_tags: str | Iterable[str]) -> None: ...
    @property
    def workshop_items(self) -> Iterable[int]:
        """The workshop items currently in use."""

    # noinspection PyUnresolvedReferences
    @workshop_items.setter
    def workshop_items(self, new_items: Iterable[int]) -> None: ...
    @classmethod
    def shuffle(cls) -> None:
        """Shuffle the players."""

    @classmethod
    def timeout(cls) -> None:
        """Time-out the game."""

    @classmethod
    def timein(cls) -> None:
        """Time-in a game that was :meth:`~.Game.timeout` ed."""

    @classmethod
    def allready(cls) -> None:
        """Set all players to ready-up."""

    @classmethod
    def pause(cls) -> None:
        """Pause the current game."""

    @classmethod
    def unpause(cls) -> None:
        """Unpause a :meth:`~.Game.pause` ed game."""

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
        """Unmute a :meth:`~.Game.mute` ed player.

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
        """Unban a player from the server that was :meth:`~.Game.ban` ed before.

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

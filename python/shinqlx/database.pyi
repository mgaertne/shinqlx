from abc import ABC, abstractmethod
from typing import Any, SupportsIndex, final, overload

from typing_extensions import Self, disjoint_base

__all__ = ["AbstractDatabase", "Redis"]

from collections.abc import Iterable, Mapping
from datetime import timedelta
from logging import Logger
from typing import ClassVar

from redis import ConnectionPool, StrictRedis

from ._player import Player
from ._plugin import Plugin

@disjoint_base
class AbstractDatabase(ABC):
    """The base of the databases that plugins can use.

    :param Plugin plugin: The plugin for the database instance.
    """

    plugin: Plugin

    def __new__(cls, plugin: Plugin) -> Self: ...
    @property
    def logger(self) -> Logger:
        """The logging instance for this database instance.

        **Read-only**.
        """

    @abstractmethod
    def set_permission(self, player: Player | int | str, level: SupportsIndex) -> None:
        """Should set the permission of a player.

        :param Player | int | str player: The player to set the permission for.
        :param int | Permissions level: The permission level to grant to the given player.
        """

    @abstractmethod
    def get_permission(self, player: Player | int | str) -> int:
        """Should return the permission of a player.

        :param Player | int | str player: The player to get the permission from.
        :return: The permission level of the player.
        """

    @abstractmethod
    def has_permission(self, player: Player | int | str, level: SupportsIndex = ...) -> bool:
        """Should return whether or not a player has more than or equal to a certain permission level.

        Should only take a value of 0 to 5, where 0 is always True.

        :param Player | int | str player: The player to check the permission from.
        :param int | Permissions level: The permission level to check for. (default: ``5``)
        :return: Whether the given player has at least the given permission level.
        """

    @abstractmethod
    def set_flag(self, player: Player | int | str, flag: str, value: bool = ...) -> None:
        """Should set specified player flag to value.

        :param Player | int | str player: The player to set the flag for.
        :param str flag: The flag to set.
        :param bool value: The value to set the flag to. (default: ``True``)
        """

    def clear_flag(self, player: Player | int | str, flag: str) -> None:
        """Clears the specified player flag.

        :param Player | int | str player: The player to clear the flag for.
        :param str flag: The flag to clear.
        """

    @abstractmethod
    def get_flag(self, player: Player | int | str, flag: str, default: bool = ...) -> bool:
        """Should get specified player flag to value.

        :param Player | int | str player: The player to get the flag for.
        :param str flag: The flag to get.
        :param bool default: The default value to return if the flag is not set for the player. (default: ``False``)
        :return: The flag value for the player, or the default value.
        """

    @abstractmethod
    def connect(self) -> StrictRedis | None:
        """Should return a connection to the database.

        Exactly what a "connection" is obviously depends on the database, so the specifics will be up to the
        implementation.

        :return: The database instance after connecting.
        """

    @abstractmethod
    def close(self) -> None:
        """If the database has a connection state, this method should close the connection."""

@final
class Redis(AbstractDatabase):
    """A subclass of :class:`~shinqlx.database.AbstractDatabase` providing support for Redis.

    :param Plugin plugin: The plugin for the database instance.
    """

    _counter: ClassVar[int]

    _conn: StrictRedis | None
    _pool: ConnectionPool | None

    def __new__(cls, plugin: Plugin) -> Redis: ...
    def __del__(self) -> None: ...
    def __contains__(self, key: str, /) -> bool:
        """Allows ``key in self.db``. Checks whether the key exists in the database."""

    def __getitem__(self, key: str, /) -> str:
        """Allows ``self.db[key]``. Returns the string value stored for the key.

        :raises KeyError: if the key is not present in the database.
        """

    def __setitem__(self, key: str, item: str | int, /) -> None:
        """Allows ``self.db[key] = item``. Stores the value for the key.

        :raises RuntimeError: if the database assignment failed.
        """

    def __delitem__(self, key: str, /) -> None:
        """Allows ``del self.db[key]``. Removes the key from the database.

        :raises KeyError: if the key is not present in the database.
        """

    def __getattr__(self, attr: str) -> Any:
        """Every other attribute is looked up on the underlying redis connection :attr:`~.Redis.r`.

        That way commands like ``self.db.smembers(key)`` or ``self.db.lrange(key, 0, -1)`` work as they would on a
        redis connection.
        """

    @property
    def r(self) -> StrictRedis:
        """Access to the underlying redis instance.

        **Read-only**.
        """

    def set_permission(self, player: Player | int | str, level: SupportsIndex) -> None:
        """Sets the permission of a player.

        :param Player | int | str player: The player to set the permission for.
        :param int | Permissions level: The permission level to grant to the given player.
        """

    def get_permission(self, player: Player | int | str) -> int:
        """Gets the permission of a player.

        :param Player | int | str player: The player to get the permission from.
        :return: The permission level of the player.
        :raises ValueError: if the ``player`` is not an instance of Player, int, or str.
        """

    def has_permission(self, player: Player | int | str, level: SupportsIndex = ...) -> bool:
        """Checks if the player has higher than or equal to ``level``.

        :param Player | int | str player: The player to check the permission from.
        :param int | Permissions level: The permission level to check for. (default: ``5``)
        :return: Whether the given player has at least the given permission level.
        :raises ValueError: if the ``player`` is not an instance of Player, int, or str.
        """

    def set_flag(self, player: Player | int | str, flag: str, value: bool = ...) -> None:
        """Sets specified player flag to value.

        :param Player | int | str player: The player to set the flag for.
        :param str flag: The flag to set.
        :param bool value: The value to set the flag to. (default: ``True``)
        """

    def get_flag(self, player: Player | int | str, flag: str, default: bool = False) -> bool:
        """Gets the specified player flag, or the default value.

        :param Player | int | str player: The player to get the flag for.
        :param str flag: The flag to get.
        :param bool default: The default value to return if the flag is not set for the player. (default: ``False``)
        :return: The flag value for the player, or the default value.
        """

    def connect(
        self,
        host: str | None = ...,
        database: int = ...,
        unix_socket: bool = ...,
        password: str | None = ...,
    ) -> StrictRedis:
        """Returns a connection to a Redis database.

        If ``host`` is None, it will fall back to the settings in the config (``qlx_redisAddress``,
        ``qlx_redisDatabase``, ``qlx_redisUnixSocket``, and ``qlx_redisPassword``) and ignore the rest of the
        arguments. It will also share the connection across any plugins using the default configuration.

        Passing ``host`` will make it connect to a specific database that is not shared at all. Subsequent calls to
        this will return the connection initialized the first call unless it has been closed.

        :param str | None host: The host name. If no port is specified, it will use ``6379``. Ex.:
            ``localhost:1234``. (default: ``None``)
        :param int database: The database number that should be used. (default: ``0``)
        :param bool unix_socket: Whether or not ``host`` should be interpreted as a unix socket path.
            (default: ``False``)
        :param str | None password: The password to use for the database connection. (default: ``None``)
        :return: The database instance after connecting.
        :raises ValueError: if the database connection is misconfigured.
        """

    def close(self) -> None:
        """Close the Redis connection if the config was overridden.

        Otherwise only do so if this is the last plugin using the default connection.
        """

    def close_shared(self) -> None:
        """
        .. shinqlx-only::

        Closes the connection that all plugins with the default configuration share.

        It is closed no matter how many of them still use it. The plugins connect again on their next access.
        """

    def get_flags(self, players: Iterable[Player | int | str], flag: str, default: bool = False) -> list[bool]:
        """
        .. shinqlx-only::

        Gets the specified flag for each of the ``players`` with a single request, in the order of ``players``.

        :param Iterable[Player | int | str] players: The players to get the flag for.
        :param str flag: The flag to get.
        :param bool default: The value for players that do not have the flag set. (default: ``False``)
        :return: One flag value per player.
        """

    def __enter__(self) -> Self:
        """
        .. shinqlx-only::

        Allows ``with self.db as db:``.

        Entering connects, leaving calls :meth:`~.Redis.close`, so a connection with its own settings is closed and the
        shared one only when no other plugin uses it. Exceptions are not suppressed.
        """

    def __exit__(self, exc_type: object, exc_value: object, traceback: object, /) -> bool: ...
    def mset(self, *args: dict, **kwargs: str | float | bool) -> bool:
        """Set multiple keys at once.

        The pairs are given either as a single :class:`dict` or as keyword arguments, or both.

        Raises a ``redis.RedisError`` if more than one positional argument or a positional argument that is not a
        :class:`dict` is given.
        """

    def msetnx(self, *args: dict, **kwargs: str | float | bool) -> bool:
        """Set multiple keys at once, only if none of the keys exist yet.

        The pairs are given as for :meth:`~.Redis.mset`.
        """

    @overload
    def zadd(
        self,
        name: str,
        *args: str | float,
        **kwargs: float,
    ) -> int: ...
    @overload
    def zadd(
        self,
        name: str,
        mapping: Mapping[str, float],
        nx: bool = ...,
        xx: bool = ...,
        ch: bool = ...,
        incr: bool = ...,
        gt: float | None = ...,
        lt: float | None = ...,
    ) -> int:
        """Add members to the sorted set ``name``.

        Accepts the redis-py 3.x style with a ``mapping`` of members to scores, as well as the redis-py 2.x style with
        alternating ``member, score`` arguments, which is converted to a mapping.

        Raises a ``redis.RedisError`` if the number of members and scores does not match.
        """

    def zincrby(self, name: str, *, value: str, amount: float = ...) -> float:
        """Increment the score of ``value`` in the sorted set ``name`` by ``amount``."""

    def setex(self, name: str, *, value: str, time: int | timedelta) -> bool:
        """Set the ``value`` of the key ``name`` that expires after ``time``.

        The time is given in seconds or as a :class:`datetime.timedelta`.
        """

    def lrem(self, name: str, *, value: str, count: int = ...) -> int:
        """Remove occurrences of ``value`` from the list ``name``.

        A ``count`` of ``0`` removes all of them.
        """

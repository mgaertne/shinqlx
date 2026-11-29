from abc import ABC, abstractmethod
from collections.abc import Iterable
from re import Pattern
from typing import Callable, SupportsIndex, TypedDict, final

from typing_extensions import Self, disjoint_base

from ._player import Player
from ._plugin import Plugin

class ReplyKwargs(TypedDict, total=False):
    limit: int
    delimiter: str

MAX_MSG_LENGTH: int
"""The maximum message length. Messages that are longer are split accordingly for :class:`ChatChannel` s."""

re_color_tag: Pattern
r"""The compiled regular expression ``\^[0-7]`` that matches a color tag of Quake Live.

E.g. to strip the colors from a name: ``shinqlx.re_color_tag.sub("", player.name)``.
"""

@disjoint_base
class AbstractChannel(ABC):
    """An abstract class of a chat channel.

    A chat channel being a source of a message.

    Chat channels must implement reply(), since that's the whole point of having a chat channel as a class. Makes it
    quite convenient when dealing with commands and such, while allowing people to implement their own channels,
    opening the possibilites for communication with the bot through other means than just chat and console (e.g. web
    interface).

    Say "ChatChannelA" and "ChatChannelB" are both subclasses of this, and "cca" and "ccb" are instances, the default
    implementation of "cca == ccb" is comparing __repr__(). However, when you register a command and list what
    channels you want it to work with, it'll use this class' __str__(). It's important to keep this in mind if you
    make a subclass. Say you have a web interface that supports multiple users on it simulaneously. The right way
    would be to set "name" to something like "webinterface", and then implement a __repr__() to return something like
    "webinterface user1".

    :param str name: The name of the channel.
    """

    def __init__(self, name: str) -> None: ...
    def __eq__(self, other: object, /) -> bool: ...
    def __ne__(self, other: object, /) -> bool: ...
    @property
    def name(self) -> str:
        """The name of the channel.

        **Read-only**.
        """

    @abstractmethod
    def reply(self, msg: str, limit: int = ..., delimiter: str = ...) -> None:
        """Send a message to this channel.

        The message is split along ``delimiter`` if it exceeds ``limit`` characters.

        :param str msg: The message to send.
        :param int limit: The maximum of characters for each message part if ``msg`` is longer. (default: ``100``)
        :param str delimiter: The delimiter to use to split longer messages. (default: ``" "``)
        """

    @classmethod
    def split_long_lines(cls, msg: str, limit: int = ..., delimiter: str = ...) -> list[str]:
        """Helper function to split up longer messages.

        The msg is split along ``delimiter`` and returned in chunks of maximum ``limit`` characters each.

        :param str msg: The message to split.
        :param int limit: The maximum of characters for each message part. (default: ``100``)
        :param str delimiter: The delimiter to use to split longer messages. (default: ``" "``)
        :return: ``msg`` split up properly in a list of :class:`str`.
        """

@disjoint_base
class ChatChannel(AbstractChannel):
    """An abstract subclass of :class:`~shinqlx.AbstractChannel` for chat to and from the server.

    :param str name: The name of the channel.
    :param str fmt: Format string to be used when issuing :func:`~shinqlx.send_server_command` to send the message.
    """

    def __init__(self, name: str = ..., fmt: str = ...) -> None: ...
    @property
    def fmt(self) -> str:
        """The format string for the messages of this channel.

        **Read-only**.
        """

    @abstractmethod
    def recipients(self) -> list[int] | None:
        """
        .. shinqlx-only::

        The ids of the recipients for this channel.

        Used by :meth:`~.ChatChannel.reply`.

        :return: a list of ids of the recipients for this channel, or ``None`` if the message should go to all players.
        """

    def reply(self, msg: str, limit: int = ..., delimiter: str = ...) -> None:
        """Send a message to this channel.

        The message is split along ``delimiter`` if it exceeds ``limit`` characters.

        :param str msg: The message to send.
        :param int limit: The maximum of characters for each message part if ``msg`` is longer. (default: ``100``)
        :param str delimiter: The delimiter to use to split longer messages. (default: ``" "``)
        """

@disjoint_base
class TeamChatChannel(ChatChannel):
    """A subclass of :class:`~shinqlx.ChatChannel` for team chat to and from the server.

    .. shinqlx-only::

    :param str team: The name of the team for this channel.
    :param str name: The name of the channel.
    :param str fmt: Format string to be used when issuing :func:`~shinqlx.send_server_command` to send the message.
    """

    def __init__(self, team: str = ..., name: str = ..., fmt: str = ...) -> None: ...
    @property
    def team(self) -> str:
        """The team of this channel.

        **Read-only**.
        """

    def recipients(self) -> list[int] | None:
        """
        .. shinqlx-only::

        The ids of the recipients for this channel.

        Used by :meth:`~.ChatChannel.reply`.

        :return: a list of ids of the recipients for this channel, or ``None`` if the message should go to all players.
        """

@disjoint_base
class TellChannel(ChatChannel):
    """A subclass of :class:`~shinqlx.ChatChannel` for private in-game messages.

    :param str | int | Player player: The player to interact with.
    """

    def __init__(self, player: Player) -> None: ...
    @property
    def client_id(self) -> int:
        """The client id of the recipient.

        **Read-only**.
        """

    @property
    def recipient(self) -> Player:
        """The player who receives the messages.

        **Read-only**.
        """

    def recipients(self) -> list[int] | None:
        """
        .. shinqlx-only::

        The ids of the recipients for this channel.

        Used by :meth:`~.ChatChannel.reply`.

        :return: a list of ids of the recipients for this channel.
        """

class ConsoleChannel(AbstractChannel):
    """A subclass of :class:`~shinqlx.AbstractChannel` that prints to the console."""

    def __init__(self) -> None: ...
    def reply(self, msg: str, limit: int = ..., delimiter: str = ...) -> None:
        """Send a message to this channel.

        :param str msg: The message to send.
        """

@disjoint_base
class ClientCommandChannel(AbstractChannel):
    """A subclass of :class:`~shinqlx.AbstractChannel` that wraps a TellChannel, but with its own name.

    :param str | int | Player player: The player to interact with.
    """

    def __init__(self, player: Player) -> None: ...
    @property
    def client_id(self) -> int:
        """The client id of the recipient.

        **Read-only**.
        """

    @property
    def recipient(self) -> Player:
        """The player who receives the messages.

        **Read-only**.
        """

    @property
    def tell_channel(self) -> ChatChannel:
        """The tell channel that delivers the messages.

        **Read-only**.
        """

    def reply(self, msg: str, limit: int = ..., delimiter: str = ...) -> None:
        """Send a message to this channel.

        The message is split along ``delimiter`` if it exceeds ``limit`` characters.

        :param str msg: The message to send.
        :param int limit: The maximum of characters for each message part if ``msg`` is longer. (default: ``100``)
        :param str delimiter: The delimiter to use to split longer messages. (default: ``" "``)
        """

CHAT_CHANNEL: AbstractChannel
"""General chat channel, a :class:`TeamChatChannel`. Messages are sent to all players on the server."""

RED_TEAM_CHAT_CHANNEL: AbstractChannel
"""Chat channel for messages to the red team, a :class:`TeamChatChannel`."""

BLUE_TEAM_CHAT_CHANNEL: AbstractChannel
"""Chat channel for messages to the blue team, a :class:`TeamChatChannel`."""

FREE_CHAT_CHANNEL: AbstractChannel
"""Chat channel for messages to the free team, a :class:`TeamChatChannel`."""

SPECTATOR_CHAT_CHANNEL: AbstractChannel
"""Chat channel for messages to spectators only, a :class:`TeamChatChannel`."""

CONSOLE_CHANNEL: AbstractChannel
"""Chat channel for console messages, a :class:`ConsoleChannel`."""

@final
class Command:
    """A class representing an input-triggered command.

    Has information about the command itself, its usage, when and who to call when action should be taken.

    .. hint::
       Prototype for the ``handler`` Callable:

       .. code-block:: python

          def handle_cmd(
              self,
              player: Player,
              msg: list[str],
              channel: AbstractChannel
          ) -> None | RET_NONE | RET_STOP | RET_STOP_EVENT | RET_STOP_ALL | RET_USAGE

    :param Plugin plugin: The plugin that created this command.
    :param str | Iterable[str] name: The name or names for the added commands.
    :param Callable handler: The handler for the command. See above for a prototype.
    :param int | Permissions permission: The minimum permission a player trying to invoke this command needs.
    :param Iterable[AbstractChannel] channels: The channels this command can be triggered from.
    :param Iterable[AbstractChannel] exclude_channels: Explicit channels this command cannot be triggered from.
    :param bool client_cmd_pass: Flag whether this command should be passed to ``client_command`` and the general
        quake live engine.
    :param int | Permissions client_cmd_perm: The minimum permission level needed when triggering this command via the
        ``client_command`` channel.
    :param bool prefix: Flag indicating whether this commands needs to be prefixed with the character in
        ``qlx_commandPrefix``
    :param str usage: Usage message shown to a player trying to invoke this command when the ``handler`` returns
        ``RET_USAGE``
    """

    name: list[str]
    plugin: Plugin
    handler: Callable
    permission: int
    channels: list[AbstractChannel]
    exclude_channels: list[AbstractChannel]
    client_cmd_pass: bool
    client_cmd_perm: int
    prefix: bool
    usage: str

    def __new__(
        cls,
        plugin: Plugin,
        name: str | Iterable[str],
        handler: Callable,
        permission: SupportsIndex,
        channels: Iterable[AbstractChannel] | None,
        exclude_channels: Iterable[AbstractChannel] | None,
        client_cmd_pass: bool,
        client_cmd_perm: SupportsIndex,
        prefix: bool,
        usage: str,
    ) -> Self: ...
    def execute(self, player: Player, msg: str, channel: AbstractChannel) -> int | None:
        """Execute this command.

        :param Player player: The player to pass to the ``handler``.
        :param str msg: The message to pass to the ``handler``.
        :param AbstractChannel channel: The channel to pass to the ``handler``.
        :return: forwards what ``handler`` returned.
        """

    def is_eligible_name(self, name: str) -> bool:
        """Checks whether the given ``name`` is eligible for this command to trigger.

        :param str name: The name to check for eligibility.
        :return: whether the name is eligible to trigger this command to execute.
        """

    def is_eligible_channel(self, channel: AbstractChannel) -> bool:
        """Check if a chat channel is one this command should execute in.

        Exclude channels take precedence.

        :param AbstractChannel channel: The channel to check for eligibility.
        :return: whether the channel is eligible to trigger this command to execute.
        """

    def is_eligible_player(self, player: Player, is_client_cmd: bool) -> bool:
        """Check if a player has the rights to execute the command.

        :param Player player: The player to check for eligibility.
        :param bool is_client_cmd: Whether the command was triggered via :class:`ClientCommandChannel`, rather than
            the general :class:`ChatChannel`.
        :return: whether the player is eligible to trigger this command to execute.
        """

@final
class CommandInvoker:
    """Holds all commands and executes them whenever we get input and should execute."""

    _commands: tuple[list[Command], list[Command], list[Command], list[Command], list[Command]]

    def __init__(self) -> None: ...
    @property
    def commands(self) -> list[Command]:
        """The commands configured in this CommandInvoker.

        **Read-only**.
        """

    def add_command(self, command: Command, priority: SupportsIndex) -> None:
        """Adds a command with the given priority.

        :param Command command: The command to add.
        :param int | Priorities priority: The priority for the added command.
        :raises ValueError: if a command with the same name is already registered.
        """

    def remove_command(self, command: Command) -> None:
        """Removes a command that was added with :meth:`~.CommandInvoker.add_command`.

        :param Command command: The command to remove.
        :raises ValueError: if the command was not previously registered.
        """

    def is_registered(self, command: Command) -> bool:
        """Check if a command is already registered.

        Commands are unique by (command.name, command.handler).

        :param Command command: The command to check.
        :return: whether the command is already registered.
        """

    def handle_input(self, player: Player, msg: str, channel: AbstractChannel) -> bool:
        """Checks all registered commands, and calls their ``execute`` function if they are eligible.

        :param Player player: The player that put the message in.
        :param str msg: The message the player sent.
        :param AbstractChannel channel: The channel where the player sent the message.
        :return: whether to pass the command on to the underlying quake live engine (``True``), or not (``False``).
        """

COMMANDS: CommandInvoker
"""The command invoker used through-out the server holding all registered commands."""

from datetime import timedelta
from logging import Logger
from types import ModuleType, TracebackType
from typing import Callable, Protocol

from ._plugin import Plugin

class PluginLoadError(Exception):
    """A plugin could not be loaded."""

class PluginUnloadError(Exception):
    """A plugin could not be unloaded."""

DEFAULT_PLUGINS: tuple[str, ...]
"""The names of the plugins that are loaded if none are configured otherwise, or ``DEFAULT`` is used.

``DEFAULT`` in ``qlx_plugins`` is replaced by these plugins at its position, and every plugin is loaded once, at its
first occurrence. With ``qlx_plugins "myplugin, DEFAULT"`` the plugin ``myplugin`` is loaded before the default
plugins, with ``"DEFAULT, myplugin"`` after them.
"""

_thread_count: int
_thread_name: str

def parse_variables(varstr: str, ordered: bool = False) -> dict[str, str]:
    """Parses strings of key-value pairs delimited by backslashes and puts them into a dictionary.

    :param str varstr: The string with variables.
    :param bool ordered: Whether to use :class:`collections.OrderedDict`. (default: ``False``)

        .. deprecated:: Python3.7
           no longer necessary since Python changed its default behavior.

    :return: A dictionary with the variables added as key-value pairs.
    """

def get_logger(plugin: Plugin | str | None = ...) -> Logger:
    """Provides the logger that a plugin should use for debugging, info and error reporting.

    It writes to the server console as well as to a file.

    :param Plugin | str | None plugin: The plugin to get the logger for, or ``None`` for the module logger.
        (default: ``None``)
    :return: The logger in question.
    """

def _configure_logger() -> None: ...
def log_exception(plugin: Plugin | str | None = ...) -> None:
    """Logs an exception using :func:`get_logger`.

    Call this in an except block.

    :param Plugin | str | None plugin: The plugin that is using the logger.
    """

def handle_exception(
    exc_type: type[BaseException],
    exc_value: BaseException,
    exc_traceback: TracebackType | None,
) -> None:
    """A handler for unhandled exceptions, which replaces :func:`sys.excepthook`."""

class ExceptHookArgs(Protocol):
    exc_traceback: TracebackType
    exc_type: type[BaseException]
    exc_value: BaseException

def threading_excepthook(args: ExceptHookArgs) -> None:
    """A handler for unhandled exceptions in threads, which replaces :func:`threading.excepthook`."""

def uptime() -> timedelta:
    """Returns the time since the initialization.

    :return: :class:`datetime.timedelta` of the time since initialization.
    """

def owner() -> int | None:
    """Returns the SteamID64 of the owner, as set in the config.

    :return: The SteamID64 of the owner, or ``None`` if none is set or it is set to an invalid value.
    """

def set_plugins_version(path: str) -> None:
    """Gathers and sets :data:`__plugins_version__` internally.

    :param str path: The path to the plugins folder.
    """

def set_map_subtitles() -> None:
    """Internally sets the long map name, the map author and the second subline.

    It is called every time the map changes.
    """

def next_frame(func: Callable) -> Callable:
    """Decorator for functions that run in the next game frame, after the engine processed the current event."""

def delay(time: float) -> Callable:
    """Decorator that delays a function call by a certain amount of time.

    .. note::
       It cannot guarantee that the function is called right as the timer expires, but unless some plugin is for some
       reason blocking, you can expect it to be called practically as soon as it expires.

    :param float time: The number of seconds before the function is called.
    """

def later(*, seconds: float | None = None, frames: int | None = None) -> Callable:
    """Decorator that defers a function call by a number of seconds or of game frames.

    .. shinqlx-only::

    Exactly one of the two keyword-only arguments has to be given; both or none raise a :class:`TypeError`.

    ``later(frames=1)`` is the same as :func:`next_frame`, and ``later(seconds=x)`` is the same as :func:`delay`. With
    more than one frame, the function is called in the last of them. Every call of the decorated function counts its
    frames on its own. The decorated function returns ``None`` right away, like with the other deferring decorators.

    :param float seconds: The number of seconds before the function is called. Must be finite and not negative.
    :param int frames: The number of game frames before the function is called. Must be positive.
    :raises ValueError: if a value is out of range.
    """

def thread(func: Callable) -> Callable:
    """Decorator that runs the function in a new thread.

    If a function decorated with this is called within another decorated function, it does **not** create a second
    thread.
    """

_modules: dict[str, ModuleType]

def load_preset_plugins() -> None:
    """Loads the preset plugins, used internally during the initialization."""

def load_plugin(plugin: str) -> None:
    """Loads a plugin.

    .. shinqlx-only::

       The built-in Rust plugins and the prefixes ``p!`` and ``r!`` below.

    Plugins written in Rust are built into shinqlx. A prefix selects where the plugin comes from: ``p!name`` loads the
    Python plugin ``name`` from the plugins directory, ``r!name`` the built-in Rust plugin. Without a prefix, the
    Python plugin is loaded, and the built-in plugin only if there is no Python file of that name. Either way the
    plugin is known by ``name`` alone, so :func:`unload_plugin` and ``Plugin.plugins`` do not take the prefix. The
    prefixes also work in the ``qlx_plugins`` cvar, for the ``!load`` command and for :func:`reload_plugin`, which
    then reloads the plugin from the given source. A plugin cannot be loaded from the other source while it is loaded:
    ``p!name`` is refused while the Rust plugin ``name`` is loaded and vice versa. Unload it first, or use
    :func:`reload_plugin` with the prefix to replace it.

    Built-in Rust plugins: ``ban``, ``clan``, ``essentials``, ``log``, ``motd``, ``names``, ``permission``,
    ``plugin_manager``, ``silence`` and ``workshop``. See :ref:`native_plugins` for their commands and cvars.

    :param str plugin: The name of the plugin to load, optionally with a prefix.
    :raises PluginLoadError: if the plugin could not be loaded.
    """

def unload_plugin(plugin: str) -> None:
    """Unloads a plugin.

    :param str plugin: The plugin to unload.
    :raises PluginUnloadError: if the plugin was not loaded before or another problem occurred.
    """

def reload_plugin(plugin: str) -> None:
    """Reloads a plugin.

    :param str plugin: The name of the plugin to reload.
    :raises PluginLoadError: if the plugin could not be loaded after being unloaded.
    """

def initialize_cvars() -> None:
    """Initializes some default cvars, called internally after the server has been loaded."""

def initialize() -> None:
    """Called internally when the server starts up."""

def late_init() -> None:
    """Called internally when everything else has been set up."""

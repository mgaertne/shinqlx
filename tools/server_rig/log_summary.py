"""Reads the `shinqlx.log` of a rig run and tells real problems from the effects of the network block."""

import collections
import dataclasses
import re

BLOCK_MARK = "blocked by the rig"
_LINE = re.compile(r"^\(\d\d:\d\d:\d\d\) \[(?P<level>[A-Z]+) @ (?P<source>[^\]]+)\] ?(?P<message>.*)$")
_FAILED_PLUGIN = re.compile(r"Plugin '(?P<name>[^']+)' from qlx_plugins could not be loaded")
_PLUGIN_FILE = re.compile(r"/plugins/(?P<name>[^/\"]+)\.py")
_CHAINED = re.compile(r"The above exception was the direct cause|During handling of the above exception")
_TRACEBACK_SOURCE = "shinqlx.log_exception"


@dataclasses.dataclass(frozen=True, slots=True)
class Failure:
    """One traceback of the log, named by its last line and the plugin of its innermost frame."""

    plugin: str
    summary: str
    blocked: bool


@dataclasses.dataclass(frozen=True, slots=True)
class LogSummary:
    """What a run left in the log."""

    failures: tuple[Failure, ...]
    failed_plugins: tuple[str, ...]
    other_errors: tuple[str, ...]

    @property
    def real_failures(self) -> tuple[Failure, ...]:
        """The tracebacks that the network block did not cause."""
        return tuple(failure for failure in self.failures if not failure.blocked)

    @property
    def findings(self) -> int:
        return len(self.real_failures) + len(self.failed_plugins) + len(self.other_errors)


def _starts_new_traceback(block: list[str], message: str) -> bool:
    """Whether `message` opens a traceback of its own and not the next one of a chain of exceptions."""
    if not message.startswith("Traceback (most recent call last)"):
        return False
    previous = next((line for line in reversed(block) if line.strip()), "")
    return not _CHAINED.match(previous)


def _failure(block: list[str]) -> Failure:
    plugins = [match.group("name") for message in block if (match := _PLUGIN_FILE.search(message))]
    summary = next((message for message in reversed(block) if message.strip()), "")
    return Failure(
        plugin=plugins[-1] if plugins else "",
        summary=summary.strip(),
        blocked=any(BLOCK_MARK in message for message in block),
    )


def summarize(text: str) -> LogSummary:
    """Groups the log into tracebacks, plugins that failed to load and other errors."""
    blocks: list[list[str]] = []
    failed_plugins: list[str] = []
    other_errors: list[str] = []
    in_traceback = False
    for line in text.splitlines():
        parsed = _LINE.match(line)
        if parsed is None:
            if in_traceback:
                blocks[-1].append(line)
            continue
        level, source, message = parsed.group("level", "source", "message")
        if source == _TRACEBACK_SOURCE and level == "ERROR":
            if not in_traceback or _starts_new_traceback(blocks[-1], message):
                blocks.append([])
            in_traceback = True
            blocks[-1].append(message)
            continue
        in_traceback = False
        if level not in {"ERROR", "CRITICAL"}:
            continue
        failed = _FAILED_PLUGIN.search(message)
        if failed:
            failed_plugins.append(failed.group("name"))
        else:
            other_errors.append(message)
    return LogSummary(tuple(_failure(block) for block in blocks), tuple(failed_plugins), tuple(other_errors))


def describe(summary: LogSummary) -> list[str]:
    """The lines of the report, with identical failures counted once."""
    counted = collections.Counter(summary.real_failures)
    lines = [
        f"tracebacks: {len(summary.failures)} "
        f"({len(summary.failures) - len(summary.real_failures)} caused by the network block)"
    ]
    lines += [f"  {count}x {failure.plugin or '?'}: {failure.summary}" for failure, count in counted.items()]
    lines.append(f"plugins that could not be loaded: {list(summary.failed_plugins) or 'none'}")
    lines.append(f"other errors: {len(summary.other_errors)}")
    lines += [f"  {message}" for message in summary.other_errors[:10]]
    return lines

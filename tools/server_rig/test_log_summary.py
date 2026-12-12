"""Tests of the log reading of the rig."""

import log_summary

TRACEBACK = """\
(10:00:00) [ERROR @ shinqlx.log_exception] Traceback (most recent call last):
(10:00:00) [ERROR @ shinqlx.log_exception]   File "/rig/run/plugins/example.py", line 10, in run
(10:00:00) [ERROR @ shinqlx.log_exception] ValueError: bad value
"""


def test_a_clean_log_has_no_findings() -> None:
    summary = log_summary.summarize("(10:00:00) [INFO @ shinqlx.late_init] We're good to go!\n")

    assert summary.findings == 0
    assert summary.failures == ()


def test_a_traceback_is_named_by_its_plugin_and_last_line() -> None:
    summary = log_summary.summarize(TRACEBACK)

    assert summary.failures == (log_summary.Failure("example", "ValueError: bad value", blocked=False),)
    assert summary.findings == 1


def test_a_traceback_with_the_block_mark_is_not_a_finding() -> None:
    text = TRACEBACK.replace("bad value", f"{log_summary.BLOCK_MARK}: example.invalid")

    summary = log_summary.summarize(text)

    assert summary.failures[0].blocked
    assert summary.findings == 0


def test_chained_exceptions_form_one_failure_with_the_last_plugin_frame() -> None:
    text = (
        "(10:00:00) [ERROR @ shinqlx.log_exception] Traceback (most recent call last):\n"
        '(10:00:00) [ERROR @ shinqlx.log_exception]   File "/rig/run/plugins/first.py", line 1, in a\n'
        "(10:00:00) [ERROR @ shinqlx.log_exception] OSError: low level\n"
        "(10:00:00) [ERROR @ shinqlx.log_exception] \n"
        "(10:00:00) [ERROR @ shinqlx.log_exception] The above exception was the direct cause of the following\n"
        "(10:00:00) [ERROR @ shinqlx.log_exception] Traceback (most recent call last):\n"
        '(10:00:00) [ERROR @ shinqlx.log_exception]   File "/rig/run/plugins/second.py", line 2, in b\n'
        "(10:00:00) [ERROR @ shinqlx.log_exception] RuntimeError: wrapped\n"
    )

    summary = log_summary.summarize(text)

    assert [(failure.plugin, failure.summary) for failure in summary.failures] == [("second", "RuntimeError: wrapped")]


def test_source_lines_without_a_prefix_stay_inside_the_traceback() -> None:
    text = (
        "(10:00:00) [ERROR @ shinqlx.log_exception] Traceback (most recent call last):\n"
        '(10:00:00) [ERROR @ shinqlx.log_exception]   File "/rig/run/plugins/example.py", line 1, in run\n'
        "    do_something()\n"
        '(10:00:00) [ERROR @ shinqlx.log_exception]   File "/rig/run/plugins/other.py", line 2, in do\n'
        "    raise ValueError\n"
        "(10:00:00) [ERROR @ shinqlx.log_exception] ValueError: bad value\n"
    )

    summary = log_summary.summarize(text)

    assert [(failure.plugin, failure.summary) for failure in summary.failures] == [("other", "ValueError: bad value")]


def test_two_tracebacks_with_an_info_line_between_stay_two_failures() -> None:
    text = TRACEBACK + "(10:00:01) [INFO @ shinqlx.x] between\n" + TRACEBACK

    assert len(log_summary.summarize(text).failures) == 2


def test_a_plugin_that_could_not_be_loaded_is_a_finding() -> None:
    text = (
        "(10:00:00) [ERROR @ shinqlx.load_preset_plugins] "
        "Plugin 'branding' from qlx_plugins could not be loaded, see the error above.\n"
    )

    summary = log_summary.summarize(text)

    assert summary.failed_plugins == ("branding",)
    assert summary.findings == 1


def test_other_error_lines_are_kept() -> None:
    summary = log_summary.summarize("(10:00:00) [ERROR @ shinqlx.thing] it broke\n")

    assert summary.other_errors == ("it broke",)


def test_the_description_counts_identical_failures_once() -> None:
    summary = log_summary.summarize(TRACEBACK * 2)

    lines = log_summary.describe(summary)

    assert "  2x example: ValueError: bad value" in lines

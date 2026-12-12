"""Runs Python code inside the server of a rig, for looking at it from outside: `rig.py <profile> rcon "pycmd CODE"`.

The engine ends a console command at a semicolon, so the code must not contain one.
"""

import traceback

import minqlx


def run(code: str) -> bool:
    try:
        exec(code, {"minqlx": minqlx})
    except Exception:
        minqlx.console_print(traceback.format_exc())
        return False
    return True


class rig_probe(minqlx.Plugin):
    def __init__(self) -> None:
        super().__init__()
        minqlx.register_handler("custom_command", run)

"""Tests for ``check_docstrings``."""

from __future__ import annotations

import types
import unittest

from check_docstrings import mismatches, summary

STUB = '''
class Player:
    """A player. More about it."""

    def kick(self) -> None:
        """Kick the player.

        Long text.
        """

    def undocumented(self) -> None: ...
    def only_in_stub(self) -> None:
        """Not part of the extension."""
'''


def extension(kick_docstring: str | None) -> types.SimpleNamespace:
    def kick() -> None:
        pass

    kick.__doc__ = kick_docstring
    player = type("Player", (), {"__doc__": "A player.", "kick": kick, "undocumented": kick})
    return types.SimpleNamespace(Player=player)


class SummaryTest(unittest.TestCase):
    def test_takes_the_first_sentence_over_several_lines(self) -> None:
        self.assertEqual(summary("The name of\n    the player. And more."), "The name of the player.")

    def test_removes_markup_and_shortens_references(self) -> None:
        references = ":meth:`~.Player.update`, :class:`Teams` and :data:`the weapons <shinqlx.WEAPONS>`"
        docstring = f"See {references}: ``x`` **y**."

        self.assertEqual(summary(docstring), "See update, Teams and the weapons: x y.")

    def test_skips_directives(self) -> None:
        self.assertEqual(summary("\n.. shinqlx-only::\n\nWhere the player is."), "Where the player is.")
        self.assertEqual(summary(".. seealso::\n   Elsewhere.\n\nThe state."), "The state.")

    def test_does_not_end_at_an_abbreviation(self) -> None:
        self.assertEqual(summary("A name, e.g. one. Two."), "A name, e.g. one.")


class MismatchesTest(unittest.TestCase):
    def test_accepts_the_summary_with_markdown(self) -> None:
        self.assertEqual(list(mismatches(extension("Kick the `player`."), STUB)), [])

    def test_reports_another_or_a_missing_docstring(self) -> None:
        for docstring in ("Kicks.", None):
            with self.subTest(docstring=docstring):
                messages = list(mismatches(extension(docstring), STUB))

                self.assertEqual(len(messages), 1)
                self.assertIn("Player.kick", messages[0])


if __name__ == "__main__":
    unittest.main()

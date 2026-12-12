"""Tests that the files for setting up a server are where maturin takes them from."""

import os
import pathlib
import unittest

import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[1]
SHARE = pathlib.Path("data") / "share" / "shinqlx"
SCRIPTS = ("run_server.sh", "run_server_shinqlx.sh")
FILES = (*SCRIPTS, "shinqlx_log.yml", "supervisor/quakelive.conf")


class PackagingTest(unittest.TestCase):
    """The wheel installs `<data>/data/share/shinqlx` into `share/shinqlx` of the Python environment."""

    def setUp(self) -> None:
        pyproject = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
        self.data_directory = ROOT / pyproject["tool"]["maturin"]["data"]

    def test_the_data_directory_of_maturin_holds_the_files(self) -> None:
        for name in FILES:
            with self.subTest(name=name):
                self.assertTrue((self.data_directory / SHARE / name).is_file())

    def test_the_start_scripts_are_executable(self) -> None:
        for name in SCRIPTS:
            with self.subTest(name=name):
                self.assertTrue(os.access(self.data_directory / SHARE / name, os.X_OK))

    def test_the_readme_names_every_installed_file(self) -> None:
        readme = (ROOT / "README.md").read_text(encoding="utf-8")
        for name in FILES:
            with self.subTest(name=name):
                self.assertIn(f"`{name}`", readme)


if __name__ == "__main__":
    unittest.main()

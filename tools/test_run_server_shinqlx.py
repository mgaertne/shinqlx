"""Tests of the start script run_server_shinqlx.sh with a fake server executable."""

import importlib.machinery
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPT = (
    pathlib.Path(__file__).resolve().parents[1] / "packaging" / "data" / "share" / "shinqlx" / "run_server_shinqlx.sh"
)
FAKE_SERVER = """#!/bin/bash
echo "preload=${LD_PRELOAD}"
echo "libpath=${LD_LIBRARY_PATH}"
echo "cwd=${PWD}"
echo "args=$*"
"""
OWN_SUFFIX = importlib.machinery.EXTENSION_SUFFIXES[0]
OTHER_SUFFIX = ".cpython-27-x86_64-linux-gnu.so"


class RunServerShinqlxTest(unittest.TestCase):
    """Runs a copy of the script next to a fake server in a temporary directory."""

    def setUp(self) -> None:
        self._directory = tempfile.TemporaryDirectory()
        self.addCleanup(self._directory.cleanup)
        self.root = pathlib.Path(self._directory.name).resolve()
        self.qlds = self.root / "qlds"
        self.qlds.mkdir()
        shutil.copy2(SCRIPT, self.qlds / SCRIPT.name)
        for name in ("qzeroded.x64", "qzeroded.x86"):
            server = self.qlds / name
            server.write_text(FAKE_SERVER, encoding="utf-8")
            server.chmod(0o755)
        self.python_dir = self.root / "bin"
        self.python_dir.mkdir()
        (self.python_dir / "python3").symlink_to(sys.executable)
        self.site = self.root / "site"
        (self.site / "shinqlx").mkdir(parents=True)

    def run_script(
        self, *arguments: str, cwd: pathlib.Path | None = None, **environment: str
    ) -> subprocess.CompletedProcess[str]:
        env = {
            "PATH": f"{self.python_dir}{os.pathsep}/usr/bin{os.pathsep}/bin",
            "PYTHONPATH": str(self.site),
            **environment,
        }
        return subprocess.run(
            ["bash", str(self.qlds / SCRIPT.name) if cwd is None else f"qlds/{SCRIPT.name}", *arguments],
            cwd=cwd or self.root,
            env=env,
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )

    def install_library(self, suffix: str = OWN_SUFFIX) -> pathlib.Path:
        library = self.site / "shinqlx" / f"shinqlx{suffix}"
        library.write_bytes(b"")
        return library

    @staticmethod
    def fields(result: subprocess.CompletedProcess[str]) -> dict[str, str]:
        return dict(line.split("=", 1) for line in result.stdout.splitlines() if "=" in line)

    def test_preloads_the_library_of_the_python_environment(self) -> None:
        library = self.install_library()

        result = self.run_script("+set", "net_port", "27960")

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.fields(result)["preload"], str(library))
        self.assertEqual(self.fields(result)["args"], "+set net_port 27960")

    def test_takes_the_library_that_fits_the_running_python(self) -> None:
        library = self.install_library()
        self.install_library(OTHER_SUFFIX)

        result = self.run_script()

        self.assertEqual(self.fields(result)["preload"], str(library))

    def test_stops_without_starting_the_server_if_there_is_no_library(self) -> None:
        self.install_library(OTHER_SUFFIX)

        result = self.run_script()

        self.assertEqual(result.returncode, 1)
        self.assertIn("shinqlx library not found", result.stderr)
        self.assertNotIn("preload=", result.stdout)

    def test_stops_if_shinqlx_is_not_installed_at_all(self) -> None:
        shutil.rmtree(self.site / "shinqlx")

        result = self.run_script()

        self.assertEqual(result.returncode, 1)
        self.assertNotIn("preload=", result.stdout)

    def test_the_environment_variable_names_another_library(self) -> None:
        library = self.root / "other.so"
        library.write_bytes(b"")

        result = self.run_script(SHINQLX_LIBRARY=str(library))

        self.assertEqual(self.fields(result)["preload"], str(library))

    def test_a_named_library_that_does_not_exist_is_an_error(self) -> None:
        self.install_library()

        result = self.run_script(SHINQLX_LIBRARY=str(self.root / "missing.so"))

        self.assertEqual(result.returncode, 1)
        self.assertNotIn("preload=", result.stdout)

    def test_keeps_the_preloads_that_are_already_set(self) -> None:
        library = self.install_library()

        result = self.run_script(LD_PRELOAD="libother.so")

        self.assertEqual(self.fields(result)["preload"], f"libother.so:{library}")

    def test_runs_the_server_from_its_directory_when_started_by_a_relative_path(self) -> None:
        self.install_library()

        result = self.run_script(cwd=self.root)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.fields(result)["cwd"], str(self.qlds))
        self.assertEqual(self.fields(result)["libpath"], f"{self.qlds}/linux64")

    def test_a_missing_server_executable_is_an_error(self) -> None:
        self.install_library()
        for name in ("qzeroded.x64", "qzeroded.x86"):
            (self.qlds / name).unlink()

        result = self.run_script()

        self.assertEqual(result.returncode, 1)
        self.assertIn("not found", result.stderr)


if __name__ == "__main__":
    unittest.main()

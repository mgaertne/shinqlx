"""Tests of the example script run_server.sh with a fake start script."""

import pathlib
import shutil
import subprocess
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parents[1] / "packaging" / "data" / "share" / "shinqlx" / "run_server.sh"
FAKE_START_SCRIPT = '#!/bin/bash\nprintf "%s\\n" "$@"\n'


class RunServerTest(unittest.TestCase):
    """The passwords of every server come from its own files."""

    def setUp(self) -> None:
        self.directory = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.directory)
        self.home = self.directory / "home"
        self.server = self.directory / "qlds"
        self.server.mkdir()
        shutil.copy(SCRIPT, self.server / "run_server.sh")
        start_script = self.server / "run_server_shinqlx.sh"
        start_script.write_text(FAKE_START_SCRIPT, encoding="utf-8")
        start_script.chmod(0o755)
        for instance, port in enumerate((27960, 27961)):
            self.add_server(port, f"rcon-{instance}", f"stats-{instance}")

    def add_server(self, port: int, rcon: str, stats: str) -> None:
        homepath = self.home / ".quakelive" / str(port)
        (homepath / ".venv" / "bin").mkdir(parents=True)
        (homepath / ".venv" / "bin" / "activate").write_text("", encoding="utf-8")
        for name, password in (("zmq_rcon_password", rcon), ("zmq_stats_password", stats)):
            path = homepath / name
            path.write_text(f"{password}\n", encoding="utf-8")
            path.chmod(0o600)

    def password_file(self, port: int, name: str) -> pathlib.Path:
        return self.home / ".quakelive" / str(port) / name

    def run_script(self, instance: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            ["/bin/bash", str(self.server / "run_server.sh"), instance],
            env={"HOME": str(self.home), "PATH": "/usr/bin:/bin"},
            capture_output=True,
            text=True,
            check=False,
        )

    def test_every_server_gets_its_own_passwords(self) -> None:
        for instance, port in (("0", 27960), ("1", 27961)):
            with self.subTest(port=port):
                result = self.run_script(instance)
                arguments = result.stdout.splitlines()

                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn(f"rcon-{instance}", arguments)
                self.assertIn(f"stats-{instance}", arguments)
                self.assertIn(str(port), arguments)
                self.assertIn(str(port + 1000), arguments)

    def test_a_missing_password_file_stops_the_server(self) -> None:
        self.password_file(27961, "zmq_stats_password").unlink()

        result = self.run_script("1")

        self.assertEqual(result.returncode, 1)
        self.assertIn("zmq_stats_password is missing", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_an_empty_password_file_stops_the_server(self) -> None:
        self.password_file(27960, "zmq_rcon_password").write_text("\n", encoding="utf-8")

        result = self.run_script("0")

        self.assertEqual(result.returncode, 1)
        self.assertIn("is empty", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_a_password_file_that_others_can_read_stops_the_server(self) -> None:
        self.password_file(27960, "zmq_rcon_password").chmod(0o644)

        result = self.run_script("0")

        self.assertEqual(result.returncode, 1)
        self.assertIn("must not be accessible to others", result.stderr)
        self.assertNotIn("rcon-0", result.stdout)

    def test_the_passwords_of_another_server_are_not_used(self) -> None:
        result = self.run_script("0")

        self.assertNotIn("rcon-1", result.stdout)
        self.assertNotIn("stats-1", result.stdout)


if __name__ == "__main__":
    unittest.main()

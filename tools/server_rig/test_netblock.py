"""Tests of the network block, run in a child interpreter because `sitecustomize` loads at start-up.

Only documentation addresses (RFC 5737, `.invalid`) are used as targets that must be blocked.
"""

import os
import pathlib
import socket
import subprocess
import sys
import textwrap

import pytest

NETBLOCK_DIR = pathlib.Path(__file__).parent / "netblock"


def run_child(code: str, log: pathlib.Path) -> subprocess.CompletedProcess[str]:
    env = dict(os.environ, PYTHONPATH=str(NETBLOCK_DIR), RIG_NETBLOCK_LOG=str(log))
    return subprocess.run(
        [sys.executable, "-c", textwrap.dedent(code)],
        env=env,
        capture_output=True,
        text=True,
        timeout=20,
        check=False,
    )


@pytest.fixture(name="log")
def log_fixture(tmp_path: pathlib.Path) -> pathlib.Path:
    return tmp_path / "netblock.log"


def test_connect_to_a_documentation_address_is_refused_at_once(log: pathlib.Path) -> None:
    result = run_child(
        """
        import socket
        try:
            socket.create_connection(("192.0.2.7", 80), timeout=5)
        except ConnectionRefusedError as error:
            print("refused", error)
        """,
        log,
    )

    assert result.stdout.startswith("refused"), result.stderr
    assert "connect ('192.0.2.7', 80)" in log.read_text(encoding="utf-8")


def test_connect_ex_reports_refused_without_raising(log: pathlib.Path) -> None:
    result = run_child(
        """
        import errno, socket
        sock = socket.socket()
        print(sock.connect_ex(("192.0.2.7", 80)) == errno.ECONNREFUSED)
        """,
        log,
    )

    assert result.stdout.strip() == "True", result.stderr


def test_lookup_of_an_invalid_name_fails_and_is_logged(log: pathlib.Path) -> None:
    result = run_child(
        """
        import socket
        try:
            socket.getaddrinfo("example.invalid", 443)
        except socket.gaierror:
            print("gaierror")
        """,
        log,
    )

    assert result.stdout.strip() == "gaierror", result.stderr
    assert "dns example.invalid" in log.read_text(encoding="utf-8")


def test_udp_to_a_documentation_address_is_refused(log: pathlib.Path) -> None:
    result = run_child(
        """
        import socket
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        try:
            sock.sendto(b"x", ("192.0.2.7", 9))
        except PermissionError:
            print("blocked")
        """,
        log,
    )

    assert result.stdout.strip() == "blocked", result.stderr


def test_loopback_connections_still_work(log: pathlib.Path) -> None:
    result = run_child(
        """
        import socket
        server = socket.socket()
        server.bind(("127.0.0.1", 0))
        server.listen()
        client = socket.create_connection(server.getsockname(), timeout=5)
        print("connected", client.getpeername()[0])
        """,
        log,
    )

    assert result.stdout.strip() == "connected 127.0.0.1", result.stderr
    assert not log.exists()


def run_redirected(code: str, log: pathlib.Path, hosts: str, port: int) -> subprocess.CompletedProcess[str]:
    env = dict(
        os.environ,
        PYTHONPATH=str(NETBLOCK_DIR),
        RIG_NETBLOCK_LOG=str(log),
        RIG_REDIRECT_HOSTS=hosts,
        RIG_REDIRECT_PORT=str(port),
    )
    return subprocess.run(
        [sys.executable, "-c", textwrap.dedent(code)],
        env=env,
        capture_output=True,
        text=True,
        timeout=20,
        check=False,
    )


@pytest.fixture(name="listener")
def listener_fixture():
    with socket.socket() as server:
        server.bind(("127.0.0.1", 0))
        server.listen()
        yield server


def test_a_redirected_name_resolves_to_the_loopback_port(log: pathlib.Path, listener: socket.socket) -> None:
    port = listener.getsockname()[1]

    result = run_redirected(
        """
        import socket
        print(socket.getaddrinfo("ratings.example.invalid", 80, type=socket.SOCK_STREAM)[0][4])
        """,
        log,
        "ratings.example.invalid",
        port,
    )

    assert result.stdout.strip() == f"('127.0.0.1', {port})", result.stderr
    assert "redirect ratings.example.invalid" in log.read_text(encoding="utf-8")


def test_a_redirected_ip_literal_connects_to_the_loopback_port(log: pathlib.Path, listener: socket.socket) -> None:
    port = listener.getsockname()[1]

    result = run_redirected(
        """
        import socket
        client = socket.create_connection(("192.0.2.7", 7081), timeout=5)
        print("connected", client.getpeername()[1] != 7081)
        """,
        log,
        "192.0.2.7",
        port,
    )

    assert result.stdout.strip() == "connected True", result.stderr
    assert "redirect 192.0.2.7" in log.read_text(encoding="utf-8")


def test_hosts_that_are_not_redirected_stay_blocked(log: pathlib.Path, listener: socket.socket) -> None:
    result = run_redirected(
        """
        import socket
        try:
            socket.create_connection(("192.0.2.8", 80), timeout=5)
        except ConnectionRefusedError:
            print("refused")
        """,
        log,
        "192.0.2.7",
        listener.getsockname()[1],
    )

    assert result.stdout.strip() == "refused", result.stderr


def test_unix_sockets_are_not_blocked(log: pathlib.Path, tmp_path: pathlib.Path) -> None:
    path = tmp_path / "s.sock"
    result = run_child(
        f"""
        import socket
        server = socket.socket(socket.AF_UNIX)
        server.bind({str(path)!r})
        server.listen()
        client = socket.socket(socket.AF_UNIX)
        client.connect({str(path)!r})
        print("unix ok")
        """,
        log,
    )

    assert result.stdout.strip() == "unix ok", result.stderr

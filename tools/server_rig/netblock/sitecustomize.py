"""Keeps the Python plugins of a rig server on the loopback interface.

Python imports this module at start-up when its directory is on `PYTHONPATH`. Every connection and every
name lookup that does not stay on the machine fails, and each attempt is appended to the file named by
`RIG_NETBLOCK_LOG`, so the rig can tell which plugin wanted to phone home.

The hosts in `RIG_REDIRECT_HOSTS` (comma separated, names or IP literals) are the exception: they resolve to the
loopback interface and connect to `RIG_REDIRECT_PORT`, where the rig serves invented answers in their place.
"""

import errno
import ipaddress
import os
import socket
import time

_LOG_PATH = os.environ.get("RIG_NETBLOCK_LOG")
_LOOPBACK = "127.0.0.1"
_REDIRECT_HOSTS = frozenset(host for host in os.environ.get("RIG_REDIRECT_HOSTS", "").split(",") if host)
_REDIRECT_PORT = int(os.environ.get("RIG_REDIRECT_PORT", "0"))
_LOCAL_NAMES = frozenset({"localhost", "localhost.localdomain"})
_INTERNET_FAMILIES = frozenset({socket.AF_INET, socket.AF_INET6})


def _is_local(host: object) -> bool:
    if host is None or host == "":
        return True
    if isinstance(host, bytes):
        host = host.decode("ascii", "replace")
    if host in _LOCAL_NAMES:
        return True
    try:
        address = ipaddress.ip_address(str(host))
    except ValueError:
        return False
    return address.is_loopback or address.is_unspecified


def _is_ip_literal(host: object) -> bool:
    try:
        ipaddress.ip_address(host.decode() if isinstance(host, bytes) else str(host))
    except ValueError:
        return False
    return True


def _note(kind: str, target: object) -> None:
    if not _LOG_PATH:
        return
    with open(_LOG_PATH, "a", encoding="utf-8") as log:
        log.write(f"{time.time():.3f} {kind} {target}\n")


def _remote_host(address: object) -> object:
    return address[0] if isinstance(address, tuple) else None


def _blocked(sock: socket.socket, address: object) -> bool:
    return sock.family in _INTERNET_FAMILIES and not _is_local(_remote_host(address))


_getaddrinfo = socket.getaddrinfo
_connect = socket.socket.connect
_connect_ex = socket.socket.connect_ex
_sendto = socket.socket.sendto


def _redirected(host: object) -> bool:
    if isinstance(host, bytes):
        host = host.decode("ascii", "replace")
    return isinstance(host, str) and host in _REDIRECT_HOSTS


def _redirect_address(address: object) -> object:
    if isinstance(address, tuple) and _redirected(address[0]):
        _note("redirect", address)
        return (_LOOPBACK, _REDIRECT_PORT, *address[2:])
    return address


def _guarded_getaddrinfo(host, *args, **kwargs):
    if _redirected(host):
        _note("redirect", host)
        kwargs.pop("port", None)
        return _getaddrinfo(_LOOPBACK, _REDIRECT_PORT, *args[1:], **kwargs)
    if not _is_local(host) and not _is_ip_literal(host):
        _note("dns", host)
        raise socket.gaierror(socket.EAI_NONAME, f"blocked by the rig: {host}")
    return _getaddrinfo(host, *args, **kwargs)


def _guarded_connect(self, address):
    address = _redirect_address(address)
    if _blocked(self, address):
        _note("connect", address)
        raise ConnectionRefusedError(errno.ECONNREFUSED, f"blocked by the rig: {address}")
    return _connect(self, address)


def _guarded_connect_ex(self, address):
    address = _redirect_address(address)
    if _blocked(self, address):
        _note("connect", address)
        return errno.ECONNREFUSED
    return _connect_ex(self, address)


def _guarded_sendto(self, data, *args):
    if args and _blocked(self, args[-1]):
        _note("sendto", args[-1])
        raise PermissionError(errno.EPERM, f"blocked by the rig: {args[-1]}")
    return _sendto(self, data, *args)


socket.getaddrinfo = _guarded_getaddrinfo
socket.socket.connect = _guarded_connect
socket.socket.connect_ex = _guarded_connect_ex
socket.socket.sendto = _guarded_sendto

"""Serves an in-memory Redis on the loopback interface for a rig server.

Run it with the Python of the rig environment, which has `fakeredis` installed:
`python fake_redis.py PORT`.
"""

import sys

import fakeredis


def main() -> None:
    port = int(sys.argv[1])
    server = fakeredis.TcpFakeServer(("127.0.0.1", port), server_type="redis")
    server.serve_forever()


if __name__ == "__main__":
    main()

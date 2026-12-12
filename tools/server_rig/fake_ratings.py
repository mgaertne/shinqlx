"""Serves invented ratings in the format of the rating services that plugins ask, on the loopback interface.

Run it with `python fake_ratings.py PORT`. The path is `/<api>/<steam id>[+<steam id>...]`, where `<api>` is
`elo`, `elo_b`, `elo/map_based`, `elo/bn,map_based` and so on. Every steam id gets the same ratings for the same
api on every run, so that a rerun of the rig compares like with like.
"""

import hashlib
import http.server
import json
import sys

GAMETYPES = ("ca", "ctf", "duel", "ffa", "ft", "tdm")
LOWEST_ELO = 900
ELO_SPAN = 800
LOWEST_GAMES = 10
GAMES_SPAN = 200


def _number(seed: str, span: int) -> int:
    return int.from_bytes(hashlib.sha256(seed.encode("ascii")).digest()[:4], "big") % span


def player_ratings(api: str, steam_id: str) -> dict[str, dict[str, int]]:
    """The invented ratings of one player for every game type."""
    return {
        gametype: {
            "elo": LOWEST_ELO + _number(f"{api}/{steam_id}/{gametype}/elo", ELO_SPAN),
            "games": LOWEST_GAMES + _number(f"{api}/{steam_id}/{gametype}/games", GAMES_SPAN),
        }
        for gametype in GAMETYPES
    }


def split_path(path: str) -> tuple[str, list[str]] | None:
    """The api and the steam ids of a request path, or `None` when the path asks for none."""
    segments = [segment for segment in path.split("?")[0].split("/") if segment]
    if len(segments) < 2:
        return None
    last = segments[-1].removesuffix(".json")
    steam_ids = [part for part in last.split("+") if part]
    if not steam_ids or not all(part.isdigit() for part in steam_ids):
        return None
    return "/".join(segments[:-1]), steam_ids


def response_for(path: str) -> tuple[int, dict[str, object]]:
    """The status and the JSON body for a request path."""
    parsed = split_path(path)
    if parsed is None:
        return 404, {"error": "unknown path"}
    api, steam_ids = parsed
    if api == "aliases":
        return 200, {"aliases": []}
    ratings = {steam_id: player_ratings(api, steam_id) for steam_id in steam_ids}
    return 200, {
        "players": [{"steamid": steam_id, **ratings[steam_id]} for steam_id in steam_ids],
        "playerinfo": {
            steam_id: {"privacy": "public", "ratings": ratings[steam_id], "steamid": steam_id} for steam_id in steam_ids
        },
        "deactivated": False,
    }


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self) -> None:
        status, body = response_for(self.path)
        payload = json.dumps(body).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def log_message(self, format: str, *args: object) -> None:
        sys.stderr.write(f"{self.command} {self.path}\n")


def main() -> None:
    port = int(sys.argv[1])
    http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()


if __name__ == "__main__":
    main()

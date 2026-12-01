# ql_demo

Converts the match recordings of shinqlx (`.dm_sqx`) to Quake Live demos (`.dm_91`).

A recording holds the view of every player of a match. `ql_demo` runs offline on a copy of the file; the server is not
involved.

## Usage

```console
ql_demo info <recording>
ql_demo export [-c CLIENT]... [-p NAME]... [-d FOLDER] [--no-private] <recording>...
```

`info` shows the map, the length, why the recording ended and who played when:

```console
$ ql_demo info 20260101_200000_campgrounds.dm_sqx
map: campgrounds
factory: ca
sv_fps: 40
shinqlx: 0.9.1
started: 1767297600
length: 31:12 (74880 frames)
end: the match ended
client    from   until  name
     0    0:00   31:12  Alice
     1    0:08   12:40  Bob
     1   13:05   31:12  Carol
```

`export` writes one demo for every line of that list in a single pass over the recording.

- `-c`/`--client` picks client numbers, `-p`/`--player` picks players by a part of their name, ignoring case and color
  codes. Both may be repeated; a player matching any of them is exported. Without either, everyone is exported.
- `-d`/`--directory` is the folder for the demos, created if needed. Without it they are written next to the recording.
- A demo is named `<recording>_client<number>_<name>.dm_91`; a further stay of the same client number gets `_2`, `_3`
  and so on. Existing files are never overwritten.
- Several recordings can be given at once, for example with `*.dm_sqx` in a shell that expands it. If one
  fails, the others are still converted and the exit code is not zero.
- A recording that was cut off, for example by a crash, is converted up to its last complete record.

A demo runs from the moment its player joins until the player leaves. It contains the messages that player got from the
server, including team chat and tells, which `--no-private` leaves out. Other messages sent to this player alone, such as
the answers of server plugins, stay in the demo, so look at a demo before passing it on. A recording contains all
messages of *all* players.

The picture of the game in a demo is deliberately fuller than in one that the game client records: it holds the entities
outside the view of its player, and the health, armor and location of the opponents. That makes it easier to check for
wall hacks, for which a demo of the client may lack the players who could not be seen.

Play a demo by copying it into the `demos` folder of the client and entering `demo <name>` in the console.

## QL Deck

[`ql_deck`](../ql_deck/README.md) shows the recordings of a folder with their players and converts them
without the command line.

## Recording

Recording is part of shinqlx behind the Cargo feature `demo-recording`, which is off by default and experimental. The
documentation page [Recording matches](https://shinqlx.readthedocs.io/en/latest/demos.html) explains how to set it up,
its cvars, which recordings are kept and for how long, and what to consider for the privacy of the players.

## Format

[FORMAT.md](../ql_sqx/FORMAT.md) describes the format of the recordings. The library
[`ql_sqx`](../ql_sqx) reads and writes the recordings, for the server as well as for `ql_demo`. The format
is versioned: `ql_demo` reads every version from 2, that of shinqlx 0.9.0, up to its own, and asks for a newer build
for a recording of a newer version.

To analyze a recording, feed every record of `ArchiveReader` to a `Timeline`. It tells kills, shots, damage, rounds,
scores, teams and the warmup with their server times; the states in the frames give positions, view angles, health,
armor, weapons and ammunition. The `Inputs` records hold the commands of the players.

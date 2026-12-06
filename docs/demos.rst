.. _demos:
.. currentmodule:: shinqlx

#################
Recording matches
#################

.. shinqlx-only::

   The whole page: minqlx does not record demos.

.. cargo-feature:: demo-recording

shinqlx can record the matches of a server on the server itself, with the view of every player, for example so that an
admin can look at a match again after someone has reported a suspected cheater. The recordings are converted to Quake
Live demos (``.dm_91``) afterwards.

The feature is experimental. It has been tried with bots and exported demos have been played in wolfcamql, but not yet
verified in the game client.

Setting it up
=============

#. Build shinqlx with the Cargo feature ``demo-recording``, which is off by default. A plain ``pip install shinqlx``
   does not contain it. The build needs the Rust nightly toolchain with the component ``rust-src``; if nightly is not
   your default toolchain, set ``RUSTUP_TOOLCHAIN=nightly``. To build and install the release from PyPI, in the Python
   environment of the server with `uv <https://docs.astral.sh/uv/>`_:

   .. code-block:: shell

      uv pip install --no-binary shinqlx --refresh-package shinqlx --reinstall-package shinqlx \
        --config-settings 'build-args=--features demo-recording' shinqlx

   or with ``pip``:

   .. code-block:: shell

      pip install --no-binary shinqlx --no-cache-dir --force-reinstall \
        --config-settings 'build-args=--features demo-recording' shinqlx

   To build from the source tree instead:

   .. code-block:: shell

      maturin build --release --features demo-recording
      pip install --force-reinstall target/wheels/shinqlx-*.whl

   The same is needed after every update of shinqlx. Restart the server afterwards. How to combine it with other
   features is described in :ref:`Optional features <features-install>`.

#. Switch recording on in the server configuration:

   .. code-block:: none

      set qlx_demoRecord "1"

#. To let players ask for a match to be kept, add the built-in plugin ``demos`` to ``qlx_plugins``:

   .. code-block:: none

      set qlx_plugins "..., r!demos"

The server logs ``Recording to <file>`` when a recording starts, and ``!demostatus`` shows what the recorder is doing.

What is recorded
================

One file holds the warmup and the match that follows it. Its name is ``YYYYMMDD_HHmmSS_mapname.dm_sqx``, after its
start in UTC. An empty server is not recorded. A recording ends

* when the game returns to the warmup after a match, finished or aborted,
* when the map ends,
* when the last player leaves, bots included, or the last human (see ``qlx_demoRequireHuman``),
* after ``qlx_demoMaxMinutes``, continuing in a new file,
* when recording is switched off or there is no disk space left,
* when the server cannot write fast enough; the next attempt follows a minute later, as after a failed start.

A recording holds what the server knows in every frame: all players and the other entities of the game, with the
messages sent to the players. With ``qlx_demoUsercmds`` it also holds the inputs of the players. Without them, the view
angles are only known as often as the server runs frames (``sv_fps``, 40 by default) and at every shot.

Next to each recording the server keeps a file of the same name ending in ``.json`` with the map, the factory, start
and end, the game type, the version of the format (``format``), whether a match was played, who was in the game with
their SteamIDs, and the requests to keep the recording. Of a match it also holds the identifier the stats of the game
give it (``match_guid``), how it ended (``result``) and the scores. Who is in the game is looked up once a second. The
recording itself contains the stats messages of the game, as the ZMQ stats socket carries them, whether that socket is
enabled or not.

Cvars
=====

They are read once a second while the server runs.

================================ ======================= ==============================================================
cvar                             default                 description
================================ ======================= ==============================================================
``qlx_demoRecord``               ``0``                   ``1`` records matches.
``qlx_demoDir``                  ``<fs_homepath>/demos`` Where the recordings are stored. Give every server its own.
``qlx_demoRequireHuman``         ``1``                   Record only while someone other than a bot is connected,
                                                         spectators included.
``qlx_demoMaxMinutes``           ``90``                  Continue in a new file after this time.
``qlx_demoKeepUnrequestedHours`` ``24``                  Delete recordings nobody asked for after this time.
``qlx_demoKeepRequestedDays``    ``30``                  Delete requested recordings after this time.
``qlx_demoMaxTotalMB``           ``5120``                Delete the oldest recordings once all together are larger.
``qlx_demoMinFreeMB``            ``1024``                Delete the oldest recordings while the disk has less free
                                                         space.
``qlx_demoUsercmds``             ``1``                   Record the commands of the players: pressed keys and view
                                                         angles, every time the game runs one.
``qlx_demoRequestPermission``    ``1``                   Permission level for ``!request demo`` of the plugin
                                                         ``demos``, read when the plugin is loaded. ``0`` lets
                                                         everyone ask.
``qlx_demoReview``               ``1``                   Look through every finished recording of a match for
                                                         moments worth a review, see below.
``qlx_demoReviewWarmup``         ``0``                   ``1`` looks at the warmup too, and at recordings without a
                                                         match.
``qlx_demoAutoRequest``          ``1``                   Ask to keep a recording with a suspicious finding.
``qlx_demoReviewAfkSeconds``     ``15``                  Seconds without any input that make a finding ``afk``.
``qlx_demoReviewTeamDamage``     ``100``                 Damage to team mates that makes a finding ``team_damage``.
``qlx_demoReviewGapMs``          ``100``                 A pause between two commands, in milliseconds, that counts
                                                         as a gap.
``qlx_demoReviewGaps``           ``5``                   Gaps of one player that make a finding ``connection``.
``qlx_demoReviewRailHits``       ``6``                   Railgun hits in the first command on the target that make a
                                                         finding ``rail_first_command``, together with:
``qlx_demoReviewRailPercent``    ``25``                  their share of all railgun hits of the player in percent.
``qlx_demoReviewTrackFrames``    ``300``                 Firing frames with a hitscan weapon (machinegun, shotgun,
                                                         lightning gun, railgun) that a player needs to be compared
                                                         with the others, for a finding ``tracking``.
``qlx_demoReviewTrackPercent``   ``15``                  The share of these frames with the view on an enemy, in
                                                         percent, and
``qlx_demoReviewTrackFactor``    ``3``                   how many times the average share of the other players it has
                                                         to be.
================================ ======================= ==============================================================

For the times and sizes, ``0`` means no limit. The review cvars are read when a recording starts and apply to it.

Review
======

When a recording of a match is complete, the thread that wrote it looks through it for moments worth a look by an admin
and notes them in its ``.json`` file, before ``demo_finished`` tells the plugins about it. The findings are hints for a
human, never a verdict: whether a rule was broken and what follows is up to the admins.

====================== ====================================================================================
finding                what it means
====================== ====================================================================================
``afk``                no input at all while alive in a running round
``team_damage``        health and armor team mates lost through the player, telefrags aside
``connection``         the commands of the player paused again and again
``rail_first_command`` *suspicious:* railgun hits fired in the very first command that aimed at the target
``tracking``           *suspicious:* the view stayed on an enemy while firing a hitscan weapon far more often than that of
                       the other players
====================== ====================================================================================

``tracking`` compares the players of one recording with each other, so it needs at least two players who fire enough.
Bots, whom the game gives no SteamID, are neither judged nor part of the average, and spectators do not count. On a
server with a single strong player it can still find nothing, because there is nobody to compare with.

``connection`` and ``rail_first_command`` need the inputs of the players (``qlx_demoUsercmds 1``). The ``.json`` file
holds every finding with the player, what was measured and the moments to look at in milliseconds since the begin of the
recording (``findings``), and the thresholds that were used (``review``). The log names the findings of every review.

A suspicious finding asks to keep the recording, like ``!request demo`` does, with the players and what was measured as
the reason; the log warns about it. Such a request has ``"source": "auto"`` and is kept as long as the others. ``ql_deck``
shows ``auto`` in the list of recordings when only the review asked to keep one, and the findings as moments of its
preview; ``!demos`` says ``requested by the review``. Nobody is told in the game.

Plugins find the findings in :attr:`Recording.findings` (:class:`DemoFinding`), already in ``demo_finished``;
:attr:`Recording.reviewed` tells a recording without findings from one that was not looked through, and
:attr:`DemoRequest.source` a request of the review (``auto``) from one of a player or plugin (``manual``).

The defaults were found on 81 matches of human players, in which no finding was suspicious and the others were rare.
Better players than these may reach a threshold without breaking a rule. ``ql_demo findings`` looks through recordings
with other thresholds and counts the findings of each kind, to choose them for your server:

.. code-block:: shell

   ql_demo findings --rail-first-hits 8 --rail-first-percent 30 *.dm_sqx

Keeping and deleting
====================

A recording is deleted ``qlx_demoKeepUnrequestedHours`` after its end, unless someone has asked to keep it. A player
asks with ``!request demo [reason]``, a plugin with :func:`request_demo`. In the warmup after a match the request means
that match.

The size limit and the free space delete the oldest recordings nobody asked for first, requested ones only when no
others are left; the log warns about each of those. If the disk runs full, recordings are deleted even when other files
fill it. If that is not enough, recording pauses until there is room again.

The limits are applied about once a minute and are applied in a server with the feature even while ``qlx_demoRecord``
is ``0``. Only files named like recordings and their ``.json`` files are ever deleted, but all of those in the
directory: copy a recording elsewhere to keep it for good.

Disk space and server load
==========================

The state is collected at the end of each game frame on the thread of the server and written by a separate thread, for
which the machine should have a core to spare. These values were measured with 32 bots in free for all on a laptop,
with inputs recorded:

===================================== ==================== ====================
per frame, unless stated otherwise    ``sv_fps`` 40        ``sv_fps`` 125
===================================== ==================== ====================
time of a frame                       25 ms                8 ms
recording on the server thread, mean  about 0.19 ms (0.8%) about 0.14 ms (1.8%)
slowest frame of the recording        2.3 ms               1.8 ms
processor time of the writing thread  2.5% of a core       5% of a core
growth of a recording                 65 KB per second     152 KB per second
45 minutes                            about 175 MB         about 410 MB
45 minutes without inputs             about 139 MB         about 303 MB
exported demo, for each player        22 KB per second     49 KB per second
===================================== ==================== ====================

Fewer players need less: with 12 to 16 bots at ``sv_fps`` 40 and without inputs, a recording grew by 14 to 20 KB per
second. Starting a recording took about 2 milliseconds. Matches with human players have not been measured, and their
clients may send more inputs than bots do. When a recording ends, the log shows the times of your server.

Recommendations for ``sv_fps`` 125
----------------------------------

The feature :ref:`fps-patch <feature-fps-patch>` raises the default of ``sv_fps`` to 125 and accepts rates up to 250. Recording at 125 is no
problem for the processor, but plan the disk space:

* The default of ``qlx_demoMaxTotalMB`` holds only about 9 hours of recordings of 32 players, compared to 22 hours at
  40. Raise it to what you want to keep (20480 holds about 37 hours) or lower ``qlx_demoKeepUnrequestedHours``.
* Leave ``qlx_demoUsercmds`` on. If space is short, switching it off saves about a quarter; every frame still holds the
  view angles, but the pressed keys are lost.
* Compressing recordings you want to archive saves 12% (``zstd -3``) to 19% (``zstd -19``).

Whether demos exported from a server at 125 play back well has not been tested.

Getting demos
=============

The tool ``ql_demo`` converts a copy of a recording on any machine, without involving the server. Build it in the source
tree with ``cargo build --release -p ql_demo``:

.. code-block:: shell

   ql_demo info 20260101_200000_campgrounds.dm_sqx
   ql_demo export -p alice -d demos 20260101_200000_campgrounds.dm_sqx

Its `README <https://github.com/mgaertne/shinqlx/blob/main/ql_demo/README.md>`_ describes all options. Play a demo by
copying it into the ``demos`` folder of the client and entering ``demo <name>`` in the console.

``ql_deck`` shows the recordings of a folder, or of the server over SSH, with their players and the requests to keep
them, previews a recording in three dimensions, and converts a chosen recording for chosen players. Build it with
``cargo build --release -p ql_deck``; its
`README <https://github.com/mgaertne/shinqlx/blob/main/ql_deck/README.md>`__ tells more.

The recordings carry the version of their format. ``ql_demo`` reads the recordings of older versions as well; for a
recording of a newer version than it knows, it asks for a newer build.

An exported demo deliberately shows more than one that the game client records: the entities outside the view of its
player, and the health, armor and location of the opponents. That makes it easier to check for wall hacks.

Plugins can do the same on the server with :func:`export_demo`, and the event ``demo_finished``
(:class:`DemoFinishedDispatcher`) tells them about each finished recording:

.. code-block:: python

   import os

   import shinqlx


   class demo_export(shinqlx.Plugin):
       def __init__(self):
           super().__init__()
           self.add_hook("demo_finished", self.handle_demo_finished)

       def handle_demo_finished(self, recording):
           if recording.requests:
               self.export(recording.name)

       @shinqlx.thread
       def export(self, name):
           directory = os.path.join(self.get_cvar("fs_homepath"), "exported_demos")
           shinqlx.export_demo(name, directory, include_private=False)

The plugin exports the demos of a recording that was requested while it ran. Cleaning up ``exported_demos`` is its own
task; the limits above do not apply there.

Privacy
=======

A recording contains the messages of *all* players, including team chat and tells, and its ``.json`` file their
SteamIDs. With ``qlx_demoUsercmds 1`` it also holds when every player pressed which keys and where they looked. Treat both as confidential, restrict who can read the directory, and tell your players that the server
records. ``ql_demo export --no-private`` and ``include_private=False`` leave team chat and tells out of a demo. Other
messages sent to a single player, such as the answers of server plugins, stay in it, so look at a demo before passing it
on.

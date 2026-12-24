.. _features:

#################
Optional features
#################

.. shinqlx-only::

   The whole page: minqlx has no such features.

Parts of shinqlx are selected with Cargo features when it is built. What needs a feature that is not part of the default
build is marked in this documentation with a badge that names the feature, like this one:

.. cargo-feature:: demo-recording

=============================== ======= ===========================================================
feature                         default what it does
=============================== ======= ===========================================================
``alloc``                       yes     jemalloc (mimalloc on Windows) as global allocator
``steam-query-limit``           yes     rate limit for server queries against reflection and floods
``zmq-rcon-fix``                yes     protects the server against dead ZMQ RCON clients
``target-push-fix``             yes     keeps ``target_push`` entities of converted Quake 3 maps
                                        from crashing clients
``last-standing-fix``           yes     Freeze Tag: plays the "last standing" sound once, not again
                                        for every hit on a frozen player
:ref:`feature-demo-recording`   no      records matches, to be converted to demos
:ref:`feature-race-hooks`       no      changes what start points and ``target_init`` triggers of
                                        race maps do
:ref:`feature-fps-patch`        no      higher server frame rates
:ref:`feature-zmq-stats`        no      reads the stats from the ZMQ socket of the server
:ref:`feature-clientkick-fix`   no      patch for the callvote clientkick lookup of the game
``botlib-route-fix``            no      keeps the bots from crashing the server with a route to
                                        an area without a cluster
``patches``                     no      ``clientkick-fix``, ``zmq-rcon-fix``,
                                        ``steam-query-limit``, ``botlib-route-fix``,
                                        ``target-push-fix`` and ``last-standing-fix``
=============================== ======= ===========================================================

.. _features-fixes:

Fixes without a feature
=======================

These fixes are part of every build and are switched with a cvar.

=========================== ======= ==============================================================
cvar                        default what it does
=========================== ======= ==============================================================
``qlx_spawnUnlink``         ``1``   Takes a player out of the world before the game spawns them
                                    again. Without it, a Freeze Tag respawn onto a frozen body
                                    can telefrag a player, thaw them at once and spawn them again
                                    within the same spawn, over and over, until the game runs
                                    out of entities (``G_Spawn: no free entities``) and the
                                    server shuts down. ``0`` switches the fix off.
=========================== ======= ==============================================================

.. _features-install:

Building with features
======================

A plain ``pip install shinqlx`` only contains the default features. The build needs the Rust nightly toolchain with the
component ``rust-src``; if nightly is not your default toolchain, set ``RUSTUP_TOOLCHAIN=nightly``. Name all features
that you want in one command, separated by commas. To build and install the release from PyPI, in the Python environment
of the server with `uv <https://docs.astral.sh/uv/>`_:

.. code-block:: shell

   uv pip install --no-binary shinqlx --refresh-package shinqlx --reinstall-package shinqlx \
     --config-settings 'build-args=--features demo-recording,race-hooks' shinqlx

or with ``pip``:

.. code-block:: shell

   pip install --no-binary shinqlx --no-cache-dir --force-reinstall \
     --config-settings 'build-args=--features demo-recording,race-hooks' shinqlx

To build from the source tree instead:

.. code-block:: shell

   maturin build --release --features demo-recording,race-hooks
   pip install --force-reinstall target/wheels/shinqlx-*.whl

The features are added to the default ones. To leave a default feature out, add ``--no-default-features`` and name the
ones to keep. An update of shinqlx needs the same command again, otherwise the features are gone. Restart the server
afterwards.

.. _feature-demo-recording:

demo-recording
==============

.. cargo-feature:: demo-recording

Records the matches of the server with the view of every player. Setting it up, the cvars and the conversion to demos
are described in :ref:`Recording matches <demos>`. Without the feature the Python names for the recordings exist, but
there is nothing to record. Experimental.

.. _feature-race-hooks:

race-hooks
==========

.. cargo-feature:: race-hooks

For race maps. After the game has started a map, shinqlx replaces the touch function of the entities
``trigger_multiple`` with the message ``race_point`` (with a ``target`` or ``targetname``), ``race_point`` and
``trigger_multiple`` with the message ``target_init``:

* Touching a start point a second time no longer resets the run time (not for points without spawnflags and for
  ``notr`` points). The run time is kept in ``flagruntime``.
* ``target_init`` resets armor, health, weapons, powerups and holdable item unless its spawnflags keep them: ``1``
  armor, ``2`` health, ``4`` weapons, ``8`` powerups, ``16`` holdable item. ``32`` removes the machine gun.

There is no cvar; the feature is active as soon as it is built in. Experimental: the behaviour with players on a race
server has not been tested yet.

.. _feature-fps-patch:

fps-patch
=========

.. cargo-feature:: fps-patch

The server runs with ``sv_fps`` 125 instead of the read-only 40, and other rates from 10 to 250 can be set in
``server.cfg``, with ``+set sv_fps`` on the command line (which wins over ``server.cfg``) or in the console.
Experimental.

* The ``server.cfg`` that comes with the server contains ``set sv_fps "40"``. Remove or change that line, or the server
  keeps running at 40.
* A change takes effect with the next map or ``map_restart``, never in the middle of a match. Only a plugin that forces
  the value (``shinqlx.set_cvar`` with the flags ``-1``) changes it at once.
* Other values are rejected, because the engine does not check them and crashes with ``0``. A rejected value at the
  start leaves the server at 125.
* The engine counts whole milliseconds for each frame, so the rate is 1000 divided by those: 40, 50, 100, 125, 200 and
  250 are exact, 60 runs at 62.5 and 80 at 83.3. The log shows the effective rate.
* The limits of the reliable guard count frames and pass faster at higher rates.

.. _feature-zmq-stats:

zmq-stats
=========

.. cargo-feature:: zmq-stats

Reads the stats from the ZMQ socket of the server with the stats listener. The stats events work without it, see
:ref:`Stats <zmq>`.

.. _feature-clientkick-fix:

clientkick-fix
==============

.. cargo-feature:: clientkick-fix

Patches the lookup of the callvote ``clientkick`` in the game module. Experimental.

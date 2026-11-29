.. _database:
.. module:: shinqlx.database

########
Database
########

.. autoapiclass:: shinqlx.database.AbstractDatabase
   :members:

.. autoapiclass:: shinqlx.database.Redis
   :members:
   :special-members: __contains__, __getitem__, __setitem__, __delitem__, __getattr__, __enter__

   .. note::

      The connection is made with the ``redis`` Python package, so any server that speaks the Redis protocol can be
      used without changes to shinqlx or to the cvars above. Valkey, KeyDB and Dragonfly have been run against the
      commands that the native plugins and the plugin collections of the maintainers use: strings with ``setex``,
      ``mset``, ``msetnx`` and ``incr``, hashes, sets, lists, sorted sets, ``scan_iter``, pipelines and
      ``WATCH``/``MULTI`` transactions, over TCP and over a Unix socket, with a password and with a database number
      other than 0.

      - `Valkey <https://valkey.io>`_ (BSD-3-Clause) is the open source fork of Redis and the one to choose if your
        distribution no longer ships Redis. Tested with 9.1.
      - `Dragonfly <https://www.dragonflydb.io>`_ is source-available under its own license rather than an open
        source one. Tested with 2.1.
      - `KeyDB <https://docs.keydb.dev>`_ (BSD-3-Clause) is based on Redis 6 and has had no release since October
        2023. It works, but it is not developed any further. Tested with 6.3.4.

      The ``redis`` package uses its C parser when ``hiredis`` is installed (``pip install "shinqlx[hiredis]"``) and its
      own Python parser otherwise; the results are the same. The client stays the ``redis`` package. Many plugins
      ``import redis`` themselves, for example to check ``redis.VERSION`` or to catch
      ``redis.exceptions.WatchError``, so a different client package such as ``valkey-py`` is not a drop-in
      replacement. A plugin that uses Lua scripts, Pub/Sub or server modules may need more than the commands listed
      above, so test such a plugin against your server before switching.

   The commands ``mset``, ``msetnx``, ``zadd``, ``zincrby``, ``setex`` and ``lrem`` behave the same with redis-py 2.x
   and 3.x or later. Where redis-py changed the order of the positional arguments between those versions, the arguments
   are accepted by keyword only.

   .. note::

      Old minqlx plugins call ``setex``, ``zincrby`` and ``lrem`` with positional arguments in the redis-py 2.x order,
      for example ``self.db.setex(key, time, value)``. Those calls raise a :class:`TypeError` here and have to pass
      ``value``, ``time``, ``amount`` and ``count`` as keyword arguments.

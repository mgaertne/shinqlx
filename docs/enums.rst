.. _enums:
.. currentmodule:: shinqlx

############
Enumerations
############

.. note::
   The enumerations are only available in ``shinqlx``, they are not provided by the ``minqlx`` compatibility
   layer. The old constants like :data:`TEAM_RED` or :data:`PRI_LOW` are still there and have the values of the
   members, so existing plugins keep working.

The enumerations replace the loose integer constants and the magic strings of the API by names that can be found
by the editor and the type checker. They are plain Python classes whose members behave like the values they stand for:

.. code-block:: python

   import shinqlx

   # a member is usable wherever the API expects the integer ...
   self.add_hook(shinqlx.Events.DAMAGE, self.handle_damage, priority=shinqlx.Priorities.LOW)
   shinqlx.set_weapon(player.id, shinqlx.Weapon.RAILGUN)

   # ... compares equal to it ...
   assert shinqlx.Priorities.LOW == shinqlx.PRI_LOW
   assert player.team == shinqlx.Teams.RED

   # ... and, for teams, privileges, connection states, weapons, holdables and game states, to the string that the API used before.
   assert shinqlx.Teams.RED == "red"
   assert str(shinqlx.Weapon.ROCKET_LAUNCHER) == "rl"

Members of different enumerations are never equal, even if their integer values are: ``Teams.RED != Privileges.MOD``.
All members are immutable and hashable. The hash is the one of the integer value, so a dictionary with members as keys
cannot be searched with the string. The exceptions are :class:`GameStates` and :class:`Events`: their members are or
hash like the strings they stand for.

The enumerations that stand for a team or a privilege level are also accepted where the API took a string, e.g.
``player.team = Teams.BLUE``, ``player.put(Teams.SPECTATOR)``, ``Plugin.lock(Teams.RED)`` or
``player.privileges = Privileges.MOD``.

Enumerations of Quake Live
==========================

These enumerations stand for values that come from the game itself: teams, weapons, damage and so on. Their values are the
ones of the engine and do not change with the plugin framework.

Teams
-----

Teams
-----

.. autoapiclass:: shinqlx.Teams
   :members:

Privileges
----------

.. autoapiclass:: shinqlx.Privileges
   :members:

ConnectionStates
----------------

.. autoapiclass:: shinqlx.ConnectionStates
   :members:

VoteStates
----------

.. autoapiclass:: shinqlx.VoteStates
   :members:

GameStates
----------

.. autoapiclass:: shinqlx.GameStates
   :members:

RoundStates
-----------

.. autoapiclass:: shinqlx.RoundStates
   :members:

Weapon
------

.. autoapiclass:: shinqlx.Weapon

Holdable
--------

.. autoapiclass:: shinqlx.Holdable
   :members:

MeansOfDeath
------------

.. autoapiclass:: shinqlx.MeansOfDeath

CvarFlags
---------

.. autoapiclass:: shinqlx.CvarFlags

DamageFlags
-----------

.. autoapiclass:: shinqlx.DamageFlags

VoteFlags
---------

.. autoapiclass:: shinqlx.VoteFlags

ConfigString
------------

.. autoapiclass:: shinqlx.ConfigString

Enumerations for plugin development
===================================

These enumerations belong to the plugin framework and are what makes writing a plugin convenient. The engine does not
know them: priorities, return codes and permission levels are conventions of minqlx, and the events are the names under
which the plugin loader dispatches what happens in the game.

Priorities
----------

.. autoapiclass:: shinqlx.Priorities
   :members:

ReturnCodes
-----------

.. autoapiclass:: shinqlx.ReturnCodes
   :members:

Permissions
-----------

.. autoapiclass:: shinqlx.Permissions

Events
------

.. autoapiclass:: shinqlx.Events

More string enumerations
========================

These enumerations are string enumerations like :class:`Events`: a member *is* the string, so ``member == "ca"`` and
``"ca" == member`` hold, a member hashes like the string, and ``str(member)`` and f-strings give the string. The API
keeps returning plain strings, so the enumerations are for comparing and for naming values, not for converting them.

GameTypes
---------

.. autoapiclass:: shinqlx.GameTypes

   .. autoapiproperty:: shinqlx.GameTypes.long_name

VoteTypes
---------

.. autoapiclass:: shinqlx.VoteTypes

StatsTypes
----------

.. autoapiclass:: shinqlx.StatsTypes

ChatChannels
------------

.. autoapiclass:: shinqlx.ChatChannels

MapSourceKind
-------------

.. autoapiclass:: shinqlx.MapSourceKind

DemoStates
----------

.. autoapiclass:: shinqlx.DemoStates

Factories
---------

.. autoapiclass:: shinqlx.Factories

EntityTypes
-----------

.. autoapiclass:: shinqlx.EntityTypes

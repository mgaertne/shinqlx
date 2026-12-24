.. _data_types:
.. currentmodule:: shinqlx

####################
Types of the data
####################

The type stubs of shinqlx describe the dictionaries that handlers and functions receive as ``TypedDict`` classes and the
literal values as type aliases. They are listed here with their keys. The meaning of the events is described on
:ref:`Event data <event_data>`.

*************************
Return values of handlers
*************************

.. autoapidata:: shinqlx.UncancellableEventReturn

.. autoapidata:: shinqlx.CancellableEventReturn

*********************
Players and userinfo
*********************

.. autoapiclass:: shinqlx.UserInfo
   :members:

.. autoapiclass:: shinqlx.UserinfoEventInput
   :members:

.. autoapiclass:: shinqlx.Vector
   :members:

.. autoapiclass:: shinqlx.PlayerData
   :members:

.. autoapiclass:: shinqlx.PlayerSummaryData
   :members:

.. autoapiclass:: shinqlx.PlayerGameData
   :members:

.. autoapidata:: shinqlx.PowerUps

*******************************
Data of the events of the match
*******************************

.. autoapidata:: shinqlx.StatsData

.. autoapiclass:: shinqlx.GameStartData
   :members:

.. autoapiclass:: shinqlx.GameEndData
   :members:

.. autoapiclass:: shinqlx.RoundEndData
   :members:

.. autoapiclass:: shinqlx.KillData
   :members:

.. autoapiclass:: shinqlx.DeathData
   :members:

.. autoapiclass:: shinqlx.MedalData
   :members:

.. autoapiclass:: shinqlx.TeamSwitchGameData
   :members:

.. autoapiclass:: shinqlx.TeamSwitchEvent
   :members:

**************************
Messages of the stats feed
**************************

.. autoapiclass:: shinqlx.MatchStartedStats
   :members:

.. autoapiclass:: shinqlx.RoundOverStats
   :members:

.. autoapiclass:: shinqlx.MatchReportStats
   :members:

.. autoapiclass:: shinqlx.PlayerConnectStats
   :members:

.. autoapiclass:: shinqlx.PlayerDisconnectStats
   :members:

.. autoapiclass:: shinqlx.PlayerSwitchTeamStats
   :members:

.. autoapiclass:: shinqlx.PlayerKillStats
   :members:

.. autoapiclass:: shinqlx.PlayerDeathStats
   :members:

.. autoapiclass:: shinqlx.PlayerMedalStats
   :members:

.. autoapiclass:: shinqlx.PlayerStatsStats
   :members:

.. autoapiclass:: shinqlx.PlayerStatsEntry
   :members:

.. autoapiclass:: shinqlx.SingleWeaponStatsEntry
   :members:

.. autoapiclass:: shinqlx.WeaponsStatsEntry
   :members:

.. autoapiclass:: shinqlx.DamageEntry
   :members:

.. autoapiclass:: shinqlx.MedalsEntry
   :members:

.. autoapiclass:: shinqlx.PickupsEntry
   :members:

.. autoapidata:: shinqlx.StatsHoldable

.. autoapidata:: shinqlx.StatsWeapon

.. autoapidata:: shinqlx.StatsMeansOfDeath

*********************
Replies of commands
*********************

.. autoapiclass:: shinqlx.ReplyKwargs
   :members:

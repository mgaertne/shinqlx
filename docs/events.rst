.. _events:
.. currentmodule:: shinqlx

######
Events
######

.. autoapidata:: shinqlx.EVENT_DISPATCHERS
   :no-value:

.. autoapiclass:: shinqlx.EventDispatcherManager
   :members:

.. autoapiclass:: shinqlx.EventDispatcher
   :members: no_debug, name, need_zmq_stats_enabled, plugins, handle_return, add_hook, remove_hook

Concrete Event dispatchers
--------------------------

.. autoapiclass:: shinqlx.ConsolePrintDispatcher

.. autoapiclass:: shinqlx.CommandDispatcher

.. autoapiclass:: shinqlx.ClientCommandDispatcher

.. autoapiclass:: shinqlx.ServerCommandDispatcher

.. autoapiclass:: shinqlx.FrameEventDispatcher

.. autoapiclass:: shinqlx.SetConfigstringDispatcher

.. autoapiclass:: shinqlx.ChatEventDispatcher

.. autoapiclass:: shinqlx.UnloadDispatcher

.. autoapiclass:: shinqlx.PlayerConnectDispatcher

.. autoapiclass:: shinqlx.PlayerLoadedDispatcher

.. autoapiclass:: shinqlx.PlayerDisconnectDispatcher

.. autoapiclass:: shinqlx.PlayerSpawnDispatcher

.. autoapiclass:: shinqlx.StatsDispatcher

.. autoapiclass:: shinqlx.VoteCalledDispatcher

.. autoapiclass:: shinqlx.VoteStartedDispatcher
   :members: caller

.. autoapiclass:: shinqlx.VoteEndedDispatcher

.. autoapiclass:: shinqlx.VoteDispatcher

.. autoapiclass:: shinqlx.GameCountdownDispatcher

.. autoapiclass:: shinqlx.GameStartDispatcher

.. autoapiclass:: shinqlx.GameEndDispatcher

.. autoapiclass:: shinqlx.DemoFinishedDispatcher

.. autoapiclass:: shinqlx.RoundCountdownDispatcher

.. autoapiclass:: shinqlx.RoundStartDispatcher

.. autoapiclass:: shinqlx.RoundEndDispatcher

.. autoapiclass:: shinqlx.TeamSwitchDispatcher

.. autoapiclass:: shinqlx.TeamSwitchAttemptDispatcher

.. autoapiclass:: shinqlx.MapDispatcher

.. autoapiclass:: shinqlx.MapChangeAttemptDispatcher

.. autoapiclass:: shinqlx.CatalogReadyDispatcher

.. autoapiclass:: shinqlx.NewGameDispatcher

.. autoapiclass:: shinqlx.KillDispatcher

.. autoapiclass:: shinqlx.DeathDispatcher

.. autoapiclass:: shinqlx.UserinfoDispatcher

.. autoapiclass:: shinqlx.ObjectiveDispatcher

.. autoapiclass:: shinqlx.Objective

.. autoapiclass:: shinqlx.MedalDispatcher

.. autoapiclass:: shinqlx.FlagStatusDispatcher

.. autoapiclass:: shinqlx.FlagTeam

.. autoapiclass:: shinqlx.Medal

.. autoapiclass:: shinqlx.FlagStatus

.. autoapiclass:: shinqlx.WeaponFiredDispatcher

.. autoapiclass:: shinqlx.CvarChangedDispatcher

.. autoapiclass:: shinqlx.ItemPickupDispatcher

.. autoapiclass:: shinqlx.ItemTouchDispatcher

.. autoapiclass:: shinqlx.KamikazeUseDispatcher

.. autoapiclass:: shinqlx.KamikazeExplodeDispatcher

.. autoapiclass:: shinqlx.DamageDispatcher

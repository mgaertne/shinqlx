.. _handlers:
.. currentmodule:: shinqlx

########
Handlers
########

Low-level handlers. These are all called by the Rust-code, not within Python.

.. autoapifunction:: shinqlx.handle_rcon

.. autoapifunction:: shinqlx.handle_client_command

.. autoapifunction:: shinqlx.handle_server_command

.. autoapifunction:: shinqlx.handle_frame

.. autoapifunction:: shinqlx.handle_new_game

.. autoapifunction:: shinqlx.handle_set_configstring

.. autoapifunction:: shinqlx.handle_player_connect

.. autoapifunction:: shinqlx.handle_player_loaded

.. autoapifunction:: shinqlx.handle_player_disconnect

.. autoapifunction:: shinqlx.handle_player_spawn

.. autoapifunction:: shinqlx.handle_objective

.. autoapifunction:: shinqlx.handle_medal

.. autoapifunction:: shinqlx.handle_flag_status

.. autoapifunction:: shinqlx.handle_weapon_fired

.. autoapifunction:: shinqlx.handle_cvar_changed

.. autoapifunction:: shinqlx.handle_item_pickup

.. autoapifunction:: shinqlx.handle_item_touch

.. autoapifunction:: shinqlx.handle_map_change_attempt

.. autoapifunction:: shinqlx.handle_catalog_ready

.. autoapifunction:: shinqlx.handle_kamikaze_use

.. autoapifunction:: shinqlx.handle_kamikaze_explode

.. autoapifunction:: shinqlx.handle_damage

.. autoapifunction:: shinqlx.handle_console_print

.. autoapifunction:: shinqlx.redirect_print

.. autoapifunction:: shinqlx.register_handlers

.. autoapiclass:: shinqlx.PrintRedirector
   :members: flush

#!/bin/bash
#
# Example start script for several servers on one host, as a supervisor program.
# Copy it next to run_server_shinqlx.sh in the directory of the dedicated server.
#
# `run_server.sh 0` starts the server on port 27960, `run_server.sh 1` the one on
# port 27961, and so on. Every server has its own Python environment in
# ~/.quakelive/<port>/.venv and its own fs_homepath there.
#
# The passwords come from the environment, for supervisor from the `environment`
# line of the program: ZMQ_RCON_PASSWORD for the RCON, ZMQ_STATS_PASSWORD for the
# stats that sites like qlstats.net gather from the server.

main() {
  local basepath
  basepath="$(cd "$(dirname "$0")" && pwd)" || exit 1
  local gameport=$(($1 + 27960))
  local rconport=$(($1 + 28960))

  # shellcheck source=/dev/null
  source "${HOME}/.quakelive/${gameport}/.venv/bin/activate" || exit 1

  exec "${basepath}/run_server_shinqlx.sh" \
    +set fs_basepath "${basepath}" \
    +set net_port "${gameport}" \
    +set fs_homepath "${HOME}/.quakelive/${gameport}" \
    +set zmq_rcon_password "${ZMQ_RCON_PASSWORD:?set ZMQ_RCON_PASSWORD}" \
    +set zmq_rcon_port "${rconport}" \
    +set zmq_stats_password "${ZMQ_STATS_PASSWORD:?set ZMQ_STATS_PASSWORD}" \
    +set zmq_stats_port "${gameport}"
}

main "$@"

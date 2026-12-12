#!/bin/bash
#
# Example start script for several servers on one host, as a supervisor program.
# Copy it next to run_server_shinqlx.sh in the directory of the dedicated server.
#
# `run_server.sh 0` starts the server on port 27960, `run_server.sh 1` the one on
# port 27961, and so on. Every server has its own Python environment in
# ~/.quakelive/<port>/.venv and its own fs_homepath there.
#
# Every server has its own passwords, in two files in its fs_homepath that only
# the user of the server may read (chmod 600):
#   ~/.quakelive/<port>/zmq_rcon_password    for the RCON
#   ~/.quakelive/<port>/zmq_stats_password   for the stats that sites like
#                                            qlstats.net gather from the server
# Use different passwords for every file, the stats password goes to third parties.

# Prints the first line of a password file, and fails if the file is missing,
# empty or accessible to other users.
#
# Arguments:
#   $1: the path of the password file
read_password() {
  local file="$1"
  local password

  if [[ ! -f "${file}" ]]; then
    echo "password file ${file} is missing" >&2
    return 1
  fi
  if [[ "$(stat -c %a "${file}")" != [0-7]00 ]]; then
    echo "password file ${file} must not be accessible to others (chmod 600)" >&2
    return 1
  fi
  IFS= read -r password < "${file}"
  if [[ -z "${password}" ]]; then
    echo "password file ${file} is empty" >&2
    return 1
  fi
  printf '%s' "${password}"
}

main() {
  local basepath
  basepath="$(cd "$(dirname "$0")" && pwd)" || exit 1
  local gameport=$(($1 + 27960))
  local rconport=$(($1 + 28960))
  local homepath="${HOME}/.quakelive/${gameport}"
  local rcon_password stats_password

  rcon_password="$(read_password "${homepath}/zmq_rcon_password")" || exit 1
  stats_password="$(read_password "${homepath}/zmq_stats_password")" || exit 1

  # shellcheck source=/dev/null
  source "${homepath}/.venv/bin/activate" || exit 1

  exec "${basepath}/run_server_shinqlx.sh" \
    +set fs_basepath "${basepath}" \
    +set net_port "${gameport}" \
    +set fs_homepath "${homepath}" \
    +set zmq_rcon_password "${rcon_password}" \
    +set zmq_rcon_port "${rconport}" \
    +set zmq_stats_password "${stats_password}" \
    +set zmq_stats_port "${gameport}"
}

main "$@"

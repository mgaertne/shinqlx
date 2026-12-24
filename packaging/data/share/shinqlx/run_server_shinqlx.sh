#!/bin/bash
#
# Starts the Quake Live dedicated server with shinqlx preloaded and passes all
# arguments on to the server.
#
# The library is the one of the shinqlx package in the active Python
# environment (python3 on the PATH); set SHINQLX_LIBRARY to use another file.

readonly FIND_LIBRARY='
import importlib.machinery
import importlib.util
import pathlib

spec = importlib.util.find_spec("shinqlx")
suffixes = tuple(s for s in importlib.machinery.EXTENSION_SUFFIXES if s != ".so")
if spec and spec.origin and spec.origin.endswith(suffixes):
  print(spec.origin)
  raise SystemExit
for root in (spec.submodule_search_locations or []) if spec else []:
  for candidate in sorted(pathlib.Path(root).glob("shinqlx*")):
    if candidate.name.endswith(suffixes):
      print(candidate)
      raise SystemExit
'

#######################################
# Prints the path of the shinqlx library to preload.
# Globals:
#   SHINQLX_LIBRARY
# Outputs:
#   The path to STDOUT; the errors of python3 and a failure message to STDERR if
#   there is none.
# Returns:
#   0 if the library exists, 1 otherwise.
#######################################
shinqlx_library() {
  local library="${SHINQLX_LIBRARY:-}"
  if [[ -z "${library}" ]]; then
    library="$(python3 -c "${FIND_LIBRARY}")"
  fi
  if [[ -z "${library}" || ! -f "${library}" ]]; then
    echo "shinqlx library not found in the active Python environment" \
      "($(command -v python3 || echo "no python3 on the PATH"))." \
      "Is shinqlx installed there, or SHINQLX_LIBRARY set?" >&2
    return 1
  fi
  echo "${library}"
}

main() {
  local executable
  case "$(uname -m)" in
    x86_64) executable="qzeroded.x64" ;;
    *) executable="qzeroded.x86" ;;
  esac

  local library
  library="$(shinqlx_library)" || exit 1

  local basepath
  basepath="$(cd "$(dirname "$0")" && pwd)" || exit 1
  if [[ ! -x "${basepath}/${executable}" ]]; then
    echo "${executable} not found in ${basepath}." >&2
    exit 1
  fi
  cd "${basepath}" || exit 1

  export LD_PRELOAD="${LD_PRELOAD:+${LD_PRELOAD}:}${library}"
  export LD_LIBRARY_PATH="${basepath}/linux64${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
  exec "${basepath}/${executable}" "$@"
}

main "$@"

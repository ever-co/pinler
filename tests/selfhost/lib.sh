# SPDX-License-Identifier: Apache-2.0
# What the runs in this folder share. Each of them starts a real installation from compose.server.yaml, in a project of
# its own, and takes it away again with its data. They need Docker and curl, and a folder without a .env.

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
cd "$root"
export COMPOSE_PROJECT_NAME=pinler-check COMPOSE_FILE=compose.server.yaml
export COMPOSE_PROGRESS=${COMPOSE_PROGRESS:-plain}
api=http://127.0.0.1:${PINLER_API_PORT:-4310}
web=http://127.0.0.1:${PINLER_WEB_PORT:-4311}
mcp=http://127.0.0.1:${PINLER_MCP_PORT:-4312}
answer=$(mktemp)

if [ -e .env ] || [ -e .pinler ] || [ -e backups ]; then
  echo "This folder has a .env, a .pinler or the backups of an installation. Run the check in a fresh copy of the repository." >&2
  exit 2
fi

step() { printf '\n== %s (%s s)\n' "$1" "$SECONDS"; }

fail() {
  echo "FAILED: $1"
  echo "The last answer: $(head -c 600 "$answer")"
  docker compose ps --all
  docker compose logs --tail 60
  exit 1
}

leave() {
  local code=$?
  docker compose --profile '*' down --volumes --remove-orphans > /dev/null 2>&1
  # What the setup wrote for this check, and the backups it made of it.
  rm -rf .env .pinler backups "$answer"
  exit "$code"
}
trap leave EXIT

# ask <wanted status> <curl options> <address>: the answer is in $answer. The options can hold a key, so none is shown.
ask() {
  local wanted=$1 status
  shift
  status=$(curl --silent --show-error --max-time 30 --output "$answer" --write-out '%{http_code}' "$@") || true
  [ "$status" = "$wanted" ] || fail "${*: -1} answered $status, not $wanted"
}

# With the key of the workspace, as a program of the operator asks.
with_key() {
  local wanted=$1
  shift
  ask "$wanted" --header "Authorization: Bearer $(cat .pinler/local-access-key)" --header 'Content-Type: application/json' "$@"
}

# sign_in <address of the web app>: with the key of the workspace, as the page does. The cookies are in $cookies.
sign_in() {
  cookies=$(mktemp)
  ask 200 --cookie-jar "$cookies" --header "Origin: ${1/127.0.0.1/localhost}" --header 'Content-Type: application/json' \
    --data "{\"token\":\"$(cat .pinler/local-access-key)\"}" "$1/api/session"
  holds '"connected":true'
}

holds() { grep --quiet --ignore-case -- "$1" "$answer" || fail "the answer does not hold $1"; }

# The value of a name the answer has once.
value() { sed -E "s/.*\"$1\":\"?([^\",}]*).*/\1/; q" "$answer"; }

# until_well <service>: waits until Docker calls it healthy.
until_well() {
  local state
  for _ in $(seq 1 120); do
    state=$(docker inspect --format '{{.State.Health.Status}}' "$(docker compose ps --quiet "$1")" 2> /dev/null) || true
    [ "$state" = healthy ] && return
    sleep 1
  done
  fail "$1 is not well"
}

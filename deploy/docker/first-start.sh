#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Starts the server once as its image does, against the database in DATABASE_URL, and ends well only when it made its
# tables, served the web app and stopped when it was asked to. Otherwise it shows the check that failed and the log.
set -euo pipefail

api=${PINLER_API_PORT:-4310}
web=${PINLER_WEB_PORT:-4311}
export PINLER_PRIVATE_PORT=${PINLER_PRIVATE_PORT:-4313}
# Nobody signs in during this start, but a server for others starts only when somebody could.
made_up=$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')
export PINLER_API_KEYS=${PINLER_API_KEYS:-"{\"first-start\":\"$made_up\"}"}
export PINLER_WEB_SESSION_SECRET=${PINLER_WEB_SESSION_SECRET:-$made_up}
answers=$(mktemp --directory)

ever-pinler-server > "$answers/log" 2>&1 &
server=$!
trap 'echo "The first start failed at: $BASH_COMMAND"; cat "$answers/log"' ERR

ask() {
  exec 3<> "/dev/tcp/127.0.0.1/$1" || return 1
  printf 'GET %s HTTP/1.1\r\nHost: localhost:%s\r\nConnection: close\r\n\r\n' "$2" "$1" >&3
  tr --delete '\0' <&3
  exec 3>&-
}
for _ in $(seq 1 60); do
  if ask "$PINLER_PRIVATE_PORT" /ready > "$answers/ready" 2> /dev/null; then break; fi
  kill -0 "$server"
  sleep 1
done
grep --quiet '"database":"ok"' "$answers/ready"
grep --quiet ' migrated ' "$answers/log"
ask "$api" /health > "$answers/health"
grep --quiet '"status":"ok"' "$answers/health"
ask "$web" / > "$answers/page"
grep --quiet --ignore-case '<!doctype html>' "$answers/page"
ever-pinler-server healthcheck

kill -TERM "$server"
wait "$server"
rm -r "$answers"
echo "The server made its tables, served the web app and stopped when it was asked to."

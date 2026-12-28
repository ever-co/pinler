#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
# Starts a fresh Postgres for one step of an image build, at 127.0.0.1:55418 as `just db` does. It lives in /postgres,
# which the step mounts in memory, writes without care for a power cut, and ends with the step.
set -eu

postgres=/usr/lib/postgresql/18/bin
install --directory --owner postgres /postgres/own
printf postgres > /postgres/own/password
runuser -u postgres -- "$postgres/initdb" --pgdata /postgres/own/files --username postgres \
  --auth scram-sha-256 --pwfile /postgres/own/password --encoding UTF8 --locale C --no-sync \
  --set port=55418 --set listen_addresses=127.0.0.1 --set max_connections=400 --set shared_buffers=512MB \
  --set fsync=off --set synchronous_commit=off --set full_page_writes=off \
  --set dynamic_shared_memory_type=mmap --set unix_socket_directories=
if ! runuser -u postgres -- "$postgres/pg_ctl" start --wait --pgdata /postgres/own/files --log /postgres/own/log; then
  cat /postgres/own/log
  exit 1
fi

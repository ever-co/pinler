#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# A new installation on a machine that has Docker and nothing else: one command, and a person works with it.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

step "one command starts everything"
docker compose up --detach ${PINLER_CHECK_UP:---build}
until_well server

step "the app, the API and the agent tools answer at the three addresses"
for address in "$api" "$web" "$mcp"; do
  ask 200 "$address/health"
  holds '"status":"ok"'
done
ask 200 "$web/"
holds '<!doctype html>'
script=$(grep --only-matching --extended-regexp '/[^"]+\.js' "$answer" | head -1)
ask 200 "$web$script"
ask 200 "$web/api/boot"
ask 404 "$web/ready"

step "the key of the setup opens the workspace, in the browser and for a program"
key=$(cat .pinler/local-access-key)
[ "${#key}" = 43 ] || fail "the key has ${#key} characters"
sign_in "$web"
ask 200 --cookie "$cookies" "$web/api/v1/projects"
rm "$cookies"
ask 401 "$api/v1/projects"
with_key 200 "$api/v1/platform/me"
holds '"name":"local"'

step "a project, and a tool that finds it"
with_key 201 --data '{"name":"First","domain":"example.com"}' "$api/v1/projects"
project=$(value id)
tool='{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_projects","arguments":{}}}'
with_key 200 --header 'Accept: application/json, text/event-stream' --data "$tool" "$mcp/mcp"
holds "$project"

step "the program runs as an ordinary user, alone"
[ "$(docker compose exec -T server id -u)" = 10001 ] || fail "the server runs as another user"
docker compose top server > "$answer"
holds ever-pinler-server
! grep --quiet --word-regexp node "$answer" || fail "a Node process runs"

step "the settings belong to whoever the folder belongs to, and nobody else reads them"
for file in .env .pinler/local-access-key; do
  found=$(stat --format '%u %a' "$file")
  [ "$found" = "$(stat --format %u .) 600" ] || fail "$file has the owner and the mode $found"
done
docker compose logs > "$answer" 2>&1
while IFS= read -r secret; do
  ! grep --quiet --fixed-strings -- "$secret" "$answer" || fail "a secret stands in the log"
done < <(grep --only-matching --extended-regexp '[A-Za-z0-9_-]{43}' .env)

step "a service that is killed comes back"
for service in server db; do
  container=$(docker compose ps --quiet "$service")
  process=$(docker inspect --format '{{.State.Pid}}' "$container")
  docker run --rm --privileged --pid=host debian:trixie-slim sh -c "kill -9 $process"
  for _ in $(seq 1 60); do
    [ "$(docker inspect --format '{{.RestartCount}}' "$container")" -ge 1 ] && break
    sleep 1
  done
  [ "$(docker inspect --format '{{.RestartCount}}' "$container")" -ge 1 ] || fail "$service stayed away"
  until_well "$service"
  until_well server
  with_key 200 "$api/v1/projects/$project"
done

step "secrets of another installation in .env are refused, and the right ones are offered"
cp .env .pinler/right.env
for name in PINLER_CREDENTIALS_SECRET PINLER_POSTGRES_PASSWORD; do
  sed "s/^$name=.*/$name=$(printf '%043d' 7)/" .pinler/right.env > .env
  ! docker compose up --detach > "$answer" 2>&1 || fail "a start with another $name"
  docker compose logs setup > "$answer"
  holds "are not the ones this installation works with: $name"
  echo "the server meanwhile: $(docker compose ps --all --format '{{.State}}' server)"
  grep --quiet --line-regexp --fixed-strings "$(grep "^$name=" .pinler/right.env)" .pinler/lines-for-env || fail "$name is not offered"
done
rm .env
docker compose up --detach
cmp .env .pinler/right.env || fail "the settings that were lost came back as other ones"
rm .pinler/right.env
until_well server
[ ! -e .pinler/lines-for-env ] || fail "the lines that were offered are still there"
with_key 200 "$api/v1/projects/$project"

step "no new secrets beside a database that is there"
cp .env .pinler/right.env
rm .env
docker compose down
docker volume rm "${COMPOSE_PROJECT_NAME}_settings" > /dev/null
! docker compose up --detach > "$answer" 2>&1 || fail "a start without the settings of the database"
docker compose logs setup > "$answer"
holds 'There is a database of Pinler here, and no .env that belongs to it'
[ ! -e .env ] || fail "new secrets were made"
mv .pinler/right.env .env
docker compose up --detach
until_well server
with_key 200 "$api/v1/projects/$project"

step "the key of the accounts is changed on purpose, and the one before does not go unseen"
before=$(sed -n 's/^PINLER_CREDENTIALS_SECRET=//p' .env)
sed -i "s/^PINLER_CREDENTIALS_SECRET=.*/PINLER_CREDENTIALS_SECRET=$(printf '%043d' 0)/" .env
printf 'PINLER_CREDENTIALS_SECRET_BEFORE=%s\n' "$before" >> .env
docker compose up --detach
until_well server
sed -i '/^PINLER_CREDENTIALS_SECRET_BEFORE=/d' .env
! docker compose up --detach > "$answer" 2>&1 || fail "a start without the key before"
docker compose logs setup > "$answer"
holds 'are not the ones this installation works with: PINLER_CREDENTIALS_SECRET_BEFORE'
docker compose run --rm setup --accept-changed-secrets
docker compose up --detach
until_well server
with_key 200 "$api/v1/projects/$project"

step "other ports, with nothing else to change"
printf 'PINLER_WEB_PORT=5311\nPINLER_API_PORT=5310\nPINLER_MCP_PORT=5312\n' >> .env
docker compose up --detach
until_well server
ask 200 http://127.0.0.1:5310/health
ask 200 http://127.0.0.1:5312/health
sign_in http://127.0.0.1:5311
sed -i '/^PINLER_[A-Z]*_PORT=/d' .env
docker compose up --detach
until_well server
sign_in "$web"

step "a setting in .env reaches the server, and the data stays"
echo 'PINLER_TERMS_URL=https://example.com/terms' >> .env
before=$(sha256sum .env)
docker compose up --detach
until_well server
ask 200 "$web/api/boot"
holds 'https://example.com/terms'
with_key 200 "$api/v1/projects"
holds "$project"
[ "$(sha256sum .env)" = "$before" ] || fail "the setup changed .env"

step "stopped and started again"
docker compose down
docker compose up --detach
until_well server
with_key 200 "$api/v1/projects"
holds "$project"

step "done"

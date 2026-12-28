# SPDX-License-Identifier: Apache-2.0
# The tasks of the Rust workspace. `just --list` shows them.

set shell := ["bash", "-uc"]

export PINLER_TEST_DATABASE_URL := env("PINLER_TEST_DATABASE_URL", "postgres://postgres:postgres@127.0.0.1:55418/postgres")

default:
    @just --list

# Start the test databases: Postgres 18 on port 55418 and 19 on port 55419.
db: _toolchains
    bash "$PINLER_TOOLCHAINS/pinler-db.sh"

# Start the test inbox for mail: SMTP on port 1025, its page on port 8025.
mailpit: _toolchains
    "$PINLER_TOOLCHAINS/mailpit/mailpit" --smtp 127.0.0.1:1025 --listen 127.0.0.1:8025

_toolchains:
    @test -n "${PINLER_TOOLCHAINS:-}" || { echo "Set PINLER_TOOLCHAINS to the folder that holds Postgres and the test inbox." >&2; exit 1; }

# Write the Rust code in its one format.
fmt:
    cargo fmt --all

# Clippy over everything, a warning is a failure. The second line is the server as the desktop app carries it.
lint:
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo clippy -p ever-pinler-server --no-default-features --features desktop --locked -- -D warnings

# Write the document of the API and the names of its tools after a change of an operation. The clients are made from it.
openapi:
    cargo run -q -p ever-pinler-admin -- openapi --output contracts/openapi/pinler-api.v1.json
    node tools/check-tool-names.mjs --write
    pnpm --filter @ever-pinler/runtime-api-generator generate
    node apps/docs/scripts/generate-reference.mjs

# The Rust tests, against a real Postgres. The second line is the server as the desktop app carries it.
test *ARGS:
    cargo nextest run --workspace --locked {{ ARGS }}
    cargo nextest run -p ever-pinler-server --no-default-features --features desktop --locked {{ ARGS }}
    cargo test --workspace --locked --doc

# The server as tests build it, with a time they set. A release has no such controls.
test-controls:
    cargo clippy -p ever-pinler-server --all-targets --features test-controls --locked -- -D warnings
    cargo nextest run -p ever-pinler-server --features test-controls --locked

# The browser tests against the real server, with a video of every page they open. `just browser frame` runs the files with that name.
browser *ARGS:
    cargo build -p ever-pinler-server --features test-controls --locked
    cargo build -p ever-pinler-test-utils --example database --example certificate --locked
    pnpm --filter @ever-pinler/app build
    pnpm --filter @ever-pinler/app test:e2e:server {{ ARGS }}

# No crate has fewer tests than before. `just floor --write` raises the numbers after new tests.
floor *ARGS:
    node tools/check-test-floor.mjs {{ ARGS }}

# A feature made by `tools/new-feature.mjs` passes every check of the web app. Needs the installed packages of the app.
dummy-feature:
    node tools/check-dummy-feature.mjs --self-test
    node tools/check-dummy-feature.mjs

# Licences, sources and advisories of every dependency.
deny:
    node tools/check-dependencies.mjs --self-test
    node tools/check-dependencies.mjs

# The rules of the repository: tiers, pure core, licence headers, skipped tests.
guards:
    node tools/guards.mjs
    node tools/check-test-floor.mjs --self-test
    node tools/openapi-diff.mjs --self-test
    node tools/openapi-diff.mjs

# Every check a change must pass.
verify: && guards lint test test-controls floor deny
    cargo fmt --all -- --check

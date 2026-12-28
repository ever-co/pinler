# Working in this repository

Pinler is being rebuilt in this repository on Rust, SolidJS and SeaORM, beside the TypeScript app it replaces. Both
stacks build and both are tested until one pull request, **the swap**, removes `apps/api`,
`apps/web`, `apps/mcp`, `packages/providers`, `packages/plugins` and `packages/destinations/src`, and points the
`Dockerfile`, `compose.yaml`, `scripts/setup.mjs` and `pnpm verify` at the new server. `apps/docs`, the agent skill,
the plugin SDK, the destination data and the notices stay after it.

Nothing of the old app may be lost. The ledger in `port/*.csv` lists what it does, and a row closes only with its
proof (`tools/check-port-ledger.mjs`).

## Where things are

The new stack:

| Path | What it holds |
|---|---|
| `Cargo.toml` | the workspace; its members are listed by tier at the top |
| `crates/core`, `crates/test-utils` | types and rules every crate uses; helpers for tests |
| `crates/plugin-api`, `crates/contracts/<name>` | what plugins are written against; the contracts between parts |
| `crates/{db,http,auth,vault,jobs,events,fetch,metrics}`, `crates/libs/<name>` | the primitives and the shared libraries |
| `crates/module-api`, `crates/plugin-host`, `crates/test-controls` | the host of modules and plugins |
| `crates/modules/<id>`, `crates/plugins/<id>` | the modules and the plugins |
| `crates/{api,worker,web,server,admin}` | the composition: `crates/api/src/compose.rs` is the one file that names modules and plugins |
| `crates/integration-tests` | tests that start the whole program with every module and plugin of the build |
| `crates/pinler`, `docs/cli.md` | the command line tool `pinler`, a client of the public API of both servers, and its guide |
| `apps/app`, `packages/{contract,features,kit,runtime,shell}` | the web app and its packages; `packages/features/<module>` is the page of one module |
| `contracts/openapi/pinler-api.v1.json` | the API document of the new server, written by `just openapi` |
| `contracts/openapi/old.json`, `contracts/tools/names.json` | the API of the old app; the names of the agent tools |
| `port/*.csv`, `docs/port-status.md` | the ledger of everything the old app does, and its summary |
| `tests/golden`, `tests/record`, `tests/standin` | answers of the old code for the new one to match, the recordings they come from, the stand-in for outside services |
| `tools/` | the guards and checks; `tools/guards.mjs` lists them |
| `catalog/` | the checked copy of the catalog repository and its lock, taken over with `scripts/catalog-update.mjs` |

The old stack is `apps/api`, `apps/web`, `apps/mcp`, `packages/providers`, `packages/plugins`, `packages/destinations`
and `packages/plugin-sdk`. `README.md` describes it and how to run it.

Guides: [docs/modules.md](docs/modules.md) for a module, [docs/plugins.md](docs/plugins.md) for a plugin,
[docs/extensions.md](docs/extensions.md) for what an operator adds to the old server.

## Commands

The check of a pull request runs `pnpm verify`. The `just` commands are the Rust side, from the `justfile`:

| Command | What it does |
|---|---|
| `pnpm verify` | the build, the type check and the tests of the packages and the web app, beside the Rust checks in a container (`scripts/verify.mjs`); the command the check of a pull request runs |
| `just verify` | every gate of the Rust workspace: guards, lint, tests, test controls, test floor, dependency rules, formatting |
| `just guards` | `node tools/guards.mjs` with the self-tests, the test floor's self-test and the API comparison |
| `just lint` | clippy on the workspace and on the desktop build, warnings refused |
| `just test` | every Rust test, the server again as the desktop app carries it, and the doc tests; they need the Postgres that `PINLER_TEST_DATABASE_URL` names |
| `just openapi` | writes the API document, the list of tool names and the generated web client |
| `just browser` | builds the server with its test controls and the web app, then runs the browser suites against them |
| `just floor`, `just floor --write` | checks the number of tests of each crate against `tools/test-floors.json`, or raises it |
| `just deny` | the rules on dependencies |
| `node scripts/verify-rust.mjs` | the Rust checks on Linux, in a container with its own Postgres |

These need Node only: `node tools/guards.mjs` (three of its guards ask `cargo metadata`),
`node tools/port-status.mjs --check`, `node tools/openapi-diff.mjs` and `node tools/openapi-diff.mjs --owner <spec>`.
Every guard that `tools/guards.mjs` lists takes `--self-test`. The scripts of the web app are in `apps/app/package.json`.

## Rules that hold for everybody

- Work on a branch from `develop` and open a pull request into it. A pushed branch is never rewritten: no rebase, no
  amend, no force push. When `develop` moved, merge it in.
- One logical change per commit, with a conventional title and a scope, under 100 characters, readable without "and".
  Tests go in the commit of the code they cover, and every commit builds.
- No attribution lines in commits or pull requests: no `Co-Authored-By`, no "Generated with".
- Changes under `.github/workflows` are made by the maintainers.
- The newest stable version of a dependency, on the day it is added. A dependency gets a sentence in the pull request,
  and a library of a plugin, a contract or a
  shared library a line in `tools/allowed-dependencies.json`.
- A new module, contract or plugin adds its row to the tables of `docs/modules.md` or `docs/plugins.md` in the same
  pull request. `tools/check-doc-drift.mjs` refuses a crate without its row, and a path in the guides that does not
  exist.
- Clear names, short functions, one operation per line, no nested ternaries. Comments only for what the code cannot
  say. No `any` in TypeScript.
- A text a person reads keeps the exact sentence of the old app where one exists. Plain words, no em dashes, no emojis.
- Never name another company's product, apart from the services Pinler integrates with and names today.
- Tests use made-up data: `example.com`, `.test`. Never print or commit a secret.

## Rules of the new stack

These hold for `crates/`, `apps/app` and the new packages. The old app follows none of them, and the guards leave its
folders out.

- Data is read and written through SeaORM entities and query builders. SQL as text stands only in migrations and in
  the few files `tools/check-no-raw-sql.mjs` lists.
- The tier rules hold always (`tools/check-crate-tiers.mjs`). The kernel names no module.
- No `unwrap`, `expect` or prints outside tests: the workspace lints refuse them.
- Every source file starts with its licence line (`SPDX-License-Identifier: Apache-2.0`). No test is skipped.

See the [constitution](.specify/memory/constitution.md) for the architecture and migration rules.

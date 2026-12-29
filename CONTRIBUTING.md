# Contributing to Pinler

Start a branch from `develop` and open your pull request against `develop`. Give each commit a
short conventional title with a scope. Describe the behavior you expect and how you tested it.
Include a regression test with a bug fix. Use invented data and avoid live service calls in tests.

## Choose the right implementation

The TypeScript app still defines the behavior that the Rust server and SolidJS client must preserve.
For a port, check [the ledger](docs/port-status.md) and the existing golden cases before changing a
contract. Update the matching tests and documentation when behavior changes.

## Check the change

- Run `node tools/check-licence-headers.mjs` to check source headers and credits.
- Run `node tools/guards.mjs` for the repository checks. Some checks need Cargo.
- Run `pnpm verify` for the full check, including the containerized Rust suite. See
  [the development guide](AGENTS.md) for toolchains, the test database and individual commands.
- Use `just openapi` when changing the API contract. Check generated files into the same branch.

Use `SPDX-License-Identifier: Apache-2.0` on new Pinler source. Preserve existing upstream notices
and add a [credit](CREDITS.md) for adapted material. Propose changes to destinations in [Pinler Catalog](https://github.com/ever-co/pinler-catalog/tree/develop/destinations#proposing-a-change).
Check the [playbook credits](LICENSES/CC-BY-SA-4.0-destinations.txt) before adapting an entry. Keep keys, private project data and live provider responses out of commits.

For security concerns, follow [the private reporting instructions](SECURITY.md).

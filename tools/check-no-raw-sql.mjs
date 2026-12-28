#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Modules ask the database through entities and query builders. SQL as text is where a value ends up in a statement, and
// where a filter for the workspace is forgotten.
//   - only the crates that open connections depend on the driver;
//   - SQL text stands in migrations and in the few files of the list below.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { lineAt, rustCode } from "./lib/code.mjs";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";
import { cratesOf, plantedWorkspace } from "./lib/workspace.mjs";

const DRIVERS = new Set(["sqlx", "sqlx-core", "sqlx-postgres", "tokio-postgres", "postgres", "diesel"]);
const OPEN_CONNECTIONS = new Set(["crates/db", "crates/test-utils"]);

const TEXT_ALLOWED = new Map([
  [
    "crates/db/src/migrator.rs",
    "runs the named statements of statements.rs under the lock of the migrations; `TableOwners::read` also runs one " +
      "outside it, at start and before every export, erase and move: it only reads the names of the records of " +
      "migrations from the catalogue, with no value in it",
  ],
  ["crates/db/src/tables.rs", "creates the row policy, and asks the catalogue about it"],
  ["crates/db/src/testing/probe.rs", "reads tables by their name, for tests"],
  ["crates/test-utils/src/database.rs", "makes and removes the databases of tests"],
]);
const MIGRATION = /^crates\/.*\/migrations?(?:\/.*)?\.rs$/;
const TEST = /^crates\/(?:.*\/)?(?:tests|examples|benches)\//;

const RULES = [
  { what: "a statement written as text", pattern: /\bStatement::(?:from_\w+|new)\b|\bfrom_raw_sql\b|\braw_sql!/g },
  { what: "a statement written as text", pattern: /\bexecute_unprepared\b|\bfind_by_statement\b|\bAssertSqlSafe\b/g },
  { what: "an expression written as text", pattern: /\b(?:Expr|SimpleExpr)::(?:cust\w*|Custom\w*)/g },
  { what: "a call to the driver", pattern: /\bsqlx::(?:query\w*!?|raw_sql|Executor)\b/g },
];

function driverProblems(crate) {
  if (OPEN_CONNECTIONS.has(crate.path)) return [];
  const drivers = crate.dependencies.filter(({ name, kind }) => DRIVERS.has(name) && kind !== "dev");
  return drivers.map(({ name }) => `${crate.path}: depends on the driver \`${name}\`; ask through ever-pinler-db`);
}

function textProblems(root, path) {
  const code = rustCode(readFileSync(join(root, path), "utf8"));
  return RULES.flatMap(({ what, pattern }) =>
    [...code.matchAll(pattern)].map((match) => `${path}:${lineAt(code, match.index)}: ${what}`),
  );
}

function check(root) {
  const sources = filesOf(root).filter((path) => /^crates\/.*\.rs$/.test(path) && !TEST.test(path));
  const checked = sources.filter((path) => !TEXT_ALLOWED.has(path) && !MIGRATION.test(path));
  const problems = [
    ...cratesOf(root).flatMap(driverProblems),
    ...checked.flatMap((path) => textProblems(root, path)),
  ];
  return { problems, summary: `${checked.length} files without SQL text` };
}

const tree = (name, crate, expect, more = {}) => ({
  name,
  files: { ...plantedWorkspace({ "crates/pins": { name: "pins", ...crate } }), ...more },
  expect,
});
const code = (line) => ({ code: `fn a() {\n    ${line}\n}\n` });
const planted = [
  tree("a query builder", { uses: ["sea-orm"], tests: ["sqlx"], ...code("Entity::find().filter(Column::Id.eq(id));") }),
  tree("a migration with text", {}, undefined, {
    "crates/pins/src/migrations/m0002.rs": 'fn a() { db.execute_unprepared("CREATE EXTENSION x"); }\n',
  }),
  tree("a test with text", {}, undefined, { "crates/pins/tests/a.rs": 'fn a() { sqlx::query("SELECT 1"); }\n' }),
  tree("the driver", { uses: ["sqlx"] }, /crates\/pins: depends on the driver `sqlx`/),
  tree("text", code('Statement::from_string(Postgres, "SELECT 1");'), /src\/lib\.rs:2: a statement written as text/),
  tree("text without a plan", code('db.execute_unprepared("SELECT 1");'), /a statement written as text/),
  tree("a query by text", code('Entity::find().from_raw_sql(statement);'), /a statement written as text/),
  tree("a part as text", code('Expr::cust("now()");'), /an expression written as text/),
  tree("a part with values", code('Expr::cust_with_values("$1", [1]);'), /an expression written as text/),
  tree("the driver by its path", code('sqlx::query("SELECT 1");'), /a call to the driver/),
];

await runGuard({ name: "no SQL text", check, planted });

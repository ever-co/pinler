#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// The core, the contracts and the shared libraries hold types and rules. They have no database, no web client and no
// runtime, so every part can use them and their tests need nothing.
import { foreignLibraries, outsideCalls } from "./lib/pure.mjs";
import { runGuard } from "./lib/guard.mjs";
import { cratesOf, plantedWorkspace } from "./lib/workspace.mjs";

const PURE = /^crates\/(?:core|plugin-api|contracts\/[^/]+|libs\/[^/]+)$/;
// The one reader of the environment; everything else is handed its settings.
const READS_SETTINGS = ["crates/core/src/env.rs"];

function check(root) {
  const crates = cratesOf(root).filter((crate) => PURE.test(crate.path));
  const problems = [
    ...crates.flatMap(foreignLibraries),
    ...crates.flatMap((crate) => outsideCalls(root, crate, READS_SETTINGS)),
  ];
  return { problems, summary: `${crates.length} crates without input and output` };
}

const tree = (name, path, crate, expect) => ({
  name,
  files: plantedWorkspace({ [path]: { name: "planted", ...crate } }),
  expect,
});
const planted = [
  tree("a core in order", "crates/core", { uses: ["serde", "uuid"], tests: ["tokio"] }, undefined),
  tree("a primitive may use a runtime", "crates/jobs", { uses: ["tokio"] }, undefined),
  tree("a core with a database", "crates/core", { uses: ["sea-orm"] }, /`sea-orm` is not on the list/),
  tree("a contract with a runtime", "crates/contracts/mail", { uses: ["tokio"] }, /`tokio` is not on the list/),
  tree("a library with a web client", "crates/libs/crawler", { uses: ["reqwest"] }, /`reqwest` is not on the list/),
  tree("a core that reads a file", "crates/core", { code: "use std::fs;\n" }, /src\/lib\.rs:1: opens files/),
  tree(
    "a contract that reads the environment",
    "crates/contracts/mail",
    { code: 'fn a() {\n    let _ = std::env::var("A");\n}\n' },
    /src\/lib\.rs:2: reads the environment/,
  ),
];

await runGuard({ name: "core purity", check, planted });

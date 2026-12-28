#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Runs the guards side by side: first each self-test, then the check of the repository.
//
//   node tools/guards.mjs
//
// A new guard is a file `check-<name>.mjs` in this folder, with its line in one of the two lists.
import { spawn } from "node:child_process";
import { readdirSync } from "node:fs";
import { availableParallelism } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const folder = dirname(fileURLToPath(import.meta.url));

const GUARDS = [
  "core-purity",
  "crate-tiers",
  "data-files",
  "doc-drift",
  "entity-drift",
  "kit-classes",
  "licence-headers",
  "lock-clauses",
  "migration-lock",
  "no-raw-sql",
  "no-skips",
  "one-way-out",
  "port-ledger",
  "proof-makers",
  "recorded",
  "route-rules",
  "spec-strings",
  "tested-texts",
  "tool-contract",
  "tool-names",
  "view-times",
  "web-boundaries",
  "words",
];
// These need compiled crates, a build, the network or a running server. The justfile or scripts/verify.mjs calls them
// at their place.
const ELSEWHERE = [
  "dependencies",
  "dummy-feature",
  "release-build",
  "test-floor",
];

function unlisted() {
  const listed = new Set([...GUARDS, ...ELSEWHERE].map((name) => `check-${name}.mjs`));
  return readdirSync(folder).filter((file) => /^check-[^.]*\.mjs$/.test(file) && !listed.has(file));
}

function run(guard, ...options) {
  return new Promise((done) => {
    const program = spawn(process.execPath, [join(folder, `check-${guard}.mjs`), ...options]);
    let output = "";
    program.stdout.on("data", (text) => (output += text));
    program.stderr.on("data", (text) => (output += text));
    program.on("close", (code) => done({ passed: code === 0, output }));
  });
}

async function guardRound(guard) {
  const control = await run(guard, "--self-test");
  const repository = await run(guard);
  process.stdout.write(control.output + repository.output);
  return control.passed && repository.passed;
}

const waiting = [...GUARDS];
const results = [];
async function worker() {
  while (waiting.length > 0) results.push(await guardRound(waiting.shift()));
}
await Promise.all(Array.from({ length: Math.min(4, availableParallelism()) }, worker));

const forgotten = unlisted();
for (const file of forgotten) console.error(`guards: ${file} stands in no list of tools/guards.mjs`);
process.exitCode = results.every(Boolean) && forgotten.length === 0 ? 0 : 1;

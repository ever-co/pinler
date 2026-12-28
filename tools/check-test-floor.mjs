#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// The number of tests only goes up. `tools/test-floors.json` holds the lowest number each crate may have; a new crate
// with tests needs its line, and a line is never lowered.
//
// Tests that moved to another crate stand in `tools/test-moves.json`, by the names they have there:
// `{ "from": "crate", "to": "crate", "tests": ["name"] }`. The line of the crate they left may be lower by as many, when
// each of them is found in the other crate and its line went up by them. An entry counts in the branch that adds it, not
// afterwards.
//
//   node tools/check-test-floor.mjs            counts the tests and compares
//   node tools/check-test-floor.mjs --write    raises the floors to what is there
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { repository, runGuard } from "./lib/guard.mjs";

const FLOORS = "tools/test-floors.json";
// A planted tree brings its numbers along instead of compiling crates.
const PLANTED_TESTS = "tests.json";
const PLANTED_BEFORE = "floors-before.json";
const MOVES = "tools/test-moves.json";
const PLANTED_MOVES_BEFORE = "moves-before.json";

const readJson = (file) => JSON.parse(readFileSync(file, "utf8"));
const jsonOr = (file, fallback) => (existsSync(file) ? readJson(file) : fallback);

/** The tests of each crate, by the last part of their names. An ignored test does not count. */
function listTests(root) {
  const output = execFileSync(
    "cargo",
    ["nextest", "list", "--workspace", "--locked", "--message-format", "json"],
    { cwd: root, encoding: "utf8", maxBuffer: 256 * 1024 * 1024, stdio: ["ignore", "pipe", "inherit"] },
  );
  const names = {};
  for (const suite of Object.values(JSON.parse(output)["rust-suites"])) {
    const tests = Object.entries(suite.testcases).filter(([, test]) => !test.ignored);
    const crate = suite["package-name"];
    names[crate] = [...(names[crate] ?? []), ...tests.map(([name]) => name.split("::").at(-1))];
  }
  return Object.fromEntries(Object.entries(names).filter(([, tests]) => tests.length > 0));
}

const countsOf = (names) => Object.fromEntries(Object.entries(names).map(([crate, tests]) => [crate, tests.length]));

/** A file as it was where this branch left the common one, so that a change of it is seen. Needs `origin/develop`. */
function jsonBefore(root, path, fallback) {
  const git = (...options) =>
    execFileSync("git", options, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }).trim();
  const start = git("merge-base", "HEAD", "origin/develop");
  const existed = git("ls-tree", "--name-only", start, path) !== "";
  return existed ? JSON.parse(git("show", `${start}:${path}`)) : fallback;
}

const isIn = (names, crate, test) => (names[crate] ?? []).includes(test);

/** What is wrong with one move, and with the line of the crate it went to. */
function moveProblems({ from, to, tests }, names, floors, before) {
  const problems = [];
  if (from === to) problems.push(`${MOVES} moves tests of ${from} to itself`);
  for (const test of tests) {
    if (!isIn(names, to, test)) problems.push(`${MOVES} says that ${test} moved to ${to}, and it is not there`);
    if (isIn(names, from, test)) problems.push(`${MOVES} says that ${test} left ${from}, and it is still there`);
  }
  const wanted = (before[to] ?? 0) + new Set(tests).size;
  const floor = floors[to] ?? 0;
  if (floor < wanted) problems.push(`the floor of ${to} is ${floor}, with the tests that moved there it is at least ${wanted}`);
  return problems;
}

/** How many tests left each crate with the moves of this branch. */
function countMovedAway(moves) {
  const away = {};
  for (const { from, tests } of moves) away[from] = (away[from] ?? 0) + new Set(tests).size;
  return away;
}

function floorProblems(tests, floors, before, movedAway) {
  const problems = [];
  for (const [crate, floor] of Object.entries(floors)) {
    const count = tests[crate] ?? 0;
    if (count < floor) problems.push(`${crate} has ${count} tests, its floor is ${floor}`);
  }
  for (const crate of Object.keys(tests)) {
    if (!(crate in floors)) problems.push(`${crate} has no line in ${FLOORS}; run this program with --write`);
  }
  for (const [crate, floor] of Object.entries(before)) {
    const now = floors[crate] ?? 0;
    const wanted = floor - (movedAway[crate] ?? 0);
    if (now < wanted) problems.push(`the floor of ${crate} went down from ${floor} to ${now}`);
  }
  return problems;
}

/** The names in a planted tree: a list of them, or a number for tests whose names do not matter. */
function plantedNames(root) {
  const planted = Object.entries(readJson(join(root, PLANTED_TESTS)));
  const named = planted.map(([crate, tests]) => [crate, Array.isArray(tests) ? tests : Array(tests).fill("a_test")]);
  return Object.fromEntries(named);
}

function check(root) {
  const isPlanted = root !== repository;
  const names = isPlanted ? plantedNames(root) : listTests(root);
  const before = isPlanted ? jsonOr(join(root, PLANTED_BEFORE), {}) : jsonBefore(root, FLOORS, {});
  const movesBefore = isPlanted ? jsonOr(join(root, PLANTED_MOVES_BEFORE), []) : jsonBefore(root, MOVES, []);
  const known = new Set(movesBefore.map((move) => JSON.stringify(move)));
  const moves = jsonOr(join(root, MOVES), []).filter((move) => !known.has(JSON.stringify(move)));
  const floors = jsonOr(join(root, FLOORS), {});
  const tests = countsOf(names);
  const total = Object.values(tests).reduce((sum, count) => sum + count, 0);
  const problems = [
    ...floorProblems(tests, floors, before, countMovedAway(moves)),
    ...moves.flatMap((move) => moveProblems(move, names, floors, before)),
  ];
  return { problems, summary: `${total} tests, no crate below its floor` };
}

function raiseFloors() {
  const file = join(repository, FLOORS);
  const floors = jsonOr(file, {});
  const tests = countsOf(listTests(repository));
  for (const [crate, count] of Object.entries(tests)) floors[crate] = Math.max(count, floors[crate] ?? 0);
  const sorted = Object.fromEntries(Object.entries(floors).sort(([a], [b]) => a.localeCompare(b)));
  writeFileSync(file, `${JSON.stringify(sorted, null, 2)}\n`);
}

const planted = (name, tests, floors, expect, before = {}, moves = [], movesBefore = []) => ({
  name,
  expect,
  files: {
    [PLANTED_TESTS]: JSON.stringify(tests),
    [PLANTED_BEFORE]: JSON.stringify(before),
    [FLOORS]: JSON.stringify(floors),
    [MOVES]: JSON.stringify(moves),
    [PLANTED_MOVES_BEFORE]: JSON.stringify(movesBefore),
  },
});

const moved = [{ from: "core", to: "reader", tests: ["reads"] }];
const movedOnce = { core: ["adds"], reader: ["reads"] };
const twoInCore = { core: 2 };

if (process.argv[2] === "--write") {
  raiseFloors();
} else {
  await runGuard({
    name: "test floor",
    check,
    planted: [
      planted("more tests than before", { core: 5 }, { core: 4 }, undefined, { core: 3 }),
      planted("a lost test", { core: 3 }, { core: 4 }, /core has 3 tests, its floor is 4/),
      planted("a crate that lost all tests", {}, { core: 1 }, /core has 0 tests/),
      planted("a new crate without a line", { core: 1 }, {}, /core has no line/),
      planted("a lowered floor", { core: 3 }, { core: 3 }, /went down from 4 to 3/, { core: 4 }),
      planted("a removed line", {}, {}, /went down from 4 to 0/, { core: 4 }),
      planted("a test that moved", movedOnce, { core: 1, reader: 1 }, undefined, twoInCore, moved),
      planted("a move that is not written down", movedOnce, { core: 1, reader: 1 }, /went down from 2 to 1/, twoInCore),
      planted("a move of an earlier branch", movedOnce, { core: 1, reader: 1 }, /went down/, twoInCore, moved, moved),
      planted("a moved test that is nowhere", { core: ["adds"], reader: ["writes"] }, { core: 1, reader: 1 }, /it is not there/, twoInCore, moved),
      planted("a moved test that stayed", { core: ["reads"], reader: ["reads"] }, { core: 1, reader: 1 }, /it is still there/, twoInCore, moved),
      planted("a move the other line does not show", movedOnce, { core: 1, reader: 1 }, /it is at least 2/, { core: 2, reader: 1 }, moved),
    ],
  });
}

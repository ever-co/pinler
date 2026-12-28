#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// A module writes each moment of an answer as the old API wrote its dates, through `ever_pinler_core::moment`: in UTC,
// with three digits of a second's fraction. `time::serde::rfc3339` leaves a nought fraction out, so the answer would
// differ from the old one.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";

const MODULES = /^crates\/modules\/[^/]+\/src\/.*\.rs$/;
const PLAIN = /time::serde::rfc3339/;
// Moved by another lane (log of lane K, "For other lanes"). Each file leaves this list with its move.
const WAITING = new Set([
  "crates/modules/platform/src/checks/mod.rs",
  "crates/modules/platform/src/views/caller.rs",
  "crates/modules/platform/src/views/plugin.rs",
]);

function problemsIn(path, text) {
  return text.split("\n").flatMap((line, index) => {
    const comment = line.trimStart().startsWith("//");
    if (comment || !PLAIN.test(line)) return [];
    return [`${path}:${index + 1}: time::serde::rfc3339 in a module; write moments with ever_pinler_core::moment`];
  });
}

function check(root) {
  const files = filesOf(root).filter((path) => MODULES.test(path) && !WAITING.has(path));
  const problems = files.flatMap((path) => problemsIn(path, readFileSync(join(root, path), "utf8")));
  return { problems, summary: `${files.length} files of modules write moments as the old API did` };
}

const view = (code) => ({ "crates/modules/pins/src/views.rs": code });
const planted = [
  {
    name: "the shared way, and a comment that names the plain one",
    files: view('// not time::serde::rfc3339\n#[serde(with = "ever_pinler_core::moment")]\nat: OffsetDateTime,\n'),
  },
  {
    name: "a moment written the plain way",
    files: view('struct A {\n    #[serde(with = "time::serde::rfc3339")]\n    at: OffsetDateTime,\n}\n'),
    expect: /pins\/src\/views\.rs:2: time::serde::rfc3339/,
  },
  {
    name: "a missing moment written the plain way",
    files: view('#[serde(with = "time::serde::rfc3339::option")]\nat: Option<OffsetDateTime>,\n'),
    expect: /views\.rs:1: time::serde::rfc3339/,
  },
  {
    name: "the plain way taken in by name, in another file of a module",
    files: { "crates/modules/pins/src/answers/list.rs": "use time::serde::rfc3339;\n" },
    expect: /answers\/list\.rs:1: time::serde::rfc3339/,
  },
  {
    name: "outside the modules, and a file that waits for its lane",
    files: {
      "crates/contracts/pins-api/src/lib.rs": '#[serde(with = "time::serde::rfc3339")]\n',
      "crates/modules/platform/src/views/plugin.rs": '#[serde(with = "time::serde::rfc3339")]\n',
    },
  },
];

await runGuard({ name: "view times", check, planted });

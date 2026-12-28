#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Only the queue of jobs reads rows with a lock clause, where it saves two servers a race that neither can lose. A rule
// that needs such a lock to hold is wrong on a connection without one: compare and set instead, or queue a job.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { lineAt, rustCode } from "./lib/code.mjs";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";

const QUEUE = "crates/jobs/src/";
const LOCK = /\.lock_(?:with_behavior|with_tables(?:_behavior)?|exclusive|shared)\s*\(|\bLock(?:Type|Behavior)::|\bwith_lock\w*\s*\(/g;
// The one exception: a project held in the shared way. The contract promises that others may hold it the same way at
// once, which a row write cannot give, and the old product read it `FOR SHARE`. Only the shared lock, only there.
const SHARED_HOLD = { path: "crates/modules/projects/src/store.rs", clause: /^\.lock_shared\s*\($/ };

function allowed(path, clause) {
  return path === SHARED_HOLD.path && SHARED_HOLD.clause.test(clause);
}

function check(root) {
  const files = filesOf(root).filter((path) => /^crates\/.*\.rs$/.test(path) && !path.startsWith(QUEUE));
  const problems = files.flatMap((path) => {
    const code = rustCode(readFileSync(join(root, path), "utf8"));
    const found = [...code.matchAll(LOCK)].filter((match) => !allowed(path, match[0]));
    return found.map((match) => `${path}:${lineAt(code, match.index)}: a lock clause outside of ${QUEUE}`);
  });
  return { problems, summary: `${files.length} files without a lock clause` };
}

const module = (code) => ({ "crates/modules/pins/src/lib.rs": code });
const planted = [
  {
    name: "the queue, and a lock in memory",
    files: {
      "crates/jobs/src/table.rs": "fn a() { find().lock_with_behavior(LockType::Update, LockBehavior::SkipLocked); }\n",
      ...module("// .lock_exclusive()\nfn a() { state.lock().unwrap(); }\n"),
    },
  },
  {
    name: "a row lock",
    files: module("fn a() {\n    find().lock_exclusive();\n}\n"),
    expect: /pins\/src\/lib\.rs:2: a lock clause/,
  },
  { name: "a shared lock", files: module("fn a() { find().lock_shared(); }\n"), expect: /a lock clause/ },
  { name: "by its type", files: module("fn a() { query.lock(LockType::Update); }\n"), expect: /a lock clause/ },
  { name: "the shared hold of a project", files: { [SHARED_HOLD.path]: "fn a() { find().lock_shared(); }\n" } },
  {
    name: "another lock beside the shared hold",
    files: { [SHARED_HOLD.path]: "fn a() { find().lock_exclusive(); }\n" },
    expect: /projects\/src\/store\.rs:1: a lock clause/,
  },
];

await runGuard({ name: "lock clauses", check, planted });

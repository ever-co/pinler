// SPDX-License-Identifier: Apache-2.0
// What a crate without input and output may use: a written list of libraries, and nothing that reaches outside.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { lineAt, rustCodeWithoutTests } from "./code.mjs";
import { filesOf } from "./files.mjs";
import { repository } from "./guard.mjs";

const LIST = "tools/allowed-dependencies.json";
const allowed = JSON.parse(readFileSync(join(repository, LIST), "utf8"));

const REACHES_OUTSIDE = [
  { what: "reads the environment", pattern: /\bstd::env\b|\benv::(?:var|vars|var_os)\b|\boption_env!/g },
  { what: "opens files", pattern: /\b(?:std|tokio)::fs\b/g },
  { what: "starts programs", pattern: /\b(?:std|tokio)::process\b/g },
  { what: "opens connections", pattern: /\b(?:TcpStream|TcpListener|UdpSocket|UnixStream)\b|\btokio::net\b/g },
];

// `use std::{env, fs};` names the same things in one line.
const GROUPED = /\buse\s+(?:std|tokio)::\{([^;]*)\};/g;
const GROUP_MEMBERS = { env: "reads the environment", fs: "opens files", process: "starts programs" };

function groupedFindings(code) {
  const found = [];
  for (const match of code.matchAll(GROUPED)) {
    const members = match[1].split(/[^A-Za-z0-9_]+/);
    for (const [member, what] of Object.entries(GROUP_MEMBERS)) {
      if (members.includes(member)) found.push({ what, position: match.index });
    }
  }
  return found;
}

function findings(code) {
  const direct = REACHES_OUTSIDE.flatMap(({ what, pattern }) =>
    [...code.matchAll(pattern)].map((match) => ({ what, position: match.index })),
  );
  return [...direct, ...groupedFindings(code)];
}

/** Libraries a crate uses without standing on the written list. Tests may use what they need. */
export function foreignLibraries(crate) {
  const own = Object.keys(allowed.more[crate.path] ?? {});
  const known = new Set([...allowed.everywhere, ...own]);
  return crate.dependencies
    .filter((dependency) => !dependency.own && dependency.kind !== "dev" && !known.has(dependency.name))
    .map((dependency) => `${crate.name}: the library \`${dependency.name}\` is not on the list of ${LIST}`);
}

/** Places where the code of a crate reaches outside by itself. `except` holds paths that may. */
export function outsideCalls(root, crate, except = []) {
  const inside = `${crate.path}/src/`;
  const files = filesOf(root).filter((path) => path.startsWith(inside) && path.endsWith(".rs"));
  return files
    .filter((path) => !except.includes(path))
    .flatMap((path) => {
      const code = rustCodeWithoutTests(readFileSync(join(root, path), "utf8"));
      return findings(code).map(({ what, position }) => `${path}:${lineAt(code, position)}: ${what}`);
    });
}

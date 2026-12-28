#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Check the project's licence separately from the credits for adapted source files.
import { existsSync, readFileSync } from "node:fs";
import { basename, extname, join, posix } from "node:path";
import { filesOf } from "./lib/files.mjs";
import { runGuard } from "./lib/guard.mjs";

const OURS = "Apache-2.0";
const CREDITS = "CREDITS.md";
const EXTENSIONS = new Set(
  ".rs .ts .tsx .mts .cts .js .jsx .mjs .cjs .css .sh .py .sql .toml .yaml .yml".split(" "),
);
const NAMES = new Set(["justfile", "Dockerfile"]);

// The app as it was before, without headers. A line goes when its folder goes.
const BEFORE = [
  ".github/",
  ".specify/",
  "apps/api/",
  "apps/docs/",
  "apps/mcp/",
  "apps/web/",
  "packages/agent-skill/",
  "packages/destinations/",
  "packages/plugin-sdk/",
  "packages/plugins/",
  "packages/providers/",
  "scripts/",
  "Dockerfile",
  "compose.yaml",
  "pnpm-workspace.yaml",
];
const WRITTEN_BY_TOOLS = new Set(["pnpm-lock.yaml"]);

function needsHeader(path) {
  if (WRITTEN_BY_TOOLS.has(basename(path))) return false;
  if (BEFORE.some((start) => path === start || (start.endsWith("/") && path.startsWith(start)))) return false;
  return EXTENSIONS.has(extname(path)) || NAMES.has(basename(path));
}

/** The files named in the first column of the table of credits. */
function creditedFiles(root) {
  const file = join(root, CREDITS);
  if (!existsSync(file)) return [];
  // Some rows name a full path followed by sibling filenames.
  const paths = [];
  for (const [, cell] of readFileSync(file, "utf8").matchAll(/^\| ([^|]+)\|/gm)) {
    const [first, ...others] = [...cell.matchAll(/`([^`]+)`/g)].map((match) => match[1]);
    if (!first) continue;
    paths.push(first);
    for (const name of others) paths.push(name.includes("/") ? name : posix.join(posix.dirname(first), name));
  }
  return paths;
}

function headerProblem(path, text, credited) {
  const head = text.split("\n", 5).join("\n");
  const licence = /SPDX-License-Identifier: ([A-Za-z0-9.-]+)/.exec(head)?.[1];
  if (!licence) return `${path}: its first lines do not name a licence`;
  if (licence !== OURS) return `${path}: the licence ${licence} is not one of ours`;
  // Adapted source now carries the same SPDX identifier as new Pinler code.
  if (path.includes("/src/") && text.split("\n", 8).some((line) => line.includes(CREDITS)) && !credited.includes(path)) {
    return `${path}: source cites ${CREDITS}, but ${CREDITS} does not name it`;
  }
  return null;
}

function check(root) {
  const credited = creditedFiles(root);
  const files = filesOf(root).filter(needsHeader);
  const problems = files
    .map((path) => headerProblem(path, readFileSync(join(root, path), "utf8"), credited))
    .filter(Boolean);
  const gone = credited.filter((path) => !existsSync(join(root, path)));
  problems.push(...gone.map((path) => `${CREDITS}: ${path} does not exist`));
  return { problems, summary: `${files.length} files name their licence` };
}

const header = (licence) => `// SPDX-License-Identifier: ${licence}\n`;
const planted = [
  {
    name: "files in order",
    files: {
      "crates/core/src/lib.rs": header(OURS),
      "apps/api/src/main.ts": "export {};\n",
      "crates/core/src/env.rs": header("Apache-2.0"),
      [CREDITS]: "| File | Taken from |\n|---|---|\n| `crates/core/src/env.rs` | a project |\n",
      "notes.md": "words\n",
    },
  },
  { name: "no header", files: { "crates/core/src/lib.rs": "pub fn a() {}\n" }, expect: /do not name a licence/ },
  {
    name: "a header too far down",
    files: { "tools/a.mjs": `${"\n".repeat(6)}${header(OURS)}` },
    expect: /do not name a licence/,
  },
  { name: "a new folder", files: { "apps/app/src/a.tsx": "export {};\n" }, expect: /do not name a licence/ },
  { name: "another licence", files: { "a.rs": header("BUSL-1.1") }, expect: /BUSL-1\.1 is not one of ours/ },
  {
    name: "taken without credit",
    files: { "crates/a/src/lib.rs": header(OURS) + "// See CREDITS.md.\n" },
    expect: /does not name it/,
  },
  {
    name: "sibling credited in the same row",
    files: {
      "crates/a/src/lib.rs": header(OURS),
      "crates/a/src/read.rs": header(OURS) + "// See CREDITS.md.\n",
      [CREDITS]: "| `crates/a/src/lib.rs`, `read.rs` | a project |\n",
    },
  },
  { name: "credit for a lost file", files: { [CREDITS]: "| `a.rs` | a project |\n" }, expect: /a\.rs does not exist/ },
];

await runGuard({ name: "licence headers", check, planted });

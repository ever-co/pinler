#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Keeps the guides true to the code. It reads files only, so it runs where nothing was compiled.
//   - the tables of docs/modules.md and docs/plugins.md list every module, contract and plugin of the workspace, by its
//     folder and the name in its Cargo.toml, and nothing else;
//   - a row says whether crates/api/src/compose.rs names the part;
//   - every crate folder of those three kinds is a member of the workspace;
//   - a path the guides name exists, unless its line says that it comes later;
//   - every setting, route and agent tool that the pages of the docs site and the agent skill name exists
//     (`lib/doc-pages.mjs`);
//   - every setting of the server stands on a public page, or in a list that says why not (`lib/doc-settings.mjs`).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { pageProblems } from "./lib/doc-pages.mjs";
import { runGuard } from "./lib/guard.mjs";

const MODULES_GUIDE = "docs/modules.md";
const PLUGINS_GUIDE = "docs/plugins.md";
const GUIDES = [MODULES_GUIDE, PLUGINS_GUIDE, "AGENTS.md"];
const COMPOSITION = "crates/api/src/compose.rs";

const KINDS = [
  { label: "module", parent: "crates/modules", guide: MODULES_GUIDE, composed: true },
  { label: "contract", parent: "crates/contracts", guide: MODULES_GUIDE, composed: false },
  { label: "plugin", parent: "crates/plugins", guide: PLUGINS_GUIDE, composed: true },
];

const PART_FOLDER = /^crates\/(?:modules|contracts|plugins)\/[a-z0-9]+(?:-[a-z0-9]+)*$/;
const NAMED_PATH = /^(?:apps|contracts|crates|docs|packages|port|scripts|specs|tests|tools)\//;
const COMES_LATER = /\bcomes? with\b/i;

const read = (root, path) => readFileSync(join(root, path), "utf8");
const kindOf = (folder) => KINDS.find((kind) => folder.startsWith(`${kind.parent}/`));

/** The members of the workspace: the first quoted text of each line in `members = [...]`. */
function membersOf(root) {
  const manifest = read(root, "Cargo.toml");
  const block = /^members\s*=\s*\[([\s\S]*?)^\]/m.exec(manifest);
  if (!block) return [];
  const lines = block[1].split("\n");
  const quoted = lines.map((line) => /^\s*"([^"]+)"/.exec(line)?.[1]);
  return quoted.filter(Boolean);
}

function packageName(root, folder) {
  const file = join(root, folder, "Cargo.toml");
  if (!existsSync(file)) return null;
  const section = /^\[package\]\s*$([\s\S]*?)(?=^\[|(?![\s\S]))/m.exec(readFileSync(file, "utf8"));
  return /^name\s*=\s*"([^"]+)"/m.exec(section?.[1] ?? "")?.[1] ?? null;
}

/** Crate folders on the disk: a folder of one of the three kinds that holds a Cargo.toml. */
function crateFolders(root) {
  return KINDS.flatMap(({ parent }) => {
    const folder = join(root, parent);
    if (!existsSync(folder)) return [];
    const entries = readdirSync(folder, { withFileTypes: true }).filter((entry) => entry.isDirectory());
    const crates = entries.filter((entry) => existsSync(join(folder, entry.name, "Cargo.toml")));
    return crates.map((entry) => `${parent}/${entry.name}`);
  });
}

function isComposed(root, crate) {
  const file = join(root, COMPOSITION);
  if (!existsSync(file)) return false;
  const pattern = new RegExp(`\\b${crate.replaceAll("-", "_")}::`);
  return pattern.test(readFileSync(file, "utf8"));
}

/** The lines of a guide outside fenced code, with their numbers. */
function proseLines(text) {
  let isCode = false;
  const kept = [];
  text.split("\n").forEach((line, index) => {
    if (line.trimStart().startsWith("```")) {
      isCode = !isCode;
      return;
    }
    if (!isCode) kept.push({ line, number: index + 1 });
  });
  return kept;
}

const cellsOf = (line) => line.trim().slice(1, -1).split("|").map((cell) => cell.trim());
const codeIn = (cell) => /^`([^`]+)`$/.exec(cell)?.[1] ?? null;
const isTableLine = (line) => line.trim().startsWith("|") && line.trim().endsWith("|");

/** Rows of a guide whose first cell is the folder of a module, a contract or a plugin. */
function rowsOf(guide, text) {
  const rows = [];
  let header = [];
  for (const { line, number } of proseLines(text)) {
    if (!isTableLine(line)) {
      header = [];
      continue;
    }
    const cells = cellsOf(line);
    if (header.length === 0) {
      header = cells;
      continue;
    }
    const folder = codeIn(cells[0]);
    if (!folder || !PART_FOLDER.test(folder)) continue;
    const column = (name) => cells[header.indexOf(name)];
    rows.push({ guide, number, folder, crate: codeIn(column("Crate") ?? ""), inBuild: column("In the build") });
  }
  return rows;
}

function rowProblems(root, row, members) {
  const where = `${row.guide}:${row.number}`;
  const kind = kindOf(row.folder);
  if (!members.has(row.folder)) return [`${where}: ${row.folder} has a row and is no member of Cargo.toml`];
  const problems = [];
  if (row.guide !== kind.guide) problems.push(`${where}: ${row.folder} is a ${kind.label}; its row belongs in ${kind.guide}`);
  const name = packageName(root, row.folder);
  if (row.crate !== name) problems.push(`${where}: the row of ${row.folder} says ${row.crate}; its Cargo.toml says ${name}`);
  if (!kind.composed) return problems;
  const isNamed = isComposed(root, name ?? "");
  const says = row.inBuild === "yes";
  if (row.inBuild !== "yes" && row.inBuild !== "no") {
    problems.push(`${where}: the row of ${row.folder} says "${row.inBuild}" in the build; write yes or no`);
  } else if (says !== isNamed) {
    const fact = isNamed ? "names it" : "does not name it";
    problems.push(`${where}: the row of ${row.folder} says ${row.inBuild} in the build; ${COMPOSITION} ${fact}`);
  }
  return problems;
}

function coverageProblems(rows, members, folders) {
  const listed = new Set(rows.map((row) => row.folder));
  const problems = [];
  for (const folder of [...members].filter(kindOf)) {
    if (!listed.has(folder)) problems.push(`${folder} is a member of Cargo.toml and has no row in ${kindOf(folder).guide}`);
  }
  for (const folder of folders.filter((one) => !members.has(one))) {
    problems.push(`${folder} holds a crate and is no member of Cargo.toml`);
  }
  const seen = new Set();
  for (const row of rows) {
    if (seen.has(row.folder)) problems.push(`${row.guide}:${row.number}: ${row.folder} has a second row`);
    seen.add(row.folder);
  }
  return problems;
}

/** `crates/{api,web}` stands for two paths. */
function expanded(path) {
  const braces = /\{([^{}]*)\}/.exec(path);
  if (!braces) return [path];
  const [before, after] = [path.slice(0, braces.index), path.slice(braces.index + braces[0].length)];
  return braces[1].split(",").flatMap((choice) => expanded(before + choice + after));
}

function exists(root, path) {
  const plain = path.replace(/\/$/, "");
  const wildcard = plain.indexOf("*");
  if (wildcard === -1) return existsSync(join(root, plain));
  return existsSync(join(root, plain.slice(0, plain.lastIndexOf("/", wildcard))));
}

function pathProblems(root, guide, text) {
  const problems = [];
  for (const { line, number } of proseLines(text)) {
    if (COMES_LATER.test(line)) continue;
    for (const [, code] of line.matchAll(/`([^`\s]+)`/g)) {
      if (!NAMED_PATH.test(code) || /[<>]/.test(code)) continue;
      const missing = expanded(code).filter((path) => !exists(root, path));
      problems.push(...missing.map((path) => `${guide}:${number}: ${path} does not exist`));
    }
  }
  return problems;
}

function check(root) {
  const missingGuides = GUIDES.filter((guide) => !existsSync(join(root, guide)));
  if (missingGuides.length > 0) return { problems: missingGuides.map((guide) => `${guide} is missing`), summary: "" };
  const members = new Set(membersOf(root));
  const rows = [MODULES_GUIDE, PLUGINS_GUIDE].flatMap((guide) => rowsOf(guide, read(root, guide)));
  const pages = pageProblems(root);
  const problems = [
    ...coverageProblems(rows, members, crateFolders(root)),
    ...rows.flatMap((row) => rowProblems(root, row, members)),
    ...GUIDES.flatMap((guide) => pathProblems(root, guide, read(root, guide))),
    ...pages.problems,
  ];
  const guides = `${rows.length} rows and the paths of ${GUIDES.length} guides match the code`;
  return { problems, summary: `${guides}; the ${pages.named} names on ${pages.pages} docs pages exist` };
}

const WORKSPACE = `[workspace]
members = [
  # T1 contracts
  "crates/contracts/notes-api",     # what others ask about notes
  # T4 modules and plugins
  "crates/modules/notes",           # notes of a workspace
  "crates/plugins/notes-fake",      # notes in memory
  # T5 composition
  "crates/api",
]
`;
const crate = (name) => `[package]\nname = "${name}"\nversion.workspace = true\n\n[dependencies]\nserde.workspace = true\n`;
const MODULES = `# Modules

The composition is in \`crates/api/src/compose.rs\`. The scaffold \`tools/new-module.mjs\` comes with T015.

\`\`\`rust
let path = "crates/modules/gone";
\`\`\`

| Folder | Crate | In the build | What it does |
|---|---|---|---|
| \`crates/modules/notes\` | \`ever-pinler-mod-notes\` | yes | notes |

| Folder | Crate | What it holds |
|---|---|---|
| \`crates/contracts/notes-api\` | \`ever-pinler-notes-api\` | what others ask about notes |
`;
const PLUGINS = `# Plugins

| Folder | Crate | In the build | Contract | What it does |
|---|---|---|---|---|
| \`crates/plugins/notes-fake\` | \`ever-pinler-plugin-notes-fake\` | no | \`notes\` | notes in memory |
`;
const SOUND = {
  "Cargo.toml": WORKSPACE,
  "crates/contracts/notes-api/Cargo.toml": crate("ever-pinler-notes-api"),
  "crates/modules/notes/Cargo.toml": crate("ever-pinler-mod-notes"),
  "crates/plugins/notes-fake/Cargo.toml": crate("ever-pinler-plugin-notes-fake"),
  "crates/api/Cargo.toml": crate("ever-pinler-api"),
  "crates/api/src/compose.rs": "let registry = registry.module(ever_pinler_mod_notes::NotesModule);\n",
  [MODULES_GUIDE]: MODULES,
  [PLUGINS_GUIDE]: PLUGINS,
  "AGENTS.md": "The parts are in `crates/{modules,plugins}` and `crates/contracts/<name>`.\n",
};
const API = JSON.stringify({
  paths: {
    "/v1/notes": { get: { "x-pinler-tool": { name: "list_notes" } } },
    "/v1/notes/{id}": { delete: { "x-pinler-tool": { name: "delete_note" } } },
  },
});
const OLD_API = JSON.stringify({ paths: { "/v1/notes": { get: {} } } });
const HELD_PAGE = [
  "# Notes",
  "",
  "`GET /v1/notes` and `DELETE /v1/notes/{noteId}` are the tools `list_notes` and `delete_note`, under `/v1/notes/`.",
  "",
  "Set `PINLER_NOTES_LIMIT` or `PINLER_INSTALL_DIR`. A switched off module answers `module_off`.",
  "",
].join("\n");
const LEDGER = "key,used_in,source,only_tests,owner,status,target,proof";
const PAGES = {
  "contracts/openapi/pinler-api.v1.json": API,
  "contracts/openapi/old.json": OLD_API,
  "contracts/tools/names.json": JSON.stringify({ present: ["list_notes"], to_come: [] }),
  "port/tools.csv": "tool,file,line,owner,status,target,proof\nadd_note,apps/mcp/src/notes.ts,1,017,open,,\n",
  "port/settings.csv": [
    LEDGER,
    "NOTES_API_KEY,1,apps/api/src/notes.ts,,017,open,,",
    "NOTES_MAIL_KEY,1,apps/api/src/notes.ts,,017,open,,",
    "NOTES_TEST_DATABASE,1,,yes,020,open,,",
    "NOTES_CACHE_SIZE,1,apps/api/src/notes.ts,,017,open,,",
    "",
  ].join("\n"),
  "tools/settings-without-page.json": JSON.stringify({ settings: { "NOTES_CACHE_*": "The image sets it." } }),
  "crates/modules/notes/src/settings.rs": 'const LIMIT: &str = "PINLER_NOTES_LIMIT";\n',
  "scripts/cli/install.sh": 'folder="${PINLER_INSTALL_DIR:-$HOME/.local/bin}"\n',
  "apps/docs/docs/notes.md": "Use `add_note`, `list_notes`, `GET /v1/notes`, `NOTES_API_KEY`, not `canonical_url`.\nOr `NOTES_<PROVIDER>_KEY`.\n",
  "apps/docs/held/notes.md": HELD_PAGE,
};
const tree = (name, change, expect) => ({ name, files: { ...SOUND, ...change }, expect });
const pages = (name, change, expect) => tree(name, { ...PAGES, ...change }, expect);
const NOTES_ROW = "| `crates/modules/notes` | `ever-pinler-mod-notes` | yes | notes |";
const withRow = (row) => MODULES.replace(NOTES_ROW, `${NOTES_ROW}\n${row}`);
const planted = [
  tree("the guides in order", {}, undefined),
  tree(
    "a row for a module that is gone",
    { [MODULES_GUIDE]: withRow("| `crates/modules/drafts` | `ever-pinler-mod-drafts` | no | drafts |") },
    /docs\/modules\.md:\d+: crates\/modules\/drafts has a row and is no member of Cargo\.toml/,
  ),
  tree(
    "a module without a row",
    {
      "Cargo.toml": WORKSPACE.replace('  "crates/api",', '  "crates/modules/alerts",\n  "crates/api",'),
      "crates/modules/alerts/Cargo.toml": crate("ever-pinler-mod-alerts"),
    },
    /crates\/modules\/alerts is a member of Cargo\.toml and has no row in docs\/modules\.md/,
  ),
  tree(
    "a plugin without a row",
    { [PLUGINS_GUIDE]: PLUGINS.replace(/^\| `crates\/plugins\/notes-fake`.*\n/m, "") },
    /crates\/plugins\/notes-fake is a member of Cargo\.toml and has no row in docs\/plugins\.md/,
  ),
  tree(
    "a contract without a row",
    { [MODULES_GUIDE]: MODULES.replace(/^\| `crates\/contracts\/notes-api`.*\n/m, "") },
    /crates\/contracts\/notes-api is a member of Cargo\.toml and has no row in docs\/modules\.md/,
  ),
  tree(
    "a crate that was renamed",
    { "crates/modules/notes/Cargo.toml": crate("ever-pinler-mod-notebook") },
    /the row of crates\/modules\/notes says ever-pinler-mod-notes; its Cargo\.toml says ever-pinler-mod-notebook/,
  ),
  tree(
    "a module the composition no longer names",
    { "crates/api/src/compose.rs": "let registry = registry;\n" },
    /the row of crates\/modules\/notes says yes in the build; crates\/api\/src\/compose\.rs does not name it/,
  ),
  tree(
    "a plugin in the build that the row says is out",
    {
      "crates/api/src/compose.rs":
        "let registry = registry.module(ever_pinler_mod_notes::NotesModule);\nregistry.plugin(ever_pinler_plugin_notes_fake::NotesFake);\n",
    },
    /the row of crates\/plugins\/notes-fake says no in the build; crates\/api\/src\/compose\.rs names it/,
  ),
  tree(
    "a plugin listed with the modules",
    { [MODULES_GUIDE]: withRow("| `crates/plugins/notes-fake` | `ever-pinler-plugin-notes-fake` | no | notes |") },
    /crates\/plugins\/notes-fake is a plugin; its row belongs in docs\/plugins\.md/,
  ),
  tree(
    "a crate folder that is no member",
    { "crates/plugins/old-fake/Cargo.toml": crate("ever-pinler-plugin-old-fake") },
    /crates\/plugins\/old-fake holds a crate and is no member of Cargo\.toml/,
  ),
  tree(
    "a path that is gone",
    { [PLUGINS_GUIDE]: `${PLUGINS}\nThe host is in \`crates/plugin-host/src/host.rs\`.\n` },
    /docs\/plugins\.md:\d+: crates\/plugin-host\/src\/host\.rs does not exist/,
  ),
  tree(
    "one of two paths in braces is gone",
    { "AGENTS.md": "The parts are in `crates/{modules,mods}`.\n" },
    /AGENTS\.md:1: crates\/mods does not exist/,
  ),
  pages("docs pages that name what exists", {}, undefined),
  pages(
    "a held page names a route the new server does not have",
    { "apps/docs/held/notes.md": `${HELD_PAGE}Send \`PATCH /v1/notes/{id}\`.\n` },
    /apps\/docs\/held\/notes\.md:6: PATCH \/v1\/notes\/\{id\} is no route of contracts\/openapi\/pinler-api\.v1\.json/,
  ),
  pages(
    "a held page names a path the new server does not have",
    { "apps/docs/held/notes.md": `${HELD_PAGE}Read \`/v1/drafts\`.\n` },
    /apps\/docs\/held\/notes\.md:6: \/v1\/drafts is no path of contracts\/openapi\/pinler-api\.v1\.json/,
  ),
  pages(
    "a public page names a route only the new server has",
    { "apps/docs/docs/notes.md": "Send `DELETE /v1/notes/{id}`.\n" },
    /apps\/docs\/docs\/notes\.md:1: DELETE \/v1\/notes\/\{id\} is no route of contracts\/openapi\/old\.json/,
  ),
  pages(
    "a held page names a tool the new server does not have",
    { "apps/docs/held/notes.md": `${HELD_PAGE}Ask \`add_note\`.\n` },
    /apps\/docs\/held\/notes\.md:6: the tool add_note is not in contracts\/openapi\/pinler-api\.v1\.json/,
  ),
  pages(
    "the agent skill names a tool that is gone",
    { "packages/agent-skill/skills/pinler/SKILL.md": "Ask `archive_note`.\n" },
    /packages\/agent-skill\/skills\/pinler\/SKILL\.md:1: the tool archive_note is not in contracts\/tools\/names\.json/,
  ),
  pages(
    "a held page names a setting the new server does not read",
    { "apps/docs/held/notes.md": `${HELD_PAGE}Set PINLER_NOTES_COLOUR.\n` },
    /apps\/docs\/held\/notes\.md:6: the setting PINLER_NOTES_COLOUR is not in crates\/ or the install scripts/,
  ),
  pages(
    "a public page names a setting the ledger does not know",
    { "apps/docs/docs/notes.md": "Set `NOTES_SECRET`.\n" },
    /apps\/docs\/docs\/notes\.md:1: the setting NOTES_SECRET is not in port\/settings\.csv/,
  ),
  pages(
    "a setting that no public page names",
    { "apps/docs/docs/notes.md": "Use `add_note` with `NOTES_API_KEY`.\n" },
    /no public docs page names the setting NOTES_MAIL_KEY/,
  ),
  pages(
    "a reason for a setting that stands on a page",
    { "tools/settings-without-page.json": '{"settings":{"NOTES_CACHE_*":"x","NOTES_API_KEY":"x"}}' },
    /settings-without-page\.json: NOTES_API_KEY stands on a page or is no setting any more/,
  ),
];

await runGuard({ name: "doc drift", check, planted });

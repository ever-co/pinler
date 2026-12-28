// SPDX-License-Identifier: Apache-2.0
// The settings, routes and agent tools that the pages of the docs site name, against what exists. It reads files only.
//
// The public edition (`apps/docs/docs`) and the agent skill describe the server that runs today; the held edition
// (`apps/docs/held`) describes the new one. So a name on a public page is looked up in the ledger and the API of the
// old app, and a name on a held page in the code and the API document of the new server:
//   - a setting, such as `PINLER_PUBLIC_URL`: in `port/settings.csv`; for a held page a quoted text in `crates/` or a
//     word of the install scripts of the command line;
//   - a route, such as `GET /v1/projects/{id}`, or a path: in `contracts/openapi/old.json`; for a held page in
//     `contracts/openapi/pinler-api.v1.json`. A path that ends with `/` names the start of routes;
//   - a tool, such as `list_projects`: in `contracts/tools/names.json` or `port/tools.csv`; for a held page a tool of
//     `contracts/openapi/pinler-api.v1.json`.
// The other way round, every setting of the old app stands on a public page (`doc-settings.mjs`).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { settingProblems, WITHOUT_PAGE } from "./doc-settings.mjs";

const PUBLIC_PAGES = "apps/docs/docs";
const HELD_PAGES = "apps/docs/held";
const SKILL = "packages/agent-skill/skills/pinler/SKILL.md";
const OLD_API = "contracts/openapi/old.json";
const NEW_API = "contracts/openapi/pinler-api.v1.json";
const TOOL_NAMES = "contracts/tools/names.json";
const OLD_TOOLS = "port/tools.csv";
const OLD_SETTINGS = "port/settings.csv";
const NEW_CODE = "crates";
const INSTALL_SCRIPTS = ["scripts/cli/install.sh", "scripts/cli/install.ps1"];

/**
 * Words that look like tools and are none: fields of front matter and of a form, a code of an error answer, and the
 * kinds of caller a limit names.
 */
const NOT_TOOLS = new Set([
  "canonical_url",
  "cover_alt",
  "cover_credit",
  "demo_role",
  "integration_key",
  "module_off",
  "operator_key",
  "public_link",
  "public_repo",
  "tool_height",
  "tool_title",
]);

/** Codes of an error answer, written like settings. */
const NOT_SETTINGS = new Set(["DEMO_UNAVAILABLE"]);

const METHODS = new Set(["get", "post", "put", "patch", "delete"]);
const ROUTE = /\b(GET|POST|PUT|PATCH|DELETE)\s+(\/v1\/[^\s`)<>,;"'|]*)/g;
const PATH = /(?<!\b(?:GET|POST|PUT|PATCH|DELETE)\s+)(?<![\w/])(\/v1\/[A-Za-z0-9_{}/.:<>-]*)/g;
const QUOTED_KEY = /`([A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)(?:=[^`]*)?`/g;
const BARE_KEY = /\bPINLER_[A-Z0-9]+(?:_[A-Z0-9]+)*\b/g;
const TOOL = /`([a-z][a-z0-9]*(?:_[a-z0-9]+)+)`/g;
const LITERAL_KEY = /"([A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)"/g;

const readText = (root, path) => (existsSync(join(root, path)) ? readFileSync(join(root, path), "utf8") : "");
const readJson = (root, path, empty) => (existsSync(join(root, path)) ? JSON.parse(readText(root, path)) : empty);

/** The files below a folder whose names end so, as paths from the root. */
function filesIn(root, folder, endings) {
  const full = join(root, folder);
  if (!existsSync(full)) return [];
  return readdirSync(full, { withFileTypes: true }).flatMap((entry) => {
    const path = `${folder}/${entry.name}`;
    if (entry.isDirectory()) return filesIn(root, path, endings);
    return endings.some((ending) => entry.name.endsWith(ending)) ? [path] : [];
  });
}

/** One column of a ledger file, by the name in its first line. Ledger cells before it hold no comma. */
function columnOf(root, path, name) {
  const [header, ...lines] = readText(root, path).split(/\r?\n/).filter(Boolean);
  const at = (header ?? "").split(",").indexOf(name);
  return at === -1 ? [] : lines.map((line) => line.split(",")[at]);
}

/** A path as the API documents write it: `{id}`, `<id>` and `:id` are all one parameter; no query, no last `/`. */
function plainPath(path) {
  const bare = path.split("?")[0].replace(/[.:]+$/, "");
  const named = bare.replace(/\{[^}]*\}|<[^>]*>|(?<=\/):[A-Za-z]+/g, "{}");
  return named.replace(/\/$/, "");
}

function routesOf(document) {
  const routes = new Set();
  for (const [path, item] of Object.entries(document.paths ?? {})) {
    for (const method of Object.keys(item).filter((one) => METHODS.has(one))) {
      routes.add(`${method.toUpperCase()} ${plainPath(path)}`);
    }
  }
  return routes;
}

function toolsOf(document) {
  const operations = Object.values(document.paths ?? {}).flatMap((item) => Object.values(item));
  return new Set(operations.map((operation) => operation?.["x-pinler-tool"]?.name).filter(Boolean));
}

/** What exists for the pages of one edition. */
function inventories(root) {
  const oldApi = readJson(root, OLD_API, { paths: {} });
  const newApi = readJson(root, NEW_API, { paths: {} });
  const names = readJson(root, TOOL_NAMES, { present: [], to_come: [] });
  const newKeys = new Set();
  for (const file of filesIn(root, NEW_CODE, [".rs"])) {
    for (const [, key] of readText(root, file).matchAll(LITERAL_KEY)) newKeys.add(key);
  }
  for (const script of INSTALL_SCRIPTS) {
    for (const [key] of readText(root, script).matchAll(BARE_KEY)) newKeys.add(key);
  }
  const oldTools = [...names.present, ...names.to_come, ...columnOf(root, OLD_TOOLS, "tool")];
  return {
    public: {
      api: OLD_API,
      routes: routesOf(oldApi),
      tools: new Set(oldTools),
      keys: new Set(columnOf(root, OLD_SETTINGS, "key")),
      keysFrom: OLD_SETTINGS,
      toolsFrom: `${TOOL_NAMES} or ${OLD_TOOLS}`,
    },
    held: {
      api: NEW_API,
      routes: routesOf(newApi),
      tools: toolsOf(newApi),
      keys: newKeys,
      keysFrom: `${NEW_CODE}/ or the install scripts`,
      toolsFrom: NEW_API,
    },
  };
}

function pathExists(routes, written) {
  const plain = plainPath(written);
  const paths = [...routes].map((route) => route.slice(route.indexOf(" ") + 1));
  if (!written.split("?")[0].endsWith("/")) return paths.includes(plain);
  return paths.some((path) => path === plain || path.startsWith(`${plain}/`));
}

/** The names one line of a page holds, each with whether it exists. */
function namesIn(line, known) {
  const names = [];
  for (const [, method, path] of line.matchAll(ROUTE)) {
    const exists = known.routes.has(`${method} ${plainPath(path)}`);
    names.push({ exists, problem: `${method} ${path} is no route of ${known.api}` });
  }
  for (const [, path] of line.matchAll(PATH)) {
    names.push({ exists: pathExists(known.routes, path), problem: `${path} is no path of ${known.api}` });
  }
  const keys = new Set([...line.matchAll(QUOTED_KEY)].map((match) => match[1]));
  for (const [key] of line.matchAll(BARE_KEY)) keys.add(key);
  for (const key of keys) {
    if (NOT_SETTINGS.has(key)) continue;
    names.push({ exists: known.keys.has(key), problem: `the setting ${key} is not in ${known.keysFrom}` });
  }
  for (const [, tool] of line.matchAll(TOOL)) {
    if (NOT_TOOLS.has(tool)) continue;
    names.push({ exists: known.tools.has(tool), problem: `the tool ${tool} is not in ${known.toolsFrom}` });
  }
  return names;
}

function fileNames(root, file, known) {
  const lines = readText(root, file).split("\n");
  return lines.flatMap((line, index) => {
    const where = `${file}:${index + 1}`;
    return namesIn(line, known).map((name) => ({ ...name, where }));
  });
}

/** The settings of the ledger that no public page names. A tree without the ledger has none. */
function settingsWithoutPage(root, publicFiles) {
  const keys = columnOf(root, OLD_SETTINGS, "key");
  const forTests = columnOf(root, OLD_SETTINGS, "only_tests");
  const ledger = keys.map((key, index) => ({ key, isOnlyForTests: forTests[index] === "yes" }));
  const { settings } = readJson(root, WITHOUT_PAGE, { settings: {} });
  return settingProblems(ledger, settings, publicFiles.map((file) => readText(root, file)));
}

/** What the docs pages and the agent skill name that does not exist, and the settings that stand on no page. */
export function pageProblems(root) {
  const known = inventories(root);
  const publicFiles = [...filesIn(root, PUBLIC_PAGES, [".md", ".mdx"])];
  if (existsSync(join(root, SKILL))) publicFiles.push(SKILL);
  const heldFiles = filesIn(root, HELD_PAGES, [".md", ".mdx"]);
  const names = [
    ...publicFiles.flatMap((file) => fileNames(root, file, known.public)),
    ...heldFiles.flatMap((file) => fileNames(root, file, known.held)),
  ];
  const gone = names.filter((name) => !name.exists).map((name) => `${name.where}: ${name.problem}`);
  const problems = [...gone, ...settingsWithoutPage(root, publicFiles)];
  return { problems, named: names.length, pages: publicFiles.length + heldFiles.length };
}

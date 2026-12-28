#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// The class names the kit carries from the old stylesheet, and nothing else that is global:
//
//   1. Every name of `packages/kit/ui/src/styles/classes.json` has a rule in the file its list is named after, and
//      every class that the six stylesheets of the kit name stands in that list, once.
//   2. The names the old screens wrote without a rule (`withoutRule`) still have none.
//   3. No other stylesheet of the web app makes a global class: a part keeps its own in a `*.module.css`, and
//      `:global(...)` there may only name a class of the list.
//   4. No name of the list is also a class of the utility framework, which would give it a second meaning.
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { filesOf } from "./lib/files.mjs";
import { repository, runGuard } from "./lib/guard.mjs";

const STYLES = "packages/kit/ui/src/styles";
const LIST = `${STYLES}/classes.json`;
const KIT_FILES = ["base", "frame", "vocabulary", "research", "entry", "assistant"];
const TOKENS = "packages/kit/tokens/src/tokens.css";
const WEB_STYLESHEETS = /^(?:apps\/app\/src|packages\/(?:shell|(?:contract|features|kit|runtime)\/[^/]+)\/src)\/.*\.css$/;
const CLASS = /\.(-?[_a-zA-Z][\w-]*)/g;

const withoutComments = (css) => css.replace(/\/\*[\s\S]*?\*\//g, "");

/** The selectors of a stylesheet, without the conditions of `@media` and the other at-rules. */
function selectorsOf(css) {
  return [...withoutComments(css).matchAll(/([^{};]+)\{/g)]
    .map((match) => match[1].trim())
    .filter((selector) => !selector.startsWith("@"));
}

function classesOf(selector) {
  return [...selector.matchAll(CLASS)].map((match) => match[1]);
}

function namedClasses(css) {
  return new Set(selectorsOf(css).flatMap(classesOf));
}

/** The classes inside `:global(...)`, the only global names a module may write. */
function globalClasses(css) {
  const inside = [...withoutComments(css).matchAll(/:global\(([^)]*)\)/g)].map((match) => match[1]);
  return inside.flatMap(classesOf);
}

function listProblems(list) {
  const problems = [];
  const home = new Map();
  for (const [file, names] of Object.entries(list)) {
    for (const name of names) {
      if (home.has(name)) problems.push(`${LIST}: .${name} stands in "${home.get(name)}" and in "${file}"`);
      home.set(name, file);
    }
  }
  for (const file of Object.keys(list)) {
    const known = file === "withoutRule" || KIT_FILES.includes(file);
    if (!known) problems.push(`${LIST}: "${file}" is no stylesheet of the kit`);
  }
  return { problems, home };
}

function kitProblems(root, list, home) {
  const problems = [];
  for (const file of KIT_FILES) {
    const path = `${STYLES}/${file}.css`;
    const named = namedClasses(readFileSync(join(root, path), "utf8"));
    for (const name of list[file] ?? []) {
      if (!named.has(name)) problems.push(`${path}: .${name} is in the list of ${file} and has no rule there`);
    }
    for (const name of named) {
      const listed = home.get(name);
      if (listed === "withoutRule") problems.push(`${path}: .${name} has a rule now; move it to the list of ${file}`);
      if (!listed) problems.push(`${path}: .${name} is a new global class; add it to ${LIST} in the same change`);
    }
  }
  return problems;
}

function otherProblems(root, home) {
  const own = new Set([...KIT_FILES, "index", "layers"].map((file) => `${STYLES}/${file}.css`));
  const sheets = filesOf(root).filter((path) => WEB_STYLESHEETS.test(path) && !own.has(path) && path !== TOKENS);
  const problems = [];
  for (const path of sheets) {
    const css = readFileSync(join(root, path), "utf8");
    if (!path.endsWith(".module.css")) {
      for (const name of namedClasses(css)) problems.push(`${path}: .${name} is a global class outside the kit`);
      continue;
    }
    for (const name of globalClasses(css)) {
      if (!home.has(name)) problems.push(`${path}: :global(.${name}) names a class the kit does not carry`);
    }
  }
  return problems;
}

/** The compiler of the utility framework that the app builds with, or nothing where it is not installed. */
function utilityCompiler() {
  const require = createRequire(join(repository, "apps/app/package.json"));
  let framework;
  try {
    framework = require("tailwindcss");
  } catch {
    return null;
  }
  const load = async (id, base) => {
    const path = id.startsWith("tailwindcss/") ? require.resolve(id) : resolve(base, id);
    return { path, base: dirname(path), content: readFileSync(path, "utf8") };
  };
  return (css) => framework.compile(css, { base: repository, loadStylesheet: load });
}

async function utilityProblems(root, home) {
  const compiler = utilityCompiler();
  if (!compiler) return { problems: [], note: "utilities not compared: tailwindcss is not installed" };
  const tokens = existsSync(join(root, TOKENS)) ? readFileSync(join(root, TOKENS), "utf8") : "";
  const { build } = await compiler(`@import "tailwindcss/theme.css";\n${tokens}\n@import "tailwindcss/utilities.css";\n`);
  const made = namedClasses(build([...home.keys()]));
  const problems = [...home.keys()]
    .filter((name) => made.has(name))
    .map((name) => `${LIST}: .${name} is also a class of the utility framework`);
  return { problems, note: "" };
}

async function check(root) {
  const list = JSON.parse(readFileSync(join(root, LIST), "utf8"));
  const { problems, home } = listProblems(list);
  problems.push(...kitProblems(root, list, home), ...otherProblems(root, home));
  const utilities = await utilityProblems(root, home);
  problems.push(...utilities.problems);
  const carried = KIT_FILES.reduce((sum, file) => sum + (list[file]?.length ?? 0), 0);
  const without = list.withoutRule?.length ?? 0;
  const summary = [`${carried} carried names have their rules, ${without} names stay without one`, utilities.note];
  return { problems, summary: summary.filter(Boolean).join("; ") };
}

const inOrder = {
  [LIST]: JSON.stringify({ base: ["primary"], frame: ["sidebar"], vocabulary: ["panel", "notice"], withoutRule: ["usage"] }),
  [`${STYLES}/base.css`]: "@layer kit { .primary { color: var(--on-ink); } }\n",
  [`${STYLES}/frame.css`]: "@layer kit { .sidebar { display: flex; } .sidebar > .notice { margin: 0; } }\n",
  [`${STYLES}/vocabulary.css`]: "/* .comment is no rule */\n@layer kit { .panel, .notice { padding: 24px; } }\n",
  [`${STYLES}/research.css`]: "",
  [`${STYLES}/entry.css`]: "",
  [`${STYLES}/assistant.css`]: "",
  [`${STYLES}/index.css`]: "@import './base.css';\n",
  "packages/shell/src/frame.module.css": "@layer parts { .own { gap: 4px; } .own :global(.panel) { gap: 0; } }\n",
};

const changed = (path, text) => ({ ...inOrder, [path]: text });
const listed = (list) => changed(LIST, JSON.stringify({ ...JSON.parse(inOrder[LIST]), ...list }));

const planted = [
  { name: "a kit in order", files: inOrder },
  {
    name: "a name without its rule",
    files: listed({ base: ["primary", "quiet"] }),
    expect: /base\.css: \.quiet is in the list of base and has no rule there/,
  },
  {
    name: "a new global class",
    files: changed(`${STYLES}/vocabulary.css`, "@layer kit { .panel, .notice, .banner { padding: 24px; } }\n"),
    expect: /vocabulary\.css: \.banner is a new global class/,
  },
  {
    name: "a name in two lists",
    files: listed({ base: ["primary", "panel"] }),
    expect: /\.panel stands in "base" and in "vocabulary"/,
  },
  {
    name: "a name without a rule that got one",
    files: changed(`${STYLES}/research.css`, "@layer research { .usage { color: red; } }\n"),
    expect: /research\.css: \.usage has a rule now/,
  },
  {
    name: "a global class in a part",
    files: { ...inOrder, "packages/features/words/src/words.css": ".words { gap: 4px; }\n" },
    expect: /words\.css: \.words is a global class outside the kit/,
  },
  {
    name: "a global name inside a module",
    files: changed("packages/shell/src/frame.module.css", ".own :global(.banner) { gap: 0; }\n"),
    expect: /:global\(\.banner\) names a class the kit does not carry/,
  },
];

// The clash with a utility needs the compiler of the utility framework, so it is planted where that is installed.
if (utilityCompiler()) {
  planted.push({
    name: "a name that is also a utility",
    files: {
      ...listed({ base: ["primary", "table"] }),
      [`${STYLES}/base.css`]: "@layer kit { .primary { color: var(--on-ink); } .table { width: 100%; } }\n",
    },
    expect: /\.table is also a class of the utility framework/,
  });
}

await runGuard({ name: "kit classes", check, planted });

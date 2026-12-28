#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// What keeps the packages of the web app apart:
//
//   1. A feature knows the contract, the kit and the runtime. It never knows another feature or the shell, and only
//      `apps/app/src/features.ts` names features.
//   2. The API is called through `packages/runtime/api-client`, which is made from the description of the API.
//   3. Every text a person reads stands in a catalogue: a file under `texts/`, or the `labels` of a feature.
//   4. A feature never reaches the component library, an icon library, the query library or the data functions of the
//      router: the kit and the runtime stand in front of them, so one of them can change without touching a feature.
//   5. Only the files of the storage list keep anything in the browser.
//   6. A package is imported only by what its `exports` name.
//   7. Inline styles stay within the budget of each package, and the budget only goes down: it is compared with the
//      budget where the branch left origin/develop.
//   8. The frame draws the row of pages above a page, from the tabs a feature declares. A feature draws none.
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { lineAt } from "./lib/code.mjs";
import { developBase, fileAt } from "./lib/develop.mjs";
import { filesOf } from "./lib/files.mjs";
import { repository, runGuard } from "./lib/guard.mjs";
import { readSource } from "./lib/web-source.mjs";

const SOURCES = /^(?:apps\/app\/src|packages\/(?:shell|(?:contract|features|kit|runtime)\/[^/]+)\/src)\/.*\.tsx?$/;
const TESTS = /\.(?:test|golden)\.tsx?$/;
const COMPOSITION = "apps/app/src/features.ts";
const FEATURE = /^packages\/features\/([^/]+)\//;
const PACKAGE = /^(?:apps\/app|packages\/(?:shell|(?:contract|features|kit|runtime)\/[^/]+))(?=\/)/;

// Parts of test builds. People never see them, so their texts need no catalogue.
const ONLY_IN_TESTS = [/^packages\/features\/fixture\//, /^apps\/app\/src\/gallery\//];
// The calls that no description covers yet. A line goes when the generated client takes its place.
const CALLS_BY_HAND = [
  "apps/app/src/gallery/people-calls.ts",
  "packages/contract/feature/src/shared-reader.ts",
  "packages/features/fixture/src/shared.tsx",
  "packages/features/fixture/src/sign-in.tsx",
  "packages/features/reports/src/shared-agency.tsx",
  "packages/features/submissions/src/shared-report.tsx",
  "packages/runtime/api-client/src/call.ts",
  "packages/runtime/api-client/src/operation.ts",
  "packages/runtime/api-client/src/projects.ts",
  "packages/runtime/web-client/src/boot.ts",
  "packages/runtime/web-client/src/session.ts",
  "packages/runtime/web-client/src/workspaces.ts",
];
const GENERATOR = "packages/runtime/api-generator/";

// What the browser keeps beyond the page, file by file, with what it keeps. A line whose file is gone is refused too.
const STORAGE_BY_FILE = {
  "packages/kit/tokens/src/theme.ts": "the theme the person chose, light or dark, in the local storage",
  "packages/runtime/start-request/src/index.ts": "the request kept from the start page, in the session storage",
  "packages/shell/src/workspace/kept.ts": "which groups of the menu a person folded, in the local storage",
  "packages/shell/src/workspace/launcher-placement.ts": "where the person put the App Launcher, in the local storage",
  "packages/runtime/web-client/src/kept-invitation.ts": "the token of an invitation while a person signs in, in the local storage",
  "packages/runtime/web-client/src/side-panel.ts": "where a person keeps the side panel, in cookies the server reads",
};
const STORAGE = /(?<![\w$.])(?:(?:window|globalThis|self)\.)?(?:localStorage|sessionStorage|indexedDB)\b|\bdocument\.cookie\b|(?<![\w$.])caches\.\w+|\bnavigator\.storage\b/g;

const ROW_OF_PAGES = /\bSectionPages\b/;

const KIT_LIBRARIES = [
  { pattern: /^@kobalte\//, what: "the component library" },
  { pattern: /^lucide(?:-|$)|(?:^|[/-])icons?(?:$|[/-])/, what: "an icon library" },
  { pattern: /^@tanstack\//, what: "the query library" },
];
const ROUTER = "@solidjs/router";
const ROUTER_DATA = new Set(
  "action cache createAsync createAsyncStore json query redirect reload revalidate useAction useSubmission useSubmissions".split(" "),
);

// Inline styles each package may have, by its folder; a package that is not named may have none. The file is committed
// and its numbers only go down: shell, kit and the features of spec 023 start at none.
const STYLE_BUDGET = "tools/inline-style-budget.json";
// A planted tree brings the budget it started from, when it has one.
const PLANTED_BUDGET_BEFORE = "budget-before.json";
const INLINE_STYLE = /(?<!\b(?:const|let|var)\s+)(?<=\s)style\s*=(?!=)|\.style\.\w/g;
const OWN_PACKAGE = /^(@ever-pinler\/[^/]+)(\/.+)?$/;

const READ_ATTRIBUTES = new Set(
  "aria-label aria-description aria-roledescription aria-valuetext title placeholder alt label description heading".split(
    " ",
  ),
);
const LETTER = /\p{L}/u;
/** A capital letter, then more words: a sentence, and neither a key nor the name of a class. */
const SENTENCE = /^\p{Lu}[\p{L}’'-]*[,.…]?\s+\S*[\p{L}…]/u;
const DEVELOPERS_READ = /(?:\bnew \w*Error|\bconsole\.\w+)(?=\()/g;
const CATALOGUE = /\/texts\/[a-z-]+\.ts$/;

// The client of the API document is made into its own folder, the clients of the other documents into folders named client.
const MADE_FOLDERS = ["/client/", "/api-client/src/generated/"];
const isMade = (path, text) =>
  /^\/\/ Made from /m.test(text.split("\n", 3).join("\n")) && MADE_FOLDERS.some((folder) => path.includes(folder));

/** What a file imports, with the place of each name. */
function importsOf({ strings, code }) {
  const isImport = ({ at }) => /(?:\bfrom|\bimport\s*\(?)\s*$/.test(code.slice(Math.max(0, at - 40), at));
  return strings.filter(isImport);
}

function importProblem(path, specifier) {
  const own = FEATURE.exec(path)?.[1];
  if (specifier.startsWith(".")) {
    const target = posix.normalize(posix.join(posix.dirname(path), specifier));
    const home = PACKAGE.exec(path)?.[0];
    if (target.startsWith(`${home}/`)) return null;
    return `${specifier} leaves the package; import it by the name of its package`;
  }
  const feature = /^@ever-pinler\/feature-([^/]+)/.exec(specifier)?.[1];
  if (feature && own) return feature === own ? null : `the feature ${own} imports the feature ${feature}`;
  if (feature && path !== COMPOSITION) return `${specifier}: only ${COMPOSITION} names features`;
  if (own && /^@ever-pinler\/shell(?:\/|$)/.test(specifier)) return `the feature ${own} imports the shell`;
  if (own) return libraryProblem(specifier);
  return null;
}

function libraryProblem(specifier) {
  const library = KIT_LIBRARIES.find(({ pattern }) => pattern.test(specifier));
  if (!library) return null;
  return `${specifier} is ${library.what}; a feature uses the kit and the runtime`;
}

/** Turns the keys of `exports` into patterns. A package without them gives its main entry only. */
function subpathsOf(exports) {
  const keys = exports !== null && typeof exports === "object" ? Object.keys(exports) : [];
  const subpaths = keys.filter((key) => key.startsWith("."));
  if (subpaths.length === 0) return [/^\.$/];
  const escape = (key) => key.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replaceAll("*", ".+");
  return subpaths.map((key) => new RegExp(`^${escape(key)}$`));
}

/** Every package of the web app by its name, with the subpaths it lets others import. */
function packagesOf(root, files) {
  const manifests = files.filter((path) => /^(?:apps|packages)\/(?:[^/]+\/)*package\.json$/.test(path));
  const packages = new Map();
  for (const path of manifests) {
    const { name, exports } = JSON.parse(readFileSync(join(root, path), "utf8"));
    if (name?.startsWith("@ever-pinler/")) packages.set(name, subpathsOf(exports));
  }
  return packages;
}

function exportProblem(specifier, packages) {
  const match = OWN_PACKAGE.exec(specifier);
  const subpaths = match && packages.get(match[1]);
  if (!subpaths) return null;
  const subpath = match[2] ? `.${match[2]}` : ".";
  if (subpaths.some((pattern) => pattern.test(subpath))) return null;
  return `${specifier} is not among the exports of ${match[1]}; import what the package exports`;
}

const NETWORK = /(?<![\w$.])(?:(?:window|globalThis|self)\.)?(?:fetch\s*\(|XMLHttpRequest\b|EventSource\b|WebSocket\b)|\bsendBeacon\s*\(/g;
const API_ADDRESS = /^\/?(?:api\/)?v1\/|^\/api\//;
const RAW_CALL = /\bimport\s*(?:type\s*)?\{([^}]*)\}\s*from\s*$/;

/** The names a line `import { a, b as c } from` brings, read in front of the place of its specifier. */
function importedNames(code, at) {
  const list = RAW_CALL.exec(code.slice(0, at))?.[1];
  if (!list) return [];
  return list.split(",").map((name) => name.trim().replace(/^type\s+/, "").split(/\s/)[0]).filter(Boolean);
}

function callProblems(source) {
  const { code, strings } = source;
  const problems = [...code.matchAll(NETWORK)].map((match) => ({
    at: match.index,
    what: `${match[0].replace(/\s*\($/, "")} goes to the network by hand; use the API client`,
  }));
  for (const { value, at } of strings) {
    if (API_ADDRESS.test(value)) problems.push({ at, what: `the address ${value} is written by hand; use the API client` });
    if (value !== "@ever-pinler/runtime-api-client") continue;
    const used = importedNames(code, at).filter((name) => name === "call" || name === "callApi");
    for (const name of used) problems.push({ at, what: `${name} calls the API by hand; use the function of the operation` });
  }
  return problems;
}

/** Whether a string goes into an error or to the log of the browser: its code in front opens one and has not closed it. */
function isForDevelopers({ before }) {
  const start = [...before.matchAll(DEVELOPERS_READ)].at(-1);
  if (!start) return false;
  let depth = 0;
  for (const sign of before.slice(start.index + start[0].length)) {
    if (sign === "(") depth += 1;
    if (sign === ")") depth -= 1;
    if (depth === 0) return false;
  }
  return true;
}

/** Where the `labels` of a feature stand: its own small catalogue. */
function labelRanges({ code }) {
  const ranges = [];
  if (!/\bdefineFeature\s*\(/.test(code)) return ranges;
  for (const match of code.matchAll(/\blabels\s*(?::|=)\s*\{/g)) {
    let depth = 1;
    let at = match.index + match[0].length;
    while (at < code.length && depth > 0) {
      if (code[at] === "{") depth += 1;
      if (code[at] === "}") depth -= 1;
      at += 1;
    }
    ranges.push([match.index, at]);
  }
  return ranges;
}

const STANDS_ALONE = /(?:[?:{(]|&&|\|\||\?\?)$/;
/** Whether a string inside `{…}` of markup is what the page shows, as in `{open() ? 'Close' : 'Open'}`. */
function isShown({ place, before }) {
  if (!place || place.depth > 0) return false;
  const isRead = place.kind === "child" || READ_ATTRIBUTES.has(place.name);
  return isRead && STANDS_ALONE.test(before);
}

function textProblems(source) {
  const ranges = labelRanges(source);
  const isLabel = ({ at }) => ranges.some(([start, end]) => at >= start && at < end);
  const isText = (entry) => {
    if (isForDevelopers(entry) || isLabel(entry)) return false;
    return SENTENCE.test(entry.value) || (isShown(entry) && LETTER.test(entry.value));
  };
  const isRead = ({ name, value }) => LETTER.test(value) && (READ_ATTRIBUTES.has(name) || SENTENCE.test(value));
  const found = [
    ...source.texts.filter(({ value }) => LETTER.test(value.replace(/&\w+;/g, ""))),
    ...source.attributes.filter(isRead),
    ...source.strings.filter(isText),
  ];
  return found.map(({ value, at }) => ({ at, what: `the text "${value.slice(0, 60)}" stands in no catalogue` }));
}

function routerDataProblems(source) {
  const fromRouter = importsOf(source).filter(({ value }) => value === ROUTER);
  return fromRouter.flatMap(({ at }) => {
    const names = importedNames(source.code, at).filter((name) => ROUTER_DATA.has(name));
    return names.map((name) => ({ at, what: `${name} of the router reads or writes data; use @ever-pinler/runtime-data` }));
  });
}

function storageProblems({ code }) {
  return [...code.matchAll(STORAGE)].map((match) => ({
    at: match.index,
    what: `${match[0]} keeps data in the browser; only the files of the storage list may`,
  }));
}

/** The frame draws the row of pages, so a feature that takes it from the kit draws a second one. */
function rowProblems({ code }, feature) {
  const at = code.search(ROW_OF_PAGES);
  if (at < 0) return [];
  return [{ at, what: `the feature ${feature} draws a row of its own pages; declare them as tabs, and the frame draws it` }];
}

/** Where a file has its problems, and the places of its inline styles. */
function inspect(path, text, packages) {
  const source = readSource(text, path.endsWith(".tsx"));
  const problems = importsOf(source).flatMap(({ value, at }) => {
    const what = importProblem(path, value) ?? exportProblem(value, packages);
    return what ? [{ at, what }] : [];
  });
  const isNetwork = CALLS_BY_HAND.includes(path) || isMade(path, text);
  if (!isNetwork) problems.push(...callProblems(source));
  const hasTexts = CATALOGUE.test(path) || ONLY_IN_TESTS.some((folder) => folder.test(path));
  if (!hasTexts) problems.push(...textProblems(source));
  const feature = FEATURE.exec(path)?.[1];
  if (feature) problems.push(...routerDataProblems(source), ...rowProblems(source, feature));
  if (!Object.hasOwn(STORAGE_BY_FILE, path)) problems.push(...storageProblems(source));
  const where = (at) => `${path}:${lineAt(text, at)}`;
  return {
    problems: problems.sort((a, b) => a.at - b.at).map(({ at, what }) => `${where(at)}: ${what}`),
    styles: [...source.code.matchAll(INLINE_STYLE)].map((match) => where(match.index)),
  };
}

function readBudget(root) {
  const path = join(root, STYLE_BUDGET);
  if (!existsSync(path)) return {};
  return JSON.parse(readFileSync(path, "utf8"));
}

/**
 * The budget where this branch left `develop`, so that raising a number is seen. Null when the checkout holds no commit
 * of `develop`, as the checkout of the package checks on the runner, which has only the checked commit; the guards of
 * the Rust checks get `origin/develop` and compare there.
 */
function budgetBefore(root) {
  if (root !== repository) {
    const planted = join(root, PLANTED_BUDGET_BEFORE);
    return existsSync(planted) ? JSON.parse(readFileSync(planted, "utf8")) : null;
  }
  const base = developBase(root);
  if (!base) return null;
  const before = fileAt(root, base, STYLE_BUDGET);
  return before === null ? {} : JSON.parse(before);
}

function raisedBudgets(budget, before) {
  if (!before) return [];
  return Object.entries(budget)
    .filter(([folder, allowed]) => allowed > (before[folder] ?? 0))
    .map(([folder, allowed]) => `the budget of ${folder} went up from ${before[folder] ?? 0} to ${allowed}; use a class of the kit`);
}

/** Each package against its budget: more styles than it may have is refused, and so is a budget that can go down. */
function budgetProblems(root, stylesByPackage, before) {
  const budget = readBudget(root);
  const packages = new Set([...Object.keys(budget), ...stylesByPackage.keys()]);
  const raised = raisedBudgets(budget, before);
  return raised.concat([...packages].flatMap((folder) => {
    const places = stylesByPackage.get(folder) ?? [];
    const allowed = budget[folder] ?? 0;
    if (places.length > allowed) {
      return [`${folder} has ${places.length} inline styles and may have ${allowed} (${places.join(", ")}); use a class of the kit`];
    }
    if (places.length === allowed) return [];
    return [`${folder} has ${places.length} inline styles; lower its budget in ${STYLE_BUDGET} to ${places.length}`];
  }));
}

/** The manifest of a feature asks for no other feature and not for the shell. */
function manifestProblems(root, path) {
  const { dependencies = {}, peerDependencies = {} } = JSON.parse(readFileSync(join(root, path), "utf8"));
  const names = Object.keys({ ...dependencies, ...peerDependencies });
  return names.flatMap((name) => {
    const what = importProblem(`${dirname(path)}/src/index.ts`, name);
    return what ? [`${path}: ${what}`] : [];
  });
}

function check(root) {
  const files = filesOf(root);
  const sources = files.filter((path) => SOURCES.test(path) && !TESTS.test(path) && !path.startsWith(GENERATOR));
  const manifests = files.filter((path) => /^packages\/features\/[^/]+\/package\.json$/.test(path));
  const packages = packagesOf(root, files);
  const problems = [];
  const stylesByPackage = new Map();
  for (const path of sources) {
    const found = inspect(path, readFileSync(join(root, path), "utf8"), packages);
    problems.push(...found.problems);
    const folder = PACKAGE.exec(path)[0];
    stylesByPackage.set(folder, [...(stylesByPackage.get(folder) ?? []), ...found.styles]);
  }
  const isWholeApp = existsSync(join(root, COMPOSITION));
  problems.push(...manifests.flatMap((path) => manifestProblems(root, path)));
  const before = budgetBefore(root);
  problems.push(...budgetProblems(root, stylesByPackage, before));
  if (isWholeApp) {
    const gone = CALLS_BY_HAND.filter((path) => !files.includes(path));
    problems.push(...gone.map((path) => `${path} is gone; take its line out of the calls by hand`));
    const goneStorage = Object.keys(STORAGE_BY_FILE).filter((path) => !files.includes(path));
    problems.push(...goneStorage.map((path) => `${path} is gone; take its line out of the storage list`));
  }
  const kept = `${sources.length} files of the web app keep to their place`;
  const isWithoutDevelop = root === repository && before === null;
  // Said aloud, so a run that cannot see a raised budget never passes for one that looked.
  const summary = isWithoutDevelop ? `${kept}; no commit of develop here, so a raised style budget is not seen` : kept;
  return { problems, summary };
}

const words = (code, path = "packages/features/words/src/words.tsx") => ({ [path]: code });
const manifest = (dependencies) => ({ "packages/features/words/package.json": JSON.stringify({ dependencies }) });
const CATALOGUE_LINE = /stands in no catalogue/;
const KIT = "import { Dialog } from '@kobalte/core/dialog';\nimport { QueryClient } from '@tanstack/query-core';\n";
const KIT_EXPORTS = { ".": "./src/index.ts", "./styles.css": "./src/styles/index.css" };
const kitManifest = (exports) => ({ "packages/kit/ui/package.json": JSON.stringify({ name: "@ever-pinler/kit-ui", exports }) });
const DEEP = "import { Icon } from '@ever-pinler/kit-ui/src/icon.tsx';\n";
const budget = (numbers) => ({ [STYLE_BUDGET]: JSON.stringify(numbers) });

const ROW = "import { SectionPages } from '@ever-pinler/kit-ui';\nexport const Row = () => <SectionPages pages={pages()} />;\n";
const TABS = "export const words = defineFeature({ navigation: [{ area: 'answers', tab: 'prompts', section, path: '/prompts' }] });\n";

const inOrder = `
import { defineFeature } from '@ever-pinler/contract-feature';
import { listWords } from '@ever-pinler/runtime-api-client';
import { useLocation, type RouteDefinition } from '@solidjs/router';
import type { Project } from './project.ts';
// fetch('/v1/words') and "A sentence in a comment." are no mistakes.
const pattern = /it's "quoted" <b>/;
const first = createSignal<string | null>(null);
const isSmall = (count: number, most: number) => count < most && most > 3;
const style = 'wide';
function read(id: string) {
  if (!id) throw new Error('The word needs an id.');
  throw new TypeError(\`The word \${id ? \`"\${id}"\` : 'None at all'} is missing.\`);
}
export const words = defineFeature({ id: 'words', labels: { en: { words: 'Your own words' } } });
export function Words(props: { state: 'New' | 'Old'; refetch: () => void }) {
  return (
    <section class="panel Wide panel" aria-label={text('words')}>
      {/* A comment about the words. */}
      <Show when={props.state === 'New'} fallback={<Empty<Project> kind="words" />}>
        {(word) => <b title={text('title', { name: 'Old' })}>{word().name} · &nbsp;{isSmall(1, 2) && '/'}</b>}
      </Show>
      <button type="button" onClick={() => props.refetch()}>{text('again')}</button>
    </section>
  );
}
`;

const planted = [
  { name: "a feature in order", files: { ...words(inOrder), ...manifest({ "@ever-pinler/kit-ui": "workspace:*" }) } },
  {
    name: "a catalogue and a test",
    files: {
      ...words("export default { hello: 'Good morning to you.' };\n", "packages/features/words/src/texts/en.ts"),
      ...words("test('Reads a word.', () => fetch('/v1/words'));\n", "packages/features/words/src/words.test.ts"),
    },
  },
  {
    name: "the client made from the API document",
    files: words(
      "// SPDX-License-Identifier: Apache-2.0\n// Made from contracts/openapi/pinler-api.v1.json.\nexport const listWords = operation('GET', '/v1/words');\n",
      "packages/runtime/api-client/src/generated/calls.ts",
    ),
  },
  {
    name: "another feature",
    files: words("import { runs } from '@ever-pinler/feature-runs';\n"),
    expect: /words\.tsx:1: the feature words imports the feature runs/,
  },
  {
    name: "another feature, when it is needed",
    files: words("const runs = () => import('@ever-pinler/feature-runs/list');\n"),
    expect: /imports the feature runs/,
  },
  {
    name: "another feature by its folder",
    files: words("export { runs } from '../../runs/src/index.ts';\n"),
    expect: /leaves the package/,
  },
  {
    name: "another feature in the manifest",
    files: manifest({ "@ever-pinler/feature-runs": "workspace:*" }),
    expect: /package\.json: the feature words imports the feature runs/,
  },
  {
    name: "the shell in a feature",
    files: words("import { startApp } from '@ever-pinler/shell';\n"),
    expect: /imports the shell/,
  },
  {
    name: "a feature in the shell",
    files: words("import { words } from '@ever-pinler/feature-words';\n", "packages/shell/src/app.tsx"),
    expect: /only apps\/app\/src\/features\.ts names features/,
  },
  { name: "fetch", files: words("\nconst words = await fetch(address);\n"), expect: /words\.tsx:2: fetch goes to the/ },
  { name: "fetch of the window", files: words("window.fetch(address);\n"), expect: /by hand; use the API client/ },
  { name: "a stream", files: words("new EventSource(address);\n"), expect: /EventSource goes to the network/ },
  { name: "an address", files: words("load(`/v1/words/${id}`);\n"), expect: /the address \/v1\/words\/… is written/ },
  { name: "an address of the app", files: words("load('/api/session');\n"), expect: /\/api\/session is written/ },
  {
    name: "the call behind the client",
    files: words("import {\n  type Project,\n  callApi,\n} from '@ever-pinler/runtime-api-client';\n"),
    expect: /callApi calls the API by hand/,
  },
  { name: "a text", files: words("const a = <p>Nothing yet</p>;\n"), expect: /the text "Nothing yet" stands/ },
  { name: "a text between values", files: words("const a = <p>{count()} words</p>;\n"), expect: /the text "words"/ },
  { name: "a text after a pattern", files: words("const a = b.match(/'/);\nconst c = <p>late</p>;\n"), expect: /:2: the text "late"/ },
  { name: "a text deep inside", files: words("const a = <p>{b && <i>{c.map((d) => <b>deep</b>)}</i>}</p>;\n"), expect: /"deep"/ },
  { name: "a name for screen readers", files: words('const a = <nav aria-label="Words" />;\n'), expect: CATALOGUE_LINE },
  { name: "a title given to a part", files: words('const a = <Dialog title="Delete" />;\n'), expect: CATALOGUE_LINE },
  { name: "a choice of words", files: words("const a = <b>{open() ? 'Close' : text('open')}</b>;\n"), expect: /"Close"/ },
  { name: "a choice in an attribute", files: words("const a = <b title={open() ? 'x' : 'Open'} />;\n"), expect: /"Open"/ },
  { name: "a sentence in code", files: words("setNotice('Saved the word.');\n"), expect: /"Saved the word\."/ },
  { name: "a sentence with a value", files: words("setNotice(`Saved ${name} again`);\n"), expect: /"Saved … again"/ },
  { name: "a sentence in a plain file", files: words("export const a = 'Not found here';\n", "packages/shell/src/a.ts"), expect: CATALOGUE_LINE },
  {
    name: "a call that is generated by now",
    files: words("export const features = [];\n", "apps/app/src/features.ts"),
    expect: /projects\.ts is gone; take its line out/,
  },
  {
    name: "a file of the storage list that is gone",
    files: words("export const features = [];\n", "apps/app/src/features.ts"),
    expect: /start-request\/src\/index\.ts is gone; take its line out of the storage list/,
  },
  { name: "the component library", files: words("import { Dialog } from '@kobalte/core/dialog';\n"), expect: /is the component library/ },
  { name: "an icon library", files: words("import { Bell } from 'lucide-solid';\n"), expect: /lucide-solid is an icon library/ },
  { name: "the query library", files: words("import { QueryClient } from '@tanstack/query-core';\n"), expect: /is the query library/ },
  {
    name: "the query library in the manifest",
    files: manifest({ "@tanstack/query-core": "5.108.7" }),
    expect: /package\.json: @tanstack\/query-core is the query library/,
  },
  { name: "the libraries in the kit and the runtime", files: { ...words(KIT, "packages/kit/ui/src/dialog.tsx"), ...words(KIT, "packages/runtime/data/src/query.ts") } },
  {
    name: "a data function of the router",
    files: words("import {\n  useNavigate,\n  createAsync as read,\n} from '@solidjs/router';\n"),
    expect: /words\.tsx:4: createAsync of the router reads or writes data/,
  },
  { name: "the session storage", files: words("sessionStorage.setItem(key, value);\n"), expect: /sessionStorage keeps data in the browser/ },
  { name: "the storage of the window", files: words("window.localStorage.clear();\n"), expect: /localStorage keeps data/ },
  { name: "a cookie", files: words("const all = document.cookie;\n", "packages/shell/src/a.ts"), expect: /document\.cookie keeps data/ },
  { name: "the storage of the start request", files: words("sessionStorage.removeItem(key);\n", "packages/runtime/start-request/src/index.ts") },
  { name: "a row of its own pages", files: words(ROW), expect: /words\.tsx:1: the feature words draws a row of its own pages; declare/ },
  { name: "tabs for the frame", files: words(TABS, "packages/features/words/src/index.ts") },
  { name: "a row in the shell", files: words(ROW, "packages/shell/src/pages/settings.tsx") },
  { name: "a path inside a package", files: { ...kitManifest(KIT_EXPORTS), ...words(DEEP) }, expect: /kit-ui\/src\/icon\.tsx is not among the exports of @ever-pinler\/kit-ui/ },
  { name: "the exports of a package", files: { ...kitManifest(KIT_EXPORTS), ...words("import '@ever-pinler/kit-ui/styles.css';\nimport { Icon } from '@ever-pinler/kit-ui';\n") } },
  { name: "a pattern among the exports", files: { ...kitManifest({ ".": "./src/index.ts", "./*": "./src/*.ts" }), ...words(DEEP) } },
  { name: "a package without exports", files: { ...kitManifest(undefined), ...words(DEEP) }, expect: /not among the exports/ },
  { name: "an inline style", files: words("const a = <p style={{ width: '1px' }} />;\n"), expect: /packages\/features\/words has 1 inline styles and may have 0 \(packages\/features\/words\/src\/words\.tsx:1\)/ },
  { name: "a style set from code", files: words("element.style.width = width;\n"), expect: /has 1 inline styles and may have 0/ },
  { name: "a style within its budget", files: { ...budget({ "packages/features/words": 1 }), ...words("const a = <p style={width()} />;\n") } },
  {
    name: "a budget that can go down",
    files: { ...budget({ "packages/features/words": 2 }), ...words("const a = <p style={width()} />;\n") },
    expect: /words has 1 inline styles; lower its budget in tools\/inline-style-budget\.json to 1/,
  },
  {
    name: "a budget raised with the styles it allows",
    files: {
      ...budget({ "packages/features/words": 2 }),
      [PLANTED_BUDGET_BEFORE]: JSON.stringify({ "packages/features/words": 1 }),
      ...words("const a = <p style={width()} />;\nconst b = <p style={height()} />;\n"),
    },
    expect: /the budget of packages\/features\/words went up from 1 to 2/,
  },
  {
    name: "a budget kept as it was",
    files: {
      ...budget({ "packages/features/words": 1 }),
      [PLANTED_BUDGET_BEFORE]: JSON.stringify({ "packages/features/words": 1 }),
      ...words("const a = <p style={width()} />;\n"),
    },
  },
];

await runGuard({ name: "web boundaries", check, planted });

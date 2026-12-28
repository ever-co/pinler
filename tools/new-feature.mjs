#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Makes a new feature of the web app: its folder under `packages/features`, and its line in the list of `apps/app`.
//
//   node tools/new-feature.mjs <name> [--needs <module>,<module>]   then: pnpm install
//
// The feature needs the module of its own name unless `--needs` names others; `--needs ""` names none. It brings one
// page inside the frame at `/<name>`, its texts in a catalogue, and a test that it fits the contract. Nothing else in
// the app changes: `check-dummy-feature.mjs` proves that a feature made here passes every check.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { pathToFileURL } from "node:url";
import { repository } from "./lib/guard.mjs";

const NAME = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
const LIST = "apps/app/src/features.ts";
const APP_MANIFEST = "apps/app/package.json";
// The new feature uses what New project uses, in the same versions, so both move together.
const MODEL = "packages/features/projects/package.json";
const DEPENDENCIES = [
  "@ever-pinler/contract-feature",
  "@ever-pinler/kit-ui",
  "@ever-pinler/runtime-api-client",
  "@ever-pinler/runtime-data",
  "@ever-pinler/runtime-strings",
  "@solidjs/web",
  "solid-js",
];
// `vite` gives the types that `tsconfig.web.json` loads for every web package.
const DEV_DEPENDENCIES = ["typescript", "vite", "vitest"];
const HEADER = "// SPDX-License-Identifier: Apache-2.0\n";

const camelOf = (name) => name.replace(/-([a-z0-9])/g, (_dash, letter) => letter.toUpperCase());
const titleOf = (name) => name.charAt(0).toUpperCase() + name.slice(1).replaceAll("-", " ");
const readJson = (root, path) => JSON.parse(readFileSync(join(root, path), "utf8"));
const asJson = (value) => `${JSON.stringify(value, null, 2)}\n`;

function versionsOf(root, names, group) {
  const model = readJson(root, MODEL)[group] ?? {};
  const entries = names.map((name) => {
    if (!model[name]) throw new Error(`${MODEL} has no ${name} among its ${group}; name another model here.`);
    return [name, model[name]];
  });
  return Object.fromEntries(entries);
}

function manifestOf(root, name) {
  return asJson({
    name: `@ever-pinler/feature-${name}`,
    version: "0.1.0",
    private: true,
    license: "Apache-2.0",
    type: "module",
    exports: { ".": "./src/index.ts" },
    scripts: { "type-check": "tsc --noEmit" },
    dependencies: versionsOf(root, DEPENDENCIES, "dependencies"),
    devDependencies: versionsOf(root, DEV_DEPENDENCIES, "devDependencies"),
  });
}

function indexOf(name, needs) {
  const camel = camelOf(name);
  const modules = needs.map((module) => `'${module}'`).join(", ");
  return `${HEADER}import { defineFeature } from '@ever-pinler/contract-feature';
import { ${camel}Texts } from './texts/texts.ts';

export const ${camel}Feature = defineFeature({
  id: '${name}',
  needs: [${modules}],
  labels: { en: { title: '${titleOf(name)}' } },
  texts: [${camel}Texts],
  routes: [
    {
      frame: 'workspace',
      path: '/${name}',
      title: 'title',
      access: 'member',
      project: 'none',
      screen: () => import('./page.tsx'),
    },
  ],
});
`;
}

/** The files of a new feature, by their path from the root. */
export function filesOf(root, name, needs) {
  const camel = camelOf(name);
  const folder = `packages/features/${name}`;
  return {
    [`${folder}/package.json`]: manifestOf(root, name),
    [`${folder}/tsconfig.json`]: asJson({ extends: "../../../tsconfig.web.json", include: ["src"] }),
    [`${folder}/src/index.ts`]: indexOf(name, needs),
    [`${folder}/src/texts/en.ts`]: `${HEADER}export default {\n  empty: 'Nothing here yet.',\n} as const;\n`,
    [`${folder}/src/texts/texts.ts`]: `${HEADER}import { defineTexts } from '@ever-pinler/runtime-strings';

export const ${camel}Texts = defineTexts('${name}', { en: () => import('./en.ts') });
export const { text } = ${camel}Texts;
`,
    [`${folder}/src/page.tsx`]: `${HEADER}import { Empty } from '@ever-pinler/kit-ui';
import { text } from './texts/texts.ts';

export default function Page() {
  return <Empty title={text('empty')} />;
}
`,
    [`${folder}/src/index.test.ts`]: `${HEADER}import { compose } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { ${camel}Feature } from './index.ts';

test('the feature fits the contract on its own', () => {
  expect(compose([${camel}Feature]).features).toEqual([${camel}Feature]);
});
`,
  };
}

const FEATURE_IMPORTS = /(?:^import .* from '@ever-pinler\/feature-[^']+';\r?\n)+/m;
const FEATURES = /(export const features: readonly Feature\[\] = \[)([^\]]*)(\];)/;
const sortedLines = (lines) => [...new Set(lines)].sort((one, other) => one.localeCompare(other));

/**
 * The list of `apps/app` with the new feature. Imports and entries stand one per line in sorted order, so that two lanes
 * adding a feature each touch different lines.
 */
export function listWith(list, name) {
  const camel = camelOf(name);
  const lineEnd = list.includes("\r\n") ? "\r\n" : "\n";
  const imports = FEATURE_IMPORTS.exec(list);
  if (!imports) throw new Error(`${LIST} imports no feature; add the first one by hand.`);
  if (!FEATURES.test(list)) throw new Error(`${LIST} has no line "export const features: readonly Feature[] = [...]".`);
  const entry = `${camel}Feature`;
  const entries = FEATURES.exec(list)[2].split(",").map((part) => part.trim()).filter(Boolean);
  if (entries.includes(entry)) throw new Error(`${LIST} names ${entry} already.`);
  const importLines = imports[0].split(/\r?\n/).filter(Boolean);
  const added = `import { ${entry} } from '@ever-pinler/feature-${name}';`;
  const allImports = sortedLines([...importLines, added]).map((line) => `${line}${lineEnd}`).join("");
  const allEntries = sortedLines([...entries, entry]).map((one) => `  ${one},${lineEnd}`).join("");
  return list
    .replace(FEATURE_IMPORTS, () => allImports)
    .replace(FEATURES, (_line, start, _names, close) => `${start}${lineEnd}${allEntries}${close}`);
}

function manifestWith(manifest, name) {
  const dependencies = { ...manifest.dependencies, [`@ever-pinler/feature-${name}`]: "workspace:*" };
  const sorted = Object.fromEntries(Object.entries(dependencies).sort(([one], [other]) => one.localeCompare(other)));
  return asJson({ ...manifest, dependencies: sorted });
}

/** Writes the feature and its line in the app. Answers the paths it wrote or changed. */
export function scaffold(root, name, needs = [name]) {
  if (!NAME.test(name)) throw new Error(`"${name}" is no name for a feature: small letters, digits and single dashes.`);
  const folder = join(root, "packages/features", name);
  if (existsSync(folder)) throw new Error(`packages/features/${name} is there already.`);
  // Everything is made before anything is written, so a refusal leaves no half-made feature.
  const files = {
    ...filesOf(root, name, needs),
    [LIST]: listWith(readFileSync(join(root, LIST), "utf8"), name),
    [APP_MANIFEST]: manifestWith(readJson(root, APP_MANIFEST), name),
  };
  for (const [path, content] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), content);
  }
  return Object.keys(files);
}

function readArguments(argv) {
  const [name, option, value] = argv;
  if (!name || name.startsWith("-")) throw new Error("Name the feature: node tools/new-feature.mjs <name> [--needs <module>,<module>]");
  if (option === undefined) return { name, needs: [name] };
  if (option !== "--needs" || value === undefined) throw new Error(`Unknown option ${option}; only --needs <module>,<module> is known.`);
  return { name, needs: value.split(",").filter(Boolean) };
}

const isProgram = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isProgram) {
  try {
    const { name, needs } = readArguments(process.argv.slice(2));
    const written = scaffold(repository, name, needs);
    for (const path of written) console.log(`wrote ${path}`);
    console.log("Next: pnpm install, then node tools/guards.mjs and the tests of the feature.");
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}

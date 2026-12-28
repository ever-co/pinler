// SPDX-License-Identifier: Apache-2.0
// The browser tests of the old app that wait for a part of the new one. Each says so in a line of its own:
//   // Waits for spec 029.
// Whoever builds the part takes the line away, and the test runs from then on.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const folder = 'apps/app/e2e';
const isTest = /\.spec\.(ts|mjs)$/;
const mark = /^\/\/ Waits for spec (\d{3})\.$/m;

/** The spec a test waits for, or null when it runs. */
export const waitsFor = (source) => mark.exec(source)?.[1] ?? null;

/** Every waiting file, with its path in the repository and the spec it waits for. */
export function waitingTests(root) {
  if (!existsSync(join(root, folder))) return [];
  const all = readdirSync(join(root, folder), { recursive: true, encoding: 'utf8' });
  const tests = all.map((path) => folder + '/' + path.replaceAll('\\', '/')).filter((path) => isTest.test(path)).sort();
  const marked = tests.map((file) => ({ file, spec: waitsFor(readFileSync(join(root, file), 'utf8')) }));
  return marked.filter(({ spec }) => spec !== null);
}

// SPDX-License-Identifier: Apache-2.0
import { fileURLToPath } from 'node:url';
import { build } from 'vite';
import { expect, test, vi } from 'vitest';

const app = fileURLToPath(new URL('../..', import.meta.url));
// Every page of the kit carries this attribute, so its markup is found in any file that holds one.
const marker = 'data-kit-gallery';

interface Page {
  path: string;
}

/** The files a build of the app writes, kept in memory: name and text. */
async function builtFiles(mode: string): Promise<Map<string, string>> {
  // The test runner says `test` here, and a build for anything but `production` counts as a developer build.
  vi.stubEnv('NODE_ENV', 'production');
  let result: Awaited<ReturnType<typeof build>>;
  try {
    result = await build({ root: app, mode, logLevel: 'silent', build: { write: false } });
  } finally {
    vi.unstubAllEnvs();
  }
  const outputs = Array.isArray(result) ? result : [result];
  const files = new Map<string, string>();
  for (const output of outputs) {
    if (!('output' in output)) throw new Error('The build watches instead of writing files.');
    for (const file of output.output) {
      const text = file.type === 'chunk' ? file.code : String(file.source);
      files.set(file.fileName, text);
    }
  }
  return files;
}

const builds = new Map<string, Promise<Map<string, string>>>();

/** Each build once, for all the tests that read it. */
function buildOf(mode: string): Promise<Map<string, string>> {
  let files = builds.get(mode);
  if (!files) {
    files = builtFiles(mode);
    builds.set(mode, files);
  }
  return files;
}

function kitPages(files: Map<string, string>): string[] {
  const list = JSON.parse(files.get('pages.json') ?? '{"pages":[]}') as { pages: Page[] };
  return list.pages.map((page) => page.path).filter((path) => path === '/kit' || path.startsWith('/kit/'));
}

function filesWithKit(files: Map<string, string>): string[] {
  return [...files].filter(([, text]) => text.includes(marker)).map(([name]) => name);
}

test('a test build carries the kit, so the search below finds it', { timeout: 600_000 }, async () => {
  const files = await buildOf('fixture');
  expect(kitPages(files)).toContain('/kit/frame');
  expect(filesWithKit(files).length).toBeGreaterThan(0);
  // The report page is drawn in a frame of its own, so it carries the mark itself.
  const reportFiles = [...files].filter(([, text]) => text.includes('Green Bikes results report'));
  expect(reportFiles.length).toBeGreaterThan(0);
  for (const [name] of reportFiles) expect(filesWithKit(files), name).toContain(name);
});

test('a release build carries no page of the kit', { timeout: 600_000 }, async () => {
  const files = await buildOf('production');
  expect(files.has('pages.json')).toBe(true);
  expect(kitPages(files)).toEqual([]);
  expect(filesWithKit(files)).toEqual([]);
});

// Charts and tables draw figures of their own. An icon is the drawing whose box is 24 by 24.
test('a release build draws its icons with the one drawing of the kit, and ships no picture file', { timeout: 600_000 }, async () => {
  const files = await buildOf('production');
  const drawings: string[] = [];
  for (const [name, text] of files) {
    for (const found of text.matchAll(/<svg[^>]*viewBox=\\?"?0 0 24 24/g)) drawings.push(`${name} at ${found.index}`);
  }
  expect(drawings).toHaveLength(1);
  const pictures = [...files.keys()].filter((name) => name.endsWith('.svg'));
  expect(pictures).toEqual([]);
});

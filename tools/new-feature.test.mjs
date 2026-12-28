// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { repository } from './lib/guard.mjs';
import { filesOf, listWith, scaffold } from './new-feature.mjs';

const readJson = (path) => JSON.parse(readFileSync(join(repository, path), 'utf8'));
const LIST = 'apps/app/src/features.ts';

const listOf = (entries, lineEnd = '\r\n') =>
  [
    '// SPDX-License-Identifier: Apache-2.0',
    "import type { Feature } from '@ever-pinler/contract-feature';",
    "import { projectsFeature } from '@ever-pinler/feature-projects';",
    "import { platformFeature } from '@ever-pinler/feature-platform';",
    '',
    `export const features: readonly Feature[] = [${entries}];`,
    '',
  ].join(lineEnd);

/** A tree with what the scaffold reads: the list and the manifest of the app, and the manifest it copies versions from. */
function treeWith(t, list) {
  const root = mkdtempSync(join(tmpdir(), 'pinler-feature-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const files = {
    [LIST]: list,
    'apps/app/package.json': readFileSync(join(repository, 'apps/app/package.json'), 'utf8'),
    'packages/features/projects/package.json': readFileSync(join(repository, 'packages/features/projects/package.json'), 'utf8'),
  };
  for (const [path, content] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), content);
  }
  return root;
}

test('a new feature brings the packages whose types the shared settings load', () => {
  const manifest = JSON.parse(filesOf(repository, 'probe', ['probe'])['packages/features/probe/package.json']);
  const { types } = readJson('tsconfig.web.json').compilerOptions;
  const loaded = types.map((type) => type.split('/')[0]);
  for (const name of loaded) assert.ok(manifest.devDependencies[name], `the scaffold leaves out ${name}`);
});

test('a new feature takes lines of its own in the list, in sorted order', () => {
  const list = listWith(listOf('projectsFeature, platformFeature'), 'alerts');
  const lines = list.split('\r\n');
  assert.deepEqual(lines.filter((line) => line.includes('@ever-pinler/feature-')), [
    "import { alertsFeature } from '@ever-pinler/feature-alerts';",
    "import { platformFeature } from '@ever-pinler/feature-platform';",
    "import { projectsFeature } from '@ever-pinler/feature-projects';",
  ]);
  assert.ok(list.includes('= [\r\n  alertsFeature,\r\n  platformFeature,\r\n  projectsFeature,\r\n];'));
});

test('a list wrapped by hand with a trailing comma gets no empty slot', () => {
  const list = listWith(listOf('\n  projectsFeature,\n  platformFeature,\n', '\n'), 'alerts');
  assert.ok(!list.includes(',,'));
  assert.ok(list.includes('= [\n  alertsFeature,\n  platformFeature,\n  projectsFeature,\n];'));
});

test('a feature the list names already is refused', () => {
  assert.throws(() => listWith(listOf('projectsFeature'), 'projects'), /names projectsFeature already/);
});

test('a list the scaffold cannot read leaves no half-made feature', (t) => {
  const root = treeWith(t, "// SPDX-License-Identifier: Apache-2.0\nexport const features = [];\n");
  assert.throws(() => scaffold(root, 'alerts'), /imports no feature/);
  assert.equal(existsSync(join(root, 'packages/features/alerts')), false);
});

test('a new feature gets its folder, its line in the list and its package in the app', (t) => {
  const root = treeWith(t, listOf('projectsFeature, platformFeature'));
  const written = scaffold(root, 'alerts');
  assert.ok(written.includes('packages/features/alerts/src/index.ts'));
  assert.ok(written.includes('packages/features/alerts/src/texts/en.ts'));
  const index = readFileSync(join(root, 'packages/features/alerts/src/index.ts'), 'utf8');
  assert.ok(index.includes("needs: ['alerts'],"));
  assert.ok(readFileSync(join(root, LIST), 'utf8').includes('  alertsFeature,\r\n'));
  const app = JSON.parse(readFileSync(join(root, 'apps/app/package.json'), 'utf8'));
  assert.equal(app.dependencies['@ever-pinler/feature-alerts'], 'workspace:*');
  const names = Object.keys(app.dependencies);
  assert.deepEqual(names, [...names].sort((one, other) => one.localeCompare(other)));
});

test('a feature that needs other modules names them, and a folder that is there is refused', (t) => {
  const root = treeWith(t, listOf('projectsFeature'));
  scaffold(root, 'run-notes', ['runs', 'schedules']);
  const index = readFileSync(join(root, 'packages/features/run-notes/src/index.ts'), 'utf8');
  assert.ok(index.includes('export const runNotesFeature = defineFeature({'));
  assert.ok(index.includes("needs: ['runs', 'schedules'],"));
  assert.throws(() => scaffold(root, 'run-notes'), /is there already/);
  assert.throws(() => scaffold(root, 'Run_Notes'), /is no name for a feature/);
});

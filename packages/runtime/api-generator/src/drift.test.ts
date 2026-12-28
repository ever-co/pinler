// SPDX-License-Identifier: Apache-2.0
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterEach, beforeEach, expect, test } from 'vitest';
import { type Client, clients, driftOf, writeClient } from './client-folder.ts';

const repository = fileURLToPath(new URL('../../../../', import.meta.url));

// Making the client of the whole API document again takes seconds, and longer on a busy machine: 5 s was not enough
// for the document of every module (develop a14f49e4 took 14 s).
const makeAgain = 60_000;

test.each(clients)(
  '$folder is the client of $source',
  async (client) => {
    expect(await driftOf(repository, client)).toEqual([]);
  },
  makeAgain,
);

const words: Client = { source: 'words.json', folder: 'client', operationModule: '../operation.ts' };
const example = join(repository, 'packages/runtime/api-client/src/example/document.json');
let root = '';

beforeEach(async () => {
  root = mkdtempSync(join(tmpdir(), 'pinler-client-'));
  writeFileSync(join(root, words.source), readFileSync(example));
  await writeClient(root, words);
});
afterEach(() => rmSync(root, { recursive: true }));

test('a changed document is found, until the client is made again', async () => {
  const document = readFileSync(join(root, words.source), 'utf8');
  writeFileSync(join(root, words.source), document.replaceAll('"removeWord"', '"dropWord"'));
  const problems = await driftOf(root, words);
  expect(problems).toHaveLength(2);
  expect(problems[0]).toContain('client/calls.ts does not fit words.json. Run "pnpm');
  await writeClient(root, words);
  expect(await driftOf(root, words)).toEqual([]);
});

test('a change by hand, a missing file and a file too many are found', async () => {
  const types = join(root, 'client/types.ts');
  writeFileSync(types, `${readFileSync(types, 'utf8')}export type Extra = string;\n`);
  rmSync(join(root, 'client/calls.ts'));
  writeFileSync(join(root, 'client/more.ts'), '');
  expect(await driftOf(root, words)).toEqual([
    expect.stringContaining('client/calls.ts is missing.'),
    expect.stringContaining('client/types.ts does not fit words.json.'),
    'client/more.ts comes from no document.',
  ]);
});

test('the line ends of Windows are no change', async () => {
  const calls = join(root, 'client/calls.ts');
  writeFileSync(calls, readFileSync(calls, 'utf8').replaceAll('\n', '\r\n'));
  expect(await driftOf(root, words)).toEqual([]);
});

test('without a document there is nothing to make, and no client may stand there', async () => {
  rmSync(join(root, words.source));
  expect(await writeClient(root, words)).toBe(false);
  expect(await driftOf(root, words)).toHaveLength(3);
  rmSync(join(root, words.folder), { recursive: true });
  mkdirSync(join(root, words.folder));
  expect(await driftOf(root, words)).toEqual([]);
});

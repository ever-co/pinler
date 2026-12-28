// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { formatCsv, parseCsv } from './csv.mjs';
import { builtProblems, readBuilt, readLedger, tables, withBuilt, writeBuilt } from './port-ledger.mjs';

const settingsHeader = 'key,used_in,source,only_tests,owner,status,target,proof';
const builtHeader = 'key,used_in,source,only_tests,owner,built_at,why';
const scanned = [
  'PINLER_AUTH_FACEBOOK_CLIENT_ID,1,,yes,020,open,,',
  'PINLER_PORT,1,a.ts,,021,ported,crates/api/src/lib.rs,crates/api/tests/projects.rs',
];
const built = [
  'PINLER_AUTH_FACEBOOK_CLIENT_ID,3,auth.ts,,025,auth.ts:43-46,"\'PINLER_AUTH_\' + provider + \'_CLIENT_ID\', for each provider"',
  'PINLER_AUTH_GOOGLE_CLIENT_ID,3,auth.ts,,025,auth.ts:43-46,"\'PINLER_AUTH_\' + provider + \'_CLIENT_ID\', for each provider"',
];

// A port/ folder as a new scan leaves it: the scanned rows, and the written list of what the old code builds.
async function portFolder(t, { settings = scanned, list = built, header = builtHeader } = {}) {
  const root = await mkdtemp(join(tmpdir(), 'pinler-built-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  await mkdir(join(root, 'port', 'built'), { recursive: true });
  for (const table of Object.keys(tables)) {
    const lines = table === 'settings' ? [settingsHeader, ...settings] : ['name,owner,status,target,proof'];
    await writeFile(join(root, 'port', table + '.csv'), lines.join('\n') + '\n');
  }
  await writeFile(join(root, 'port', 'built', 'settings.csv'), [header, ...list].join('\n') + '\n');
  return root;
}

test('a built name the scan cannot see gets its row, open, at the end', async (t) => {
  const root = await portFolder(t);
  const ledger = withBuilt(await readLedger(root), await readBuilt(root));
  assert.deepEqual(ledger.settings.map((row) => row.key), ['PINLER_AUTH_FACEBOOK_CLIENT_ID', 'PINLER_PORT', 'PINLER_AUTH_GOOGLE_CLIENT_ID']);
  assert.deepEqual(ledger.settings[2], {
    key: 'PINLER_AUTH_GOOGLE_CLIENT_ID', used_in: '3', source: 'auth.ts', only_tests: '', owner: '025', status: 'open', target: '', proof: '',
  });
});

test('a scanned row the list corrects keeps what people filled in', async (t) => {
  const root = await portFolder(t, { settings: ['PINLER_AUTH_FACEBOOK_CLIENT_ID,1,,yes,020,ported,crates/a.rs,crates/b.rs'] });
  const [facebook] = withBuilt(await readLedger(root), await readBuilt(root)).settings;
  assert.deepEqual(facebook, {
    key: 'PINLER_AUTH_FACEBOOK_CLIENT_ID', used_in: '3', source: 'auth.ts', only_tests: '', owner: '025', status: 'ported', target: 'crates/a.rs', proof: 'crates/b.rs',
  });
});

test('the check names a built row a new scan dropped, and one it changed back', async (t) => {
  const root = await portFolder(t);
  const problems = builtProblems(await readLedger(root), await readBuilt(root));
  assert.deepEqual(problems, [
    'port/settings.csv: PINLER_AUTH_FACEBOOK_CLIENT_ID differs from port/built/settings.csv in used_in, source, only_tests, owner. Run node tools/port-ledger.mjs --built',
    'port/settings.csv: PINLER_AUTH_GOOGLE_CLIENT_ID is missing; auth.ts:43-46 builds it. Run node tools/port-ledger.mjs --built',
  ]);
});

test('writing the built rows twice gives the same table, and the check is content', async (t) => {
  const root = await portFolder(t);
  assert.deepEqual(await writeBuilt(root), ['settings']);
  const first = await readFile(join(root, 'port', 'settings.csv'), 'utf8');
  await writeBuilt(root);
  assert.equal(await readFile(join(root, 'port', 'settings.csv'), 'utf8'), first);
  assert.deepEqual(builtProblems(await readLedger(root), await readBuilt(root)), []);
  assert.match(first, /^PINLER_PORT,1,a\.ts,,021,ported,crates\/api\/src\/lib\.rs,crates\/api\/tests\/projects\.rs$/m);
});

test('a built row without the place that builds it is refused', async (t) => {
  const root = await portFolder(t, { list: ['PINLER_AUTH_GOOGLE_CLIENT_ID,3,auth.ts,,025,,'] });
  const problems = builtProblems(await readLedger(root), await readBuilt(root));
  assert.match(problems.join('\n'), /GOOGLE_CLIENT_ID stands in port\/built\/ without the place that builds it and how/);
});

test('a list whose columns are not those of its table is refused', async (t) => {
  const root = await portFolder(t, { header: 'key,owner,built_at,why', list: [] });
  await assert.rejects(readBuilt(root), /port\/built\/settings\.csv must have the columns key,used_in,source,only_tests,owner,built_at,why/);
});

test('a table is written back with quotes only where a value needs them', () => {
  const rows = [{ a: 'plain', b: 'with, comma' }, { a: 'say "yes"', b: 'two\nlines' }];
  const text = formatCsv(['a', 'b'], rows);
  assert.equal(text, 'a,b\nplain,"with, comma"\n"say ""yes""","two\nlines"\n');
  assert.deepEqual(parseCsv(text), rows);
});

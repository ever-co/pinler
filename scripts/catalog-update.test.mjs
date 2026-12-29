// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { zstdCompressSync } from 'node:zlib';
import { bundleName, check, checkSelection, contentHash, lockName, lockOf, lockProblems } from './catalog-update.mjs';

const commit = '0123456789abcdef0123456789abcdef01234567';

function packedOf(change = bundle => bundle) {
  const content = { format: 1, counts: { providers: 1 }, providers: [{ id: 'example' }], examples: {} };
  const bundle = change({ ...content, version: '2026.12.21.1', hash: contentHash(content) });
  return zstdCompressSync(JSON.stringify(bundle));
}

test('a copy and the lock written for it agree', () => {
  const packed = packedOf();
  const lock = lockOf(packed, commit);
  assert.equal(lock.version, '2026.12.21.1');
  assert.equal(lock.commit, commit);
  assert.deepEqual(lockProblems(packed, lock), []);
});

test('a copy that is not the one of the lock is found', () => {
  const lock = lockOf(packedOf(), commit);
  const other = packedOf(bundle => ({ ...bundle, version: '2026.12.22.1' }));
  const problems = lockProblems(other, lock).join('\n');
  assert.match(problems, /another sha256/);
  assert.match(problems, /version 2026\.12\.22\.1, the lock says 2026\.12\.21\.1/);
});

test('content that does not give its own hash is found', () => {
  const changed = packedOf(bundle => ({ ...bundle, providers: [{ id: 'changed' }] }));
  assert.match(lockProblems(changed, lockOf(changed, commit)).join('\n'), /does not give the hash it names/);
});

test('a copy that cannot be unpacked is found', () => {
  const lock = lockOf(packedOf(), commit);
  assert.match(lockProblems(Buffer.from('not packed'), lock).join('\n'), /cannot be read/);
});

test('the check reads the copy and the lock of a folder', t => {
  const folder = mkdtempSync(join(tmpdir(), 'catalog-update-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  assert.match(check(folder).join('\n'), /lock\.json is missing/);
  const packed = packedOf();
  writeFileSync(join(folder, bundleName), packed);
  writeFileSync(join(folder, lockName), JSON.stringify(lockOf(packed, commit)));
  assert.deepEqual(check(folder), []);
});

test('the copy kept in the repository is the one its lock names', () => {
  assert.deepEqual(check(), []);
});

test('the released selection keeps stable IDs and order as the catalog grows', () => {
  const rows = [{ path: 'a', id: 'first' }, { path: 'b', id: 'second' }];
  const destinations = [{ id: 'second' }, { id: 'first' }, { id: 'new' }];
  assert.deepEqual(checkSelection(rows, destinations), []);
  assert.match(checkSelection([], destinations)[0], /missing/);
  assert.match(checkSelection(rows, destinations.slice(1))[0], /missing or repeated destination second/);
  assert.match(checkSelection([rows[0], rows[0]], destinations)[0], /repeated/);
  assert.match(checkSelection(rows, [...destinations, destinations[0]])[0], /duplicate/);
  assert.match(checkSelection(rows.toReversed(), destinations)[0], /order/);
});

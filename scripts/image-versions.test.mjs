// SPDX-License-Identifier: Apache-2.0
// An image is built with the versions everybody else uses, so a newer one reaches all of them or none.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { rustVersion } from './verify-rust.mjs';

const root = join(import.meta.dirname, '..');
const read = (path) => readFileSync(join(root, path), 'utf8');
const listed = execFileSync('git', ['ls-files', '--', '*Dockerfile'], { cwd: root, encoding: 'utf8' });
const images = listed.trim().split('\n').map((path) => ({ path, text: read(path) }));

/** Every version `pattern` finds in an image, with the file it stands in. */
function versions(pattern) {
  return images.flatMap(({ path, text }) => [...text.matchAll(pattern)].map(([, version]) => ({ path, version })));
}

const cases = [
  { name: 'Node', pattern: /^FROM node:([\d.]+)/gm, expected: read('.nvmrc').trim() },
  { name: 'pnpm', pattern: /\bpnpm@([\d.]+)/g, expected: JSON.parse(read('package.json')).packageManager.split('@')[1] },
  { name: 'Rust', pattern: /^FROM rust:([\d.]+)/gm, expected: rustVersion(read('rust-toolchain.toml')) },
];

for (const { name, pattern, expected } of cases) {
  test(`the images use the ${name} of the repository`, () => {
    const found = versions(pattern);
    assert.notEqual(found.length, 0);
    assert.deepEqual(found.filter(({ version }) => version !== expected), [], `${name} ${expected} is expected`);
  });
}

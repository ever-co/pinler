// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { entryOf, librariesOf, noticeFiles } from './crate-notices.mjs';

const crate = (name, source = 'registry') => ({ id: name, name, version: '1.0.0', source });
const link = (pkg, ...kinds) => ({ pkg, dep_kinds: kinds.map((kind) => ({ kind })) });
const metadata = {
  packages: [
    crate('server', null), crate('core', null), crate('web'), crate('bytes'), crate('compiler'), crate('tester'),
    crate('elsewhere'),
  ],
  resolve: {
    nodes: [
      { id: 'server', deps: [link('web', null), link('core', null), link('compiler', 'build'), link('tester', 'dev')] },
      { id: 'core', deps: [link('bytes', 'dev', null)] },
      { id: 'web', deps: [link('bytes', null)] },
      { id: 'bytes', deps: [] },
      { id: 'compiler', deps: [] },
      { id: 'tester', deps: [] },
      { id: 'elsewhere', deps: [] },
    ],
  },
};

test('the libraries of a program are the ones it is linked with, through its own crates too', () => {
  assert.deepEqual(librariesOf(metadata, 'server').map(({ name }) => name), ['bytes', 'web']);
  assert.deepEqual(librariesOf(metadata, 'core').map(({ name }) => name), ['bytes']);
  assert.throws(() => librariesOf(metadata, 'web'), /has no crate web/);
});

test('every licence file of a library is kept, the one its manifest names included', () => {
  const names = ['Cargo.toml', 'LICENSE-MIT', 'license.txt', 'COPYING', 'NOTICE', 'UNLICENSE', 'README.md', 'licensing.rs'];
  assert.deepEqual(noticeFiles(names, null), ['COPYING', 'LICENSE-MIT', 'NOTICE', 'UNLICENSE', 'license.txt']);
  assert.deepEqual(noticeFiles(['LICENSE'], 'docs/terms.md'), ['LICENSE', 'docs/terms.md']);
  assert.deepEqual(noticeFiles(['LICENSE'], 'LICENSE'), ['LICENSE']);
});

test('a library has the entry of an npm package, with its own ecosystem', () => {
  const library = { ...crate('web', 'registry+https://example.com/index'), license: 'MIT', repository: null };
  assert.deepEqual(entryOf(library, []), {
    ecosystem: 'cargo', name: 'web', version: '1.0.0', license: 'MIT',
    installedAt: 'registry+https://example.com/index', notices: [],
  });
});

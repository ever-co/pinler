// SPDX-License-Identifier: Apache-2.0
// The public docs and the agent skill say nothing that is not public, and link to no repository a reader cannot open.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { heldPhraseProblems, readHeldPhrases } from '../../../tools/lib/held-phrases.mjs';
import { builtPages, publicBuild } from './output.mjs';

const read = (file) => ({ file, text: readFileSync(join(publicBuild, file), 'utf8') });
const pages = builtPages().map(({ file, text, links }) => ({ file, text: [text, ...links].join(' ') }));
const served = [...pages, read('search-index.json'), read('skills/pinler/SKILL.md')];

test('the public docs, their search index and the agent skill hold no held phrase', () => {
  assert.deepEqual(heldPhraseProblems(served), []);
});

test('a planted phrase and a planted link are refused in each of them', () => {
  const list = { ...readHeldPhrases(), privateRepositories: ['github.com/example/private-docs'] };
  const planted = [
    'Get the desktop app for your computer.',
    'The server is written in Rust.',
    'It ships in March 2031.',
    'Read https://github.com/example/private-docs/blob/develop/README.md first.'
  ];
  for (const { file } of [served[0], ...served.slice(-2)]) {
    for (const text of planted) assert.equal(heldPhraseProblems([{ file, text }], list).length, 1, text);
  }
});

test('an allowed use passes, and an allowance nobody needs is refused', () => {
  const allowed = [{ file: 'lists/index.html', phrase: 'Desktop apps', reason: 'a kind of product a list takes' }];
  const list = { ...readHeldPhrases(), allowed };
  assert.deepEqual(heldPhraseProblems([{ file: 'lists/index.html', text: 'Desktop apps' }], list), []);
  assert.match(heldPhraseProblems([{ file: 'lists/index.html', text: 'Web apps' }], list).join(), /take its line out/);
});

test('the public Pinler repository and Apache license are allowed', () => {
  const text = 'Read https://github.com/ever-co/pinler and https://github.com/ever-co/pinler-catalog under the Apache License, Version 2.0.';
  assert.deepEqual(heldPhraseProblems([{ file: 'index.html', text }]), []);
});

// SPDX-License-Identifier: Apache-2.0
// The reference pages are what the generator writes from the API document today.
import assert from 'node:assert/strict';
import test from 'node:test';
import { cell, rulesOf, staleReferencePages } from '../scripts/generate-reference.mjs';

test('the committed reference pages equal a fresh run of the generator', () => {
  assert.deepEqual(staleReferencePages(), [], 'run: node scripts/generate-reference.mjs');
});

test('a table cell keeps MDX and the table intact', () => {
  assert.equal(cell('a | b <c> {d}\nnext'), 'a \\| b &lt;c&gt; &#123;d&#125; next');
});

test('a rule the generator cannot read stops it', () => {
  const book = 'rules! {\n    ONE: "page-one", Answers, Error, Page,\n        "Title.",\n        "Why.",\n        "Fix.";\n    TWO: "page-two", Answers, Error, Page, missing;\n}\n';
  assert.throws(() => rulesOf(book), /holds 2 rules and 1 were understood/);
});

import assert from 'node:assert/strict';
import test from 'node:test';
import { altFrom, altMaxLength, coverOptionsPath, coverSearchLabel, creditLine } from '../src/lib/covers.ts';

test('the cover search asks for the words typed, or lets Pinler use the article query', () => {
  assert.equal(coverOptionsPath('p1', 'a1', '   '), 'projects/p1/content/articles/a1/cover-options');
  assert.equal(coverOptionsPath('p1', 'a1', ' salon chair & mirror '),
    'projects/p1/content/articles/a1/cover-options?q=salon%20chair%20%26%20mirror');
});

test('the search button says what it does next', () => {
  assert.equal(coverSearchLabel(false, false), 'Find a cover');
  assert.equal(coverSearchLabel(false, true), 'Change the cover');
  assert.equal(coverSearchLabel(true, true), 'Close the search');
});

test('the credit line says whether the licence asks for it', () => {
  assert.equal(creditLine({ credit: 'Photo: Lena, CC BY-SA 4.0, via Wikimedia Commons', attributionRequired: true }),
    'Photo: Lena, CC BY-SA 4.0, via Wikimedia Commons. The licence asks sites to show this credit.');
  assert.equal(creditLine({ credit: 'Photo via Wikimedia Commons, CC0', attributionRequired: false }),
    'Photo via Wikimedia Commons, CC0. No credit required.');
});

test('the alt text starts from the description, cut at a word when it is too long', () => {
  assert.equal(altFrom({ description: null }), '');
  assert.equal(altFrom({ description: '  A salon chair\n by the window. ' }), 'A salon chair by the window.');
  const long = altFrom({ description: 'chair '.repeat(80) });
  assert.ok(long.length <= altMaxLength);
  assert.ok(long.endsWith('chair'));
  assert.equal(altFrom({ description: 'x'.repeat(400) }).length, altMaxLength);
});

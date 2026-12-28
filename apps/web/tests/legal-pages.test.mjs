import assert from 'node:assert/strict';
import test from 'node:test';
import { legalPages } from '../src/lib/legal-pages.ts';

test('an installation names its own Terms and Privacy Policy', () => {
  const settings = { PINLER_TERMS_URL: ' https://example.com/terms ', PINLER_PRIVACY_URL: 'https://example.com/privacy' };
  assert.deepEqual(legalPages(settings), { terms: 'https://example.com/terms', privacy: 'https://example.com/privacy' });
});

test('a page without a usable address is not named', () => {
  for (const PINLER_TERMS_URL of [undefined, '', ' ', 'example.com/terms', 'javascript:alert(1)'])
    assert.deepEqual(legalPages({ PINLER_TERMS_URL }), { terms: undefined, privacy: undefined }, String(PINLER_TERMS_URL));
});

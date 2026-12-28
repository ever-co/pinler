// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import golden from '../../../../../tests/golden/web/legal-pages.json';
import { legalAddress } from './legal-address.ts';

type Settings = Record<string, string | undefined>;
interface Case {
  input: [Settings];
  output: { terms?: string; privacy?: string };
}

// The answers of the old app, recorded from its own rule.
const cases = golden.cases as Case[];

/** What the notice keeps of the addresses an installation names, written as the old app wrote it. */
function pagesOf(settings: Settings): Case['output'] {
  const pages: Case['output'] = {};
  const terms = legalAddress(settings.PINLER_TERMS_URL);
  const privacy = legalAddress(settings.PINLER_PRIVACY_URL);
  if (terms) pages.terms = terms;
  if (privacy) pages.privacy = privacy;
  return pages;
}

test('an installation names its own Terms and Privacy Policy', () => {
  const settings = { PINLER_TERMS_URL: ' https://example.com/terms ', PINLER_PRIVACY_URL: 'https://example.com/privacy' };
  expect(pagesOf(settings)).toEqual({ terms: 'https://example.com/terms', privacy: 'https://example.com/privacy' });
});

test('a page without a usable address is not named', () => {
  for (const address of [undefined, '', ' ', 'example.com/terms', 'javascript:alert(1)']) {
    expect(pagesOf({ PINLER_TERMS_URL: address }), String(address)).toEqual({});
  }
});

test('every recorded answer of the old app', () => {
  expect(cases.length).toBeGreaterThan(10);
  for (const { input, output } of cases) {
    expect(pagesOf(input[0]), JSON.stringify(input[0])).toEqual(output);
  }
});

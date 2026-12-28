// SPDX-License-Identifier: Apache-2.0
import type { ConnectionsInputField, ConnectionsProvider } from '@ever-pinler/runtime-api-client/api';
import { describe, expect, test } from 'vitest';
import { costText, durationOf, inputOf, isSnapshot, rawName, subjectOf, suppliersOf, valuesOf, watchKindOf } from './labels.ts';

const fields: ConnectionsInputField[] = [
  { name: 'url', label: 'Address', type: 'text', required: true },
  { name: 'pages', label: 'Pages', type: 'number' },
  { name: 'scripts', label: 'Scripts', type: 'switch' },
];

function supplier(made: Partial<ConnectionsProvider>): ConnectionsProvider {
  return { id: 'a', name: 'A', kind: 'research', summary: '', configured: true, enabled: true, capabilities: ['audit'], credentialFields: [], operations: {}, ...made };
}

test('the suppliers of research stand with those that can run first', () => {
  const found = suppliersOf([
    supplier({ id: 'off', configured: false }),
    supplier({ id: 'writer', kind: 'writing' }),
    supplier({ id: 'ready' }),
    supplier({ id: 'no operation', capabilities: [] }),
  ]);
  expect(found.map(({ id }) => id)).toEqual(['ready', 'off']);
});

describe('the input of a form', () => {
  test('keeps numbers as numbers and switches as yes, and leaves out what is empty', () => {
    const values = { url: ' https://example.com ', pages: '3', scripts: 'on' };
    expect(inputOf(fields, values)).toEqual({ kind: 'ready', input: { url: 'https://example.com', pages: 3, scripts: true } });
    expect(inputOf(fields, { url: 'https://example.com', pages: ' ' })).toEqual({ kind: 'ready', input: { url: 'https://example.com' } });
  });

  test.each([
    ['a required field is empty', { url: ' ' }, 'missing'],
    ['a number is none', { url: 'https://example.com', pages: '3 pages' }, 'broken'],
  ])('is not sent while %s', (_case, values, kind) => {
    expect(inputOf(fields, values)).toEqual({ kind });
  });

  test('of an operation without a described form is one JSON object', () => {
    expect(inputOf(undefined, { [rawName]: '{"domain":"example.com"}' })).toEqual({ kind: 'ready', input: { domain: 'example.com' } });
    expect(inputOf(undefined, {})).toEqual({ kind: 'ready', input: {} });
    for (const text of ['[1]', 'null', '"text"', '{']) expect(inputOf(undefined, { [rawName]: text })).toEqual({ kind: 'broken' });
  });

  test('comes back from an earlier run, so the same request can be sent again', () => {
    const input = { url: 'https://example.com', pages: 3, scripts: true };
    expect(inputOf(fields, valuesOf(fields, input))).toEqual({ kind: 'ready', input });
    expect(inputOf(undefined, valuesOf(undefined, input))).toEqual({ kind: 'ready', input });
  });
});

test('a run made from saved evidence is a snapshot', () => {
  const provider = supplier({ operations: { audit: { description: '', fields, sampleFields: ['sample'] } } });
  expect(isSnapshot(provider, 'audit', { sample: '{}' })).toBe(true);
  expect(isSnapshot(provider, 'audit', { sample: ' ', url: 'https://example.com' })).toBe(false);
  expect(isSnapshot(provider, 'keywords', { sample: '{}' })).toBe(false);
});

test('a saved check takes the kind of its operation', () => {
  expect([watchKindOf('answers'), watchKindOf('backlinks'), watchKindOf('videos')]).toEqual(['prompt', 'domain', 'custom']);
});

test('a run is named by the main value of its input', () => {
  expect(subjectOf({ market: 'US', keyword: ' harbor cafe ' })).toBe('harbor cafe');
  expect(subjectOf({ pages: 2, note: 'first text' })).toBe('first text');
  expect(subjectOf({ pages: 2, url: ' ' })).toBeUndefined();
});

test('a cost reads with its currency, and an unknown one as a dash', () => {
  expect(costText({ amount: 0.045, currency: 'USD' })).toMatch(/^0[.,]045 USD$/);
  expect(costText(null)).toBe('—');
});

test.each([
  ['2026-12-20T09:00:42Z', /^42 /],
  ['2026-12-20T09:03:10Z', /^3 /],
  ['2026-12-20T10:30:00Z', /^1[.,]5 /],
])('the time until %s reads in the unit that fits', (completedAt, words) => {
  expect(durationOf({ createdAt: '2026-12-20T09:00:00Z', completedAt })).toMatch(words);
});

test('a run without an end took no time yet', () => {
  expect(durationOf({ createdAt: '2026-12-20T09:00:00Z', completedAt: null })).toBeUndefined();
});

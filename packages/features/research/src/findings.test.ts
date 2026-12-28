// SPDX-License-Identifier: Apache-2.0
import type { Observation } from '@ever-pinler/runtime-api-client/api';
import { describe, expect, test } from 'vitest';
import { citationOf, countOf, detailColumnsOf, evidenceOf, fileRowsOf, findingsOf, indexKindOf, isTable, pairsOf, platformOf, presentFragment } from './findings.ts';

const finding = (made: Partial<Observation>): Observation => ({ kind: 'keyword', label: 'A finding', value: 1, ...made });

test('a recommendation names each finding once, by its number, and none that does not exist', () => {
  expect(evidenceOf([2, 0, 2, 9, -1, 0.5], 3)).toEqual([3, 1]);
});

test('an address of the old app names the same finding of a run or of a brief', () => {
  expect(presentFragment('#run-5eed0001-0000-observation-0')).toBe('#finding-1');
  expect(presentFragment('#brief-5eed0002-0000-observation-3')).toBe('#brief-5eed0002-0000-finding-4');
  for (const same of ['', '#finding-2', '#brief-5eed0002-0000', '#run-5eed0001-observation-']) expect(presentFragment(same)).toBe(same);
});

describe('details as pairs', () => {
  test('read as words, with the members of a group after its name', () => {
    const details = { aiSearchVolume: 5400, 'top-level': true, length: { minimum: 30, best: 'about 50' }, images: ['a.jpg', 'b.jpg'] };
    expect(pairsOf(details)).toEqual([
      { label: 'AI search volume', value: (5400).toLocaleString() },
      { label: 'Top level', value: 'true' },
      { label: 'Length · Minimum', value: '30' },
      { label: 'Length · Best', value: 'about 50' },
      { label: 'Images', value: 'a.jpg, b.jpg' },
    ]);
  });

  test('count the groups of a list, and leave out what is empty', () => {
    const details = { passages: [{ quote: 'One' }, { quote: 'Two', number: 2 }], none: null, blank: '', nothing: [] };
    expect(pairsOf(details)).toEqual([
      { label: 'Passages 1 · Quote', value: 'One' },
      { label: 'Passages 2 · Quote', value: 'Two' },
      { label: 'Passages 2 · Number', value: '2' },
    ]);
    expect(pairsOf(undefined)).toEqual([]);
  });
});

describe('a citation', () => {
  test('names its source by the number of the answer and shows the passages kept', () => {
    const details = {
      relationship: 'project',
      matchedDomain: 'example.com',
      attachment: 'provider-marker',
      passages: [{ quote: 'As seen here [2].', referenceNumber: 2 }, { quote: '' }, 'broken'],
      passageCount: 4,
    };
    expect(citationOf(finding({ kind: 'citation', value: 'An excerpt', url: 'https://example.com', details }))).toEqual({
      relationship: 'project',
      domain: 'example.com',
      passage: 'provider-marker',
      sourceNumber: 2,
      quotes: ['As seen here [2].'],
      matching: 4,
      excerpt: 'An excerpt',
    });
  });

  test('without details is a source nobody classified, with no passage', () => {
    const address = 'https://example.com';
    expect(citationOf(finding({ kind: 'citation', value: address, url: address }))).toEqual({
      relationship: 'other',
      domain: undefined,
      passage: undefined,
      sourceNumber: undefined,
      quotes: [],
      matching: undefined,
      excerpt: undefined,
    });
  });

  test('keeps the older mark of an owned source, and the number only of a marker', () => {
    const passages = [{ quote: 'Here.', referenceNumber: 3 }];
    const found = citationOf(finding({ kind: 'citation', value: null, details: { owned: true, attachment: 'markdown-link', passages } }));
    expect(found).toMatchObject({ relationship: 'project', passage: 'markdown-link', sourceNumber: undefined });
  });
});

test('the figures of an answer index are known by their kind, and a receipt by its scope', () => {
  expect(indexKindOf(finding({ kind: 'market-source-domain' }))).toBe('domain');
  expect(indexKindOf(finding({ kind: 'market-mention-month' }))).toBe('month');
  expect(indexKindOf(finding({ kind: 'collection-receipt', details: { scope: 'supplier-answer-index' } }))).toBe('receipt');
  expect(indexKindOf(finding({ kind: 'collection-receipt' }))).toBeUndefined();
  expect([countOf(0), countOf(-1), countOf('3')]).toEqual(['0', undefined, undefined]);
  expect([platformOf({ platform: 'chat_gpt' }), platformOf({ platform: 4 }), platformOf(undefined)]).toEqual(['chat_gpt', undefined, undefined]);
});

test('five figures or more make a table, also with a gap; a text or a figure of the index does not', () => {
  const figures = findingsOf(Array.from({ length: 5 }, () => finding({})));
  const gap = findingsOf([finding({ value: null })]);
  expect(isTable(figures)).toBe(true);
  expect(isTable([...figures, ...gap])).toBe(true);
  expect(isTable(figures.slice(1))).toBe(false);
  expect(isTable([...gap, ...gap, ...gap, ...gap, ...gap])).toBe(false);
  expect(isTable([...figures, ...findingsOf([finding({ value: 'a text' })])])).toBe(false);
  expect(isTable([...figures, ...findingsOf([finding({ kind: 'market-source-domain' })])])).toBe(false);
});

test('the plain details become columns, and one that is the same in every row is marked', () => {
  const rows = findingsOf([
    finding({ details: { difficulty: 12, intent: 'local', market: 'US', months: [1, 2] } }),
    finding({ details: { difficulty: 30, intent: 'other', market: 'US' } }),
    finding({ details: { difficulty: null, market: 'US' } }),
  ]);
  expect(detailColumnsOf(rows)).toEqual([
    { member: 'difficulty', isNumber: true, isSame: false },
    { member: 'intent', isNumber: false, isSame: false },
    { member: 'market', isNumber: false, isSame: true },
  ]);
});

test('the file of a run has the columns and the values of the old one', () => {
  const observations = [finding({ details: { count: 1 }, url: 'https://example.com' }), finding({ kind: 'page', label: 'B', value: null })];
  const rows = fileRowsOf({ id: 'run-1', providerId: 'made-up', capability: 'audit', createdAt: '2026-12-20T09:00:00Z', observations });
  expect(rows).toEqual([
    ['run_id', 'provider', 'operation', 'started_at', 'evidence_number', 'kind', 'label', 'value', 'source_url', 'details_json'],
    ['run-1', 'made-up', 'audit', '2026-12-20T09:00:00Z', 1, 'keyword', 'A finding', 1, 'https://example.com', '{"count":1}'],
    ['run-1', 'made-up', 'audit', '2026-12-20T09:00:00Z', 2, 'page', 'B', null, undefined, ''],
  ]);
});

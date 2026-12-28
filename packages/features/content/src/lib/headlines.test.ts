// SPDX-License-Identifier: Apache-2.0
import type { HeadlineEvidence } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import {
  addInParts,
  evidenceLine,
  linesOf,
  partsOf,
  reportsOn,
  skippedLine,
  sourceLinkLabel,
  suggestionsResult,
} from './headlines.ts';
import { listFrom } from './settings.ts';

beforeAll(() => contentTexts.load());

const numbered = (count: number) => Array.from({ length: count }, (_line, at) => `Headline ${at + 1}`);

test('pasted headlines become one item per line and lists split on commas', () => {
  expect(linesOf(' How to cut no-shows \r\n\n  Deposit rules\n')).toEqual(['How to cut no-shows', 'Deposit rules']);
  expect(listFrom('booking, , no-shows ,deposits')).toEqual(['booking', 'no-shows', 'deposits']);
});

test('more headlines than the server takes at once go in further parts', () => {
  expect(partsOf([])).toEqual([]);
  expect(partsOf(numbered(100))).toEqual([numbered(100)]);
  const parts = partsOf(numbered(230));
  expect(parts.map(({ length }) => length)).toEqual([100, 100, 30]);
  expect(parts.flat()).toEqual(numbered(230));
});

const twice = { code: 'duplicate-headline', reason: 'The queue already has it.' } as const;

test('every part is sent in its order, and a skipped headline keeps its line of the whole list', async () => {
  const sent: string[][] = [];
  const added = await addInParts(numbered(230), async (part) => {
    sent.push([...part]);
    return { skipped: [{ ...twice, index: 4, headline: part[4] ?? null }] };
  });
  expect(sent.flat()).toEqual(numbered(230));
  expect(added.left).toEqual([]);
  expect(added.error).toBeUndefined();
  expect(added.skipped.map(({ index, headline }) => [index, headline])).toEqual([
    [4, 'Headline 5'],
    [104, 'Headline 105'],
    [204, 'Headline 205'],
  ]);
});

test('a part that fails hands back the headlines that were not added', async () => {
  const failure = new Error('The server did not answer.');
  let calls = 0;
  const added = await addInParts(numbered(230), async () => {
    calls += 1;
    if (calls === 2) throw failure;
    return { skipped: [] };
  });
  expect(calls).toBe(2);
  expect(added).toEqual({ skipped: [], left: numbered(230).slice(100), error: failure });
});

const evidence: HeadlineEvidence = {
  runId: 'r',
  kind: 'keyword',
  keyword: 'salon gift cards',
  volume: null,
  difficulty: null,
  intent: null,
};

test('evidence names the query, the searches and the competitor that ranks', () => {
  expect(evidenceLine(null)).toBeNull();
  const facts = { keyword: 'best salon apps', volume: 1200, difficulty: 19.6, competitor: 'rival.example', position: 3 };
  const gap = { ...evidence, kind: 'keyword-gap', ...facts };
  expect(evidenceLine(gap)).toBe('From "best salon apps": 1,200 searches a month, difficulty 20, rival.example ranks 3');
  expect(evidenceLine({ ...evidence, kind: 'keyword-suggestion' })).toBe('From "salon gift cards": search suggestion');
  expect(evidenceLine(evidence)).toBe('From the query "salon gift cards"');
});

test('the suggestion result says what happened and what to do when nothing was added', () => {
  const result = (inserted: number, available: number, refused: number) => ({ summary: { inserted, available, refused, runs: 1 } });
  expect(suggestionsResult(result(0, 0, 0))).toMatch(/Run more keyword research/);
  expect(suggestionsResult(result(0, 3, 3))).toBe('No new headline passed your settings. 3 queries were ruled out.');
  expect(suggestionsResult(result(1, 4, 0))).toBe('One headline added.');
  const ruledOut = '2 queries were ruled out by your settings or the open headlines.';
  expect(suggestionsResult(result(5, 9, 2))).toBe(`5 headlines added. ${ruledOut}`);
});

test('one query that was ruled out is one query', () => {
  const result = (inserted: number) => ({ summary: { inserted, available: 1, refused: 1, runs: 1 } });
  expect(suggestionsResult(result(0))).toBe('No new headline passed your settings. 1 query was ruled out.');
  expect(suggestionsResult(result(2))).toBe('2 headlines added. 1 query was ruled out by your settings or the open headlines.');
});

test('a skipped headline names itself, or its line when it had no words', () => {
  const reason = 'The settings exclude "Acme Booking".';
  expect(skippedLine({ index: 2, headline: 'Acme Booking alternatives', reason })).toBe(`Skipped "Acme Booking alternatives". ${reason}`);
  expect(skippedLine({ index: 0, headline: null, reason: 'Give the headline some words.' })).toBe(
    'Skipped line 1. Give the headline some words.',
  );
});

test('a headline about a news story names the publisher when the search knew it', () => {
  expect(reportsOn({ publisher: 'Example News' })).toBe('Reports on a story from Example News');
  expect(reportsOn({ publisher: null })).toBe('Reports on a news story');
});

test('a headline written from a video names its channel and links to the video', () => {
  expect(reportsOn({ kind: 'video', publisher: 'Salon Owners Club' })).toBe('Written from a video by Salon Owners Club');
  expect(reportsOn({ kind: 'video', publisher: null })).toBe('Written from a video');
  expect(sourceLinkLabel({ kind: 'video' })).toBe('Watch the video');
  expect(sourceLinkLabel({ kind: 'news' })).toBe('Read the story');
});

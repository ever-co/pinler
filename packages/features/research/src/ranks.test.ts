// SPDX-License-Identifier: Apache-2.0
import type { RankEvidence } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { rankHref, rankLabel } from './ranks.ts';
import { researchTexts } from './texts/texts.ts';

beforeAll(() => researchTexts.load());

const evidence = (made: Partial<RankEvidence>): RankEvidence => ({
  runId: '00000000-0000-4000-8000-000000000001',
  index: 0,
  status: 'unknown',
  returned: null,
  observedAt: '2026-12-14T07:00:00.000Z',
  dateSource: 'run',
  ...made,
});

test('a keyword with a position says it', () => {
  expect(rankLabel({ latestPosition: 5, latestEvidence: evidence({ status: 'ranked', returned: 10 }) })).toBe('Position 5');
});

test.each([
  ['found-without-position', 10, 'Site listed without a position'],
  ['outside-observed', 8, 'Absent from 8 inspected results'],
  ['outside-observed', 1, 'Absent from 1 inspected result'],
  ['empty-results', 0, 'No organic results returned'],
  ['partial-results', null, 'Partial organic results'],
  ['unknown', null, 'Position unknown'],
] as const)('a keyword without a position, %s with %s results, says how far the supplier looked', (status, returned, label) => {
  expect(rankLabel({ latestPosition: null, latestEvidence: evidence({ status, returned }) })).toBe(label);
});

test('a position leads to its finding, counted from one as the page counts them', () => {
  const address = rankHref('/projects/harbor-cafe', { latestEvidence: evidence({ index: 1 }) });
  expect(address).toBe('/projects/harbor-cafe/runs/00000000-0000-4000-8000-000000000001#finding-2');
});

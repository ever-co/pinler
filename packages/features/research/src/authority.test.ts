// SPDX-License-Identifier: Apache-2.0
import type { SiteAuthority } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { changeText, countText, measuredLine, scoreText } from './authority.ts';
import { researchTexts } from './texts/texts.ts';

beforeAll(() => researchTexts.load());

const latest: SiteAuthority['latest'] = {
  runId: '00000000-0000-4000-8000-000000000001',
  providerId: 'made-up-index',
  measuredAt: '2026-12-08T10:15:00.000Z',
  rank: 240,
  rankScale: [0, 1000],
  referringDomains: 65,
};

test('a score reads against its scale, and one without a scale is not reported', () => {
  expect(scoreText(latest)).toBe('240 / 1,000');
  expect(scoreText({ ...latest, rank: null, rankScale: null })).toBe('Not reported');
  expect(scoreText({ ...latest, rankScale: null })).toBe('Not reported');
});

test('a missing count says so instead of showing zero', () => {
  expect(countText(65)).toBe('65');
  expect(countText(0)).toBe('0');
  expect(countText(null)).toBe('Not reported');
});

test('a change carries its sign, and nothing to compare with is a dash', () => {
  expect(changeText(30)).toBe('+30');
  expect(changeText(-4)).toBe('-4');
  expect(changeText(0)).toBe('0');
  expect(changeText(null)).toBe('—');
  expect(changeText(undefined)).toBe('—');
});

test('the line under a score names the site, the day and the supplier', () => {
  const line = measuredLine({ site: 'example.org', latest }, 'Made-up index');
  expect(line).toBe('example.org, measured on Dec 8, 2026 by Made-up index.');
});

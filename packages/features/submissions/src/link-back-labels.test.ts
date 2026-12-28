// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { latestLinkBack, linkBackSaid, unreadNow, wantsLinkBack } from './link-back-labels.ts';
import { submissionsTexts } from './texts/texts.ts';

beforeAll(() => submissionsTexts.load());

const at = '2026-12-20T09:30:00Z';
const page = 'https://harbor-cafe.example.com/partners';

test('the newest reading of the page is the one that counts, and no other event is taken for one', () => {
  const checked = { kind: 'checked', detail: { url: page, reason: 'shown' }, createdAt: at };
  expect(latestLinkBack([checked])).toBeNull();
  const missing = { kind: 'link-back', detail: { url: page, reason: 'missing', link: null }, createdAt: at };
  const found = { ...missing, detail: { ...missing.detail, reason: 'found' }, createdAt: '2026-12-01T09:00:00Z' };
  expect(latestLinkBack([checked, missing, found])).toEqual({ url: page, state: 'missing', since: at });
  expect(latestLinkBack([{ ...missing, detail: { url: page, reason: 'seen' } }])).toBeNull();
});

test('a page that could not be read just now is named, unless the history says the same of today', () => {
  const answer = { url: page, state: 'unreadable', checkedAt: at } as const;
  const found = { url: page, state: 'found', since: '2026-12-01T09:00:00Z' } as const;
  expect(unreadNow(undefined, found)).toBeNull();
  expect(unreadNow({ ...answer, state: 'missing' }, found)).toBeNull();
  expect(unreadNow(answer, found)).toBe(page);
  expect(unreadNow(answer, null)).toBe(page);
  expect(unreadNow(answer, { url: page, state: 'unreadable', since: at })).toBeNull();
  expect(unreadNow(answer, { url: page, state: 'unreadable', since: found.since })).toBe(page);
  expect(unreadNow(answer, { url: `${page}/2`, state: 'unreadable', since: at })).toBe(page);
});

test('each reading is one sentence with the page', () => {
  const values = { page, destination: 'Menu Tools', day: 'Dec 20' };
  expect(linkBackSaid('found', values)).toBe(`${page} has linked to Menu Tools since Dec 20. Pinler reads it once a day.`);
  expect(linkBackSaid('gone', values)).toBe(`${page} has been gone since Dec 20.`);
  expect(linkBackSaid('unreadable', values)).toBe(`${page} could not be read on Dec 20, so look at it yourself.`);
});

test('a badge of the free way in is not wanted on a paid plan', () => {
  const plan = { currency: 'USD', period: 'once', from: false, linkKind: null };
  const plans = [
    { ...plan, name: 'Free', price: 0 },
    { ...plan, name: 'Fast lane', price: 19 },
    { ...plan, name: 'On request', price: null },
  ];
  const terms = (required: 'always' | 'free-route' | 'no') => ({ plans, backlink: { required, kind: null, where: null, checkAfterDays: null } });
  const wanted = (required: 'always' | 'free-route' | 'no', name: string | null) => wantsLinkBack(terms(required), name);
  expect([null, 'Free', 'On request', 'Gone'].map((name) => wanted('free-route', name))).toEqual([true, true, true, true]);
  expect(wanted('free-route', 'Fast lane')).toBe(false);
  expect(wanted('always', 'Fast lane')).toBe(true);
  expect(wanted('no', null)).toBe(false);
  expect(wantsLinkBack(undefined, null)).toBe(false);
});

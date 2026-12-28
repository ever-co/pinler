// SPDX-License-Identifier: Apache-2.0
import type { DestinationTerms } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { termLines } from './terms-labels.ts';
import { submissionsTexts } from './texts/texts.ts';

beforeAll(() => submissionsTexts.load());

const unread: DestinationTerms = {
  operator: null,
  plans: [],
  signIn: null,
  botCheck: false,
  formHost: null,
  backlink: null,
  linkKind: null,
  launch: null,
  steps: [],
};

const said = (terms: Partial<DestinationTerms>) => termLines({ ...unread, ...terms }).map(({ label, lines }) => [label, ...lines]);

test('a fact nobody read has no line', () => {
  expect(said({})).toEqual([]);
});

test('a plan shows its price once, whether its name says it or not', () => {
  const plan = { price: 9, currency: 'USD', period: 'once', from: false, linkKind: null };
  const plans = [
    { ...plan, name: '$9 once' },
    { ...plan, name: 'Review in a day', price: 9.5, from: true },
    { ...plan, name: 'Free', price: 0, currency: null, period: null, linkKind: 'not-followed' as const },
    { ...plan, name: '3 links', price: 1299, period: 'year' },
    { ...plan, name: '$1,299 a year', price: 1299, period: 'year' },
    { ...plan, name: 'Price on request', price: null },
  ];
  const [, first, second, third, ...others] = said({ plans })[0] ?? [];
  expect(first).toBe('$9 once');
  expect(second).toMatch(/^Review in a day, From .*9[.,]50 once$/);
  expect(third).toBe('Free, a link search engines do not follow');
  expect(others[0]).toMatch(/^3 links, .*1.?299 a year$/);
  expect(others.slice(1)).toEqual(['$1,299 a year', 'Price on request']);
});

test('a paid place names who is paid', () => {
  expect(said({ operator: 'Bright Listings Ltd' })).toEqual([['Run by', 'Bright Listings Ltd']]);
});

test('an account, a badge, a launch and the steps before it are said in words', () => {
  expect(said({ signIn: { required: false, providers: [] } })).toEqual([['Account', 'The form opens without an account']]);
  expect(said({ signIn: { required: true, providers: ['email', 'gitlab'] } })).toEqual([
    ['Account', 'The form opens after you sign in with your email address or gitlab'],
  ]);
  const backlink = { required: 'no' as const, kind: null, where: null, checkAfterDays: null };
  expect(said({ backlink })).toEqual([['Link back', 'Not asked for']]);
  expect(said({ backlink: { ...backlink, required: 'optional' } })).toEqual([
    ['Link back', 'You may put its badge or a link to it on your site for something extra'],
  ]);
  expect(said({ launch: { kind: 'date', cohort: 'day' }, steps: [{ kind: 'karma', count: 5 }] })).toEqual([
    ['First', 'Earn 5 points on the site'],
    ['Launch day', 'You pick the date', 'Products of one day stand against each other'],
  ]);
});

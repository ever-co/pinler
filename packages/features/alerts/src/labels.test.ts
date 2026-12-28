// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { deliveryLabel, headlineOf, iconOf, kindLabel, kindNote, kinds, leadsOf, mayRetry, sourceOf } from './labels.ts';
import { alertsTexts } from './texts/texts.ts';

beforeAll(() => alertsTexts.load());

test('a removed listing and the weekly summary keep the words of the old screen', () => {
  expect(kindLabel('listing-removed')).toBe('Listing removed');
  expect(headlineOf({ trigger: 'listing-removed' })).toBe('A destination no longer lists this product');
  expect(sourceOf({ trigger: 'listing-removed' })).toBe('Listing check');
  expect(kindLabel('submissions-weekly')).toBe('Weekly submissions summary');
  expect(headlineOf({ trigger: 'submissions-weekly' })).toBe('Submissions changed this week');
  expect(sourceOf({ trigger: 'submissions-weekly' })).toBe('Weekly summary');
});

test('an alert of a run keeps the words of the old screen and says which run it was', () => {
  const run = { providerId: 'dataforseo', capability: 'rank', scheduleId: null } as const;
  expect(kindLabel('run-failed')).toBe('Failed check');
  expect(headlineOf({ trigger: 'run-failed', ...run })).toBe('Research check failed');
  expect(sourceOf({ trigger: 'run-failed', ...run })).toBe('dataforseo · rank · Manual');
  expect(kindLabel('rank-changed')).toBe('Organic rank change');
  expect(headlineOf({ trigger: 'rank-changed', ...run, previousPosition: 7, currentPosition: 3 })).toBe('Organic rank moved from 7 to 3');
  const scheduled = { ...run, scheduleId: '0195a000-0000-7000-8000-00000000c001' };
  expect(sourceOf({ trigger: 'rank-changed', ...scheduled })).toBe('dataforseo · rank · Scheduled');
  expect(kindNote('rank-changed')).toBe('A change requires two distinct, dated numeric positions in the same search context.');
});

test('an alert leads to its run and to the one before it, beside the page of its module', () => {
  const run = { label: 'Run evidence', href: '/projects/p/runs/one' };
  const before = { label: 'Previous run', href: '/projects/p/runs/two' };
  expect(leadsOf({ trigger: 'run-failed', runId: 'one' }, '/projects/p')).toEqual([run]);
  expect(leadsOf({ trigger: 'rank-changed', runId: 'one', baselineRunId: 'two' }, '/projects/p')).toEqual([run, before]);
  const mentions = { label: 'Mentions', href: '/projects/p/mentions' };
  expect(leadsOf({ trigger: 'mention-live', runId: 'one', baselineRunId: null }, '/projects/p')).toEqual([run, mentions]);
  expect(leadsOf({ trigger: 'visibility-late', runId: null }, '/projects/p')).toHaveLength(1);
});

test('an alert of the answer engines leads to the page of visibility that explains it', () => {
  expect(leadsOf({ trigger: 'visibility-late' }, '/projects/p')).toEqual([{ label: 'Engines', href: '/projects/p/visibility/engines' }]);
  expect(leadsOf({ trigger: 'visibility-ceiling' }, '/projects/p')).toEqual([{ label: 'Cost', href: '/projects/p/visibility/cost' }]);
  expect(leadsOf({ trigger: 'visibility-answers-leaving' }, '/projects/p')).toEqual([{ label: 'Visibility settings', href: '/projects/p/visibility/settings' }]);
  expect(leadsOf({ trigger: 'visibility-drop' }, '/projects/p')).toEqual([{ label: 'Visibility', href: '/projects/p/visibility?days=7' }]);
  expect(leadsOf({ trigger: 'visibility-asked' }, '/projects/p')).toEqual([{ label: 'Comments', href: '/projects/p/visibility' }]);
  expect(leadsOf({ trigger: 'visibility-weekly' }, '/projects/p')).toEqual([{ label: 'Visibility', href: '/projects/p/visibility' }]);
  expect(leadsOf({ trigger: 'visibility-new-competitor' }, '/projects/p')).toEqual([{ label: 'Brand', href: '/projects/p/visibility/brand' }]);
  expect(leadsOf({ trigger: 'visibility-content-gap' }, '/projects/p')).toEqual([{ label: 'Sources', href: '/projects/p/visibility/sources' }]);
});

test('a written draft keeps the words of the old screen and leads to the mentions', () => {
  expect(kindLabel('pitch-drafted')).toBe('Draft ready');
  expect(headlineOf({ trigger: 'pitch-drafted' })).toBe('A draft is ready to read');
  expect(sourceOf({ trigger: 'pitch-drafted' })).toBe('Pitch draft');
  expect(kindNote('pitch-drafted')).toBe('Raised when an agent or Pinler writes a draft someone else wrote last, once per hand-over.');
  expect(leadsOf({ trigger: 'pitch-drafted' }, '/projects/p')).toEqual([{ label: 'Mentions', href: '/projects/p/mentions' }]);
  expect(iconOf({ trigger: 'pitch-drafted' })).toBe('message-square-quote');
});

test('a reply and a mention keep the words of the old screen and lead to the mentions', () => {
  expect(kindLabel('outreach-needs-you')).toBe('Reply needs you');
  expect(headlineOf({ trigger: 'outreach-needs-you' })).toBe('A reply needs you');
  expect(sourceOf({ trigger: 'outreach-needs-you' })).toBe('Outreach reply');
  expect(kindNote('outreach-needs-you')).toBe(
    'Raised when an agent records a reply that asks for money, a paid placement, a link back or a guest post.',
  );
  expect(leadsOf({ trigger: 'outreach-needs-you' }, '/projects/p')).toEqual([{ label: 'Mentions', href: '/projects/p/mentions' }]);
  expect(iconOf({ trigger: 'outreach-needs-you' })).toBe('message-square-quote');
  expect(kindLabel('mention-live')).toBe('Mention live');
  expect(headlineOf({ trigger: 'mention-live' })).toBe('A page now mentions this product');
  expect(sourceOf({ trigger: 'mention-live' })).toBe('Placement check');
  expect(kindNote('mention-live')).toBe("Raised when Pinler's daily read of an agreed thread's page finds the product named there.");
  expect(leadsOf({ trigger: 'mention-live' }, '/projects/p')).toEqual([{ label: 'Mentions', href: '/projects/p/mentions' }]);
  expect(iconOf({ trigger: 'mention-live' })).toBe('message-square-quote');
  expect(kindLabel('mention-removed')).toBe('Mention removed');
  expect(headlineOf({ trigger: 'mention-removed' })).toBe('A page no longer mentions this product');
  expect(sourceOf({ trigger: 'mention-removed' })).toBe('Placement check');
  expect(kindNote('mention-removed')).toBe("Raised when Pinler's daily read of a live mention's page finds the product gone.");
  expect(leadsOf({ trigger: 'mention-removed' }, '/projects/p')).toEqual([{ label: 'Mentions', href: '/projects/p/mentions' }]);
  expect(iconOf({ trigger: 'mention-removed' })).toBe('message-square-quote');
});

test('new destinations found by the weekly look lead to the submissions of the project', () => {
  expect(kindLabel('destinations-found')).toBe('New destinations found');
  expect(leadsOf({ trigger: 'destinations-found' }, '/projects/p')).toEqual([{ label: 'Submissions', href: '/projects/p/submissions' }]);
});

test('a badge that went away leads to the submissions of the project', () => {
  expect(kindLabel('link-back-missing')).toBe('Badge or link back missing');
  expect(leadsOf({ trigger: 'link-back-missing' }, '/projects/p')).toEqual([{ label: 'Submissions', href: '/projects/p/submissions' }]);
});

test('an alert shows the icon of the module that raised it, as the sidebar shows that module', () => {
  expect(iconOf({ trigger: 'visibility-ceiling' })).toBe('message-square');
  expect(iconOf({ trigger: 'page-left-index' })).toBe('chart-line');
  expect(iconOf({ trigger: 'destinations-found' })).toBe('send');
});

test('every kind has a name, a headline, a source and a note', () => {
  for (const kind of kinds) {
    for (const words of [kindLabel(kind), headlineOf({ trigger: kind }), sourceOf({ trigger: kind }), kindNote(kind)]) {
      expect(words, kind).not.toMatch(/^(kind|headline|source|note)\./);
      expect(words.length, kind).toBeGreaterThan(3);
    }
  }
});

test('an alert leads to the page of the module that raised it', () => {
  const base = '/projects/harbor-cafe';
  expect(leadsOf({ trigger: 'listing-removed' }, base)).toEqual([{ label: 'Submissions', href: `${base}/submissions` }]);
  expect(leadsOf({ trigger: 'submissions-weekly' }, base)).toEqual([{ label: 'Submissions', href: `${base}/submissions` }]);
  expect(leadsOf({ trigger: 'clicks-fell' }, base)).toEqual([{ label: 'Search performance', href: `${base}/site-data` }]);
  expect(leadsOf({ trigger: 'page-left-index' }, base)).toEqual([{ label: 'Indexing', href: `${base}/site-data/indexing` }]);
});

test('only a failed or held back delivery may be sent again', () => {
  expect(mayRetry({ delivery: 'failed' })).toBe(true);
  expect(mayRetry({ delivery: 'suppressed' })).toBe(true);
  for (const delivery of ['queued', 'delivering', 'delivered', 'partly-delivered'] as const) expect(mayRetry({ delivery })).toBe(false);
});

test('the state of a delivery reads as words', () => {
  expect(deliveryLabel('partly-delivered')).toBe('partly delivered');
  expect(deliveryLabel('delivered')).toBe('delivered');
});

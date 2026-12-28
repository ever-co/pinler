// SPDX-License-Identifier: Apache-2.0
// Made-up values for the small helpers of the web's submissions screens that no old test calls.

export const webSubmissionsFile = 'apps/web/src/lib/submissions.ts';

const reading = { value: 120, readAt: '2026-12-10', runId: 'run-1' };
export const siteFigures = [{ referringDomains: null, monthlyVisits: null }, { referringDomains: reading, monthlyVisits: null },
  { referringDomains: null, monthlyVisits: reading }, { referringDomains: reading, monthlyVisits: reading }];

export const destinations = [['curated-list', 'github-pull-request'], ['curated-list', 'github-issue'], ['registry', 'registry-api'],
  ['directory', 'web-form'], ['launch-platform', 'none'], ['launch-platform', 'web-form']].map(([kind, method]) => ({ kind, method }));

export const methods = ['github-pull-request', 'github-issue', 'web-form', 'registry-api', 'none'];

export const ruleLines = ['Rules: https://directory.example.com/rules', 'Rules:https://x.example.com', 'rules: https://x.example.com',
  ' Rules: https://x.example.com', 'Rules: ', 'Something else'];

export const badgeIds = ['0f1e2d3c-aaaa-bbbb-cccc-000000000000', '', '../x'];

export const states = ['draft', 'approved', 'sending', 'uncertain', 'needs_you', 'sent', 'accepted', 'listed', 'declined', 'failed',
  'skipped', 'withdrawn', 'removed'];

export const receipts = [{ kind: 'pull-request', url: 'https://github.com/a/b/pull/1', number: 1 }, { kind: 'issue', url: 'https://github.com/a/b/issues/2', number: 2 },
  { kind: 'form', url: 'https://directory.example.com/thanks' }, { kind: 'listing', url: 'https://directory.example.com/p/x' }];

const event = (kind, createdAt, detail = {}) => ({ kind, createdAt, detail });
export const eventLists = [
  [],
  [event('checked', '2026-12-14T09:00:00.000Z', { reason: 'comment', url: 'https://github.com/a/b/pull/1#issuecomment-1' }),
    event('checked', '2026-12-13T09:00:00.000Z', { reason: 'merged', url: 'https://github.com/a/b/pull/1' })],
  [event('sent', '2026-12-12T09:00:00.000Z'), event('checked', '2026-12-13T09:00:00.000Z', { reason: 5, url: null })],
  [event('approved', '2026-12-11T09:00:00.000Z'), event('sent', '2026-12-12T09:00:00.000Z'), event('sent', '2026-12-10T09:00:00.000Z')],
];

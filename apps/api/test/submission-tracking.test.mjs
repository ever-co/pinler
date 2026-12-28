import assert from 'node:assert/strict';
import { test } from 'node:test';
import { threadOutcome } from '../dist/submission-tracking.js';

const thread = (overrides = {}) => ({
  url: 'https://github.com/example-org/awesome-example/pull/7', open: true, merged: false, stateReason: null,
  author: 'maker', reviews: [], comments: [], ...overrides,
});
const comment = (login, createdAt, bot = false) => ({
  login, bot, createdAt, url: 'https://github.com/example-org/awesome-example/pull/7#issuecomment-' + createdAt.slice(11, 13),
});

test('a sent entry is accepted, declined, waiting or needs its author', () => {
  assert.deepEqual(threadOutcome('pull-request', thread({ open: false, merged: true })),
    { state: 'accepted', reason: 'merged', url: 'https://github.com/example-org/awesome-example/pull/7' });
  assert.equal(threadOutcome('pull-request', thread({ open: false })).state, 'declined');
  assert.equal(threadOutcome('issue', thread({ open: false, stateReason: 'completed' })).state, 'accepted');
  assert.equal(threadOutcome('issue', thread({ open: false, stateReason: 'not_planned' })).state, 'declined');
  assert.deepEqual(threadOutcome('pull-request', thread()), { state: 'sent', reason: null, url: thread().url });

  const asked = thread({ reviews: [{ login: 'keeper', state: 'CHANGES_REQUESTED', submittedAt: '2026-12-01T10:00:00Z' }] });
  assert.deepEqual([threadOutcome('pull-request', asked).state, threadOutcome('pull-request', asked).reason], ['needs_you', 'changes-requested']);
  const approvedLater = thread({ reviews: [{ login: 'keeper', state: 'APPROVED', submittedAt: '2026-12-02T10:00:00Z' },
    { login: 'keeper', state: 'CHANGES_REQUESTED', submittedAt: '2026-12-01T10:00:00Z' },
    { login: 'keeper', state: 'COMMENTED', submittedAt: '2026-12-03T10:00:00Z' }] });
  assert.equal(threadOutcome('pull-request', approvedLater).state, 'sent');

  const question = thread({ comments: [comment('maker', '2026-12-01T09:00:00Z'), comment('Keeper', '2026-12-01T11:00:00Z')] });
  assert.deepEqual(threadOutcome('pull-request', question),
    { state: 'needs_you', reason: 'comment', url: 'https://github.com/example-org/awesome-example/pull/7#issuecomment-11' });
  const answered = thread({ comments: [comment('keeper', '2026-12-01T11:00:00Z'), comment('Maker', '2026-12-01T12:00:00Z')] });
  assert.equal(threadOutcome('pull-request', answered).state, 'sent');
  const botOnly = thread({ comments: [comment('maker', '2026-12-01T09:00:00Z'), comment('lint-bot[bot]', '2026-12-01T13:00:00Z', true)] });
  assert.equal(threadOutcome('pull-request', botOnly).state, 'sent');
});

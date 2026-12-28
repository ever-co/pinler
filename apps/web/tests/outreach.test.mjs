import assert from 'node:assert/strict';
import test from 'node:test';
import {
  dueThreads, followUpSettingsLine, followUpsDueLine, preparedFollowUpsLine, outreachReportCounts, placementValue, settableState, threadBadge, threadLine,
} from '../src/lib/outreach.ts';

const thread = {
  id: 't1',
  prospectId: 'p1',
  prospect: { address: 'https://reviews.example.org/best-tools', host: 'reviews.example.org', title: 'Best tools' },
  openingPitchId: 'm1',
  recipient: 'editor@reviews.example.org',
  recipientName: null,
  subject: 'A tool for your list',
  targetUrl: 'https://example.com/',
  state: 'sent',
  reasons: [],
  followUpsSent: 0,
  followUpDue: false,
  followUpDueAt: '2026-12-14T09:00:00.000Z',
  readsAsNoAnswer: false,
  lastOutgoingAt: '2026-12-09T09:00:00.000Z',
  lastIncomingAt: null,
  note: null,
  revision: 1,
  createdAt: '2026-12-09T09:00:00.000Z',
  updatedAt: '2026-12-09T09:00:00.000Z',
};

test('a waiting thread says when its follow-up is due', () => {
  assert.equal(threadLine(thread), 'Waiting for their answer. A follow-up is due on 2026-12-14.');
  assert.equal(threadLine({ ...thread, followUpDue: true }), 'Waiting for their answer. A follow-up is due.');
  assert.equal(threadLine({ ...thread, followUpDueAt: null }), 'Waiting for their answer.');
  assert.equal(threadLine({ ...thread, followUpDueAt: null, readsAsNoAnswer: true }),
    'Waiting for their answer. The last follow-up got no answer either.');
});

test('an answered thread says what happened without follow-up dates', () => {
  assert.equal(threadLine({ ...thread, state: 'replied' }), 'They answered.');
  assert.equal(threadLine({ ...thread, state: 'needs-you' }),
    'They asked for something only you can decide. Answer them from your mail app.');
  assert.equal(threadLine({ ...thread, state: 'agreed', followUpDue: true }), 'They agreed. There is nothing more to send.');
  assert.equal(threadLine({ ...thread, state: 'live' }), 'Their page carries the mention.');
  assert.equal(threadLine({ ...thread, state: 'removed' }), 'Their page no longer carries the mention.');
  assert.equal(settableState('removed'), 'removed');
});

test('every state but redirected can be set from the screen', () => {
  assert.equal(settableState('needs-you'), 'needs-you');
  assert.equal(settableState('no-answer'), 'no-answer');
  assert.equal(settableState('redirected'), null);
});

test('the follow-up settings read as one line', () => {
  assert.equal(followUpSettingsLine({ days: 7, limit: 2 }),
    'A follow-up comes due after 7 days without an answer, at most 2 per thread.');
  assert.equal(followUpSettingsLine({ days: 5, limit: 0 }), 'Follow-ups are off.');
});

test('a sent pitch row names where its thread stands', () => {
  assert.equal(threadBadge(thread), 'Waiting for an answer');
  assert.equal(threadBadge({ ...thread, followUpDue: true }), 'Follow-up due');
  assert.equal(threadBadge({ ...thread, readsAsNoAnswer: true }), 'No answer to follow-ups');
  assert.equal(threadBadge({ ...thread, state: 'needs-you' }), 'Needs you');
});

test('the due follow-ups read as one line', () => {
  assert.equal(followUpsDueLine(1), '1 follow-up is due.');
  assert.equal(followUpsDueLine(3), '3 follow-ups are due.');
});

test('an empty placement field removes the page', () => {
  assert.equal(placementValue('  https://reviews.example.org/best-apps '), 'https://reviews.example.org/best-apps');
  assert.equal(placementValue('   '), null);
});

test('the outreach report counts threads per state, in the panel order, without empty states', () => {
  const lines = ['agreed', 'sent', 'agreed', 'no-answer'].map(state => ({ state }));
  assert.deepEqual(outreachReportCounts(lines), [
    { state: 'sent', count: 1 }, { state: 'agreed', count: 2 }, { state: 'no-answer', count: 1 }]);
  assert.deepEqual(outreachReportCounts([]), []);
});

test('only waiting threads with a follow-up due are prepared together', () => {
  const due = { ...thread, id: 't2', followUpDue: true };
  const answered = { ...thread, id: 't3', state: 'replied', followUpDue: true };
  assert.deepEqual(dueThreads([thread, due, answered]).map(item => item.id), ['t2']);
  assert.equal(preparedFollowUpsLine(1), 'Prepared 1 follow-up draft. Write it, then approve it.');
  assert.equal(preparedFollowUpsLine(3),
    'Prepared 3 follow-up drafts. Write each one, then approve them together under Approve several.');
});

// SPDX-License-Identifier: Apache-2.0
import type { OutreachReportLine, OutreachThread } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import {
  followUpSettingsLine,
  isFollowUpDue,
  outreachReportCounts,
  outreachReportRows,
  outreachReportTitle,
  placementValue,
  preparedFollowUpsLine,
  settableState,
  settableThreadStates,
  threadBadge,
  threadLine,
  threadStateLabel,
} from './outreach.ts';
import { mentionsTexts, text } from './texts/texts.ts';

beforeAll(() => mentionsTexts.load());

type Standing = Pick<OutreachThread, 'state' | 'followUpDue' | 'followUpDueAt' | 'readsAsNoAnswer'>;
const thread = (change: Partial<Standing>): Standing => ({
  state: 'sent',
  followUpDue: false,
  followUpDueAt: '2026-12-14T09:00:00.000Z',
  readsAsNoAnswer: false,
  ...change,
});

test('a waiting thread says when its follow-up is due', () => {
  expect(threadLine(thread({}))).toBe('Waiting for their answer. A follow-up is due on Dec 14, 2026.');
  expect(threadLine(thread({ followUpDue: true }))).toBe('Waiting for their answer. A follow-up is due.');
  expect(threadLine(thread({ followUpDueAt: null }))).toBe('Waiting for their answer.');
  expect(threadLine(thread({ followUpDueAt: null, readsAsNoAnswer: true }))).toBe(
    'Waiting for their answer. The last follow-up got no answer either.',
  );
});

test('an answered thread says what happened without follow-up dates', () => {
  expect(threadLine(thread({ state: 'replied' }))).toBe('They answered.');
  expect(threadLine(thread({ state: 'needs-you' }))).toBe('They asked for something only you can decide. Answer them from your mail app.');
  expect(threadLine(thread({ state: 'agreed', followUpDue: true }))).toBe('They agreed. There is nothing more to send.');
  expect(threadLine(thread({ state: 'live' }))).toBe('Their page carries the mention.');
  expect(threadLine(thread({ state: 'removed' }))).toBe('Their page no longer carries the mention.');
  expect(threadLine(thread({ state: 'declined' }))).toBe('They declined.');
  expect(threadLine(thread({ state: 'no-answer' }))).toBe('No answer came.');
});

test('every state but redirected can be set from the screen', () => {
  expect(['needs-you', 'no-answer', 'removed'].map(settableState)).toEqual(['needs-you', 'no-answer', 'removed']);
  expect(settableState('redirected')).toBeUndefined();
});

test('every state of a thread goes by its name', () => {
  expect([...settableThreadStates, 'redirected' as const].map(threadStateLabel)).toEqual([
    'Waiting for an answer',
    'They answered',
    'Needs you',
    'Agreed',
    'Live',
    'Removed',
    'Declined',
    'No answer',
    'Redirected',
  ]);
});

test('the follow-up settings read as one line', () => {
  expect(followUpSettingsLine({ days: 7, limit: 2 })).toBe('A follow-up comes due after 7 days without an answer, at most 2 per thread.');
  expect(followUpSettingsLine({ days: 5, limit: 0 })).toBe('Follow-ups are off.');
});

test('a sent pitch row names where its thread stands', () => {
  expect(threadBadge(thread({}))).toBe('Waiting for an answer');
  expect(threadBadge(thread({ followUpDue: true }))).toBe('Follow-up due');
  expect(threadBadge(thread({ readsAsNoAnswer: true }))).toBe('No answer to follow-ups');
  expect(threadBadge(thread({ state: 'needs-you' }))).toBe('Needs you');
});

test('the due follow-ups read as one line', () => {
  expect(text('followUpsDue', { count: 1 })).toBe('1 follow-up is due.');
  expect(text('followUpsDue', { count: 3 })).toBe('3 follow-ups are due.');
});

test('only waiting threads with a follow-up due are prepared together', () => {
  const threads = [thread({}), thread({ followUpDue: true }), thread({ state: 'replied', followUpDue: true })];
  expect(threads.map(isFollowUpDue)).toEqual([false, true, false]);
  expect(preparedFollowUpsLine(1)).toBe('Prepared 1 follow-up draft. Write it, then approve it.');
  expect(preparedFollowUpsLine(3)).toBe(
    'Prepared 3 follow-up drafts. Write each one, then approve them together under Approve several.',
  );
});

test('an empty placement field removes the page', () => {
  expect(placementValue('  https://reviews.example.org/best-apps ')).toBe('https://reviews.example.org/best-apps');
  expect(placementValue('   ')).toBeNull();
});

test('the outreach report counts threads per state, in the panel order, without empty states', () => {
  const states = ['agreed', 'sent', 'agreed', 'no-answer'] as const;
  expect(outreachReportCounts(states.map((state) => ({ state })))).toEqual([
    { state: 'sent', count: 1 },
    { state: 'agreed', count: 2 },
    { state: 'no-answer', count: 1 },
  ]);
  expect(outreachReportCounts([])).toEqual([]);
});

test('the outreach report carries the name of the product once a profile has one', () => {
  expect(outreachReportTitle('Slotwise')).toBe('Slotwise outreach report');
  expect(outreachReportTitle(undefined)).toBe('Outreach report');
});

test('the outreach report has one line per thread with a readable state', () => {
  const line: OutreachReportLine = {
    threadId: 't1',
    prospectId: 'p1',
    page: 'https://blog.example.org/best-booking',
    host: 'blog.example.org',
    title: '=Best booking apps',
    recipient: 'editor@blog.example.org',
    state: 'needs-you',
    sentAt: '2026-12-01T09:00:00.000Z',
    followUpsSent: 1,
    lastReplyAt: null,
    placementUrl: null,
    placementCheckedAt: '2026-12-02T09:00:00.000Z',
    placementProblem: 'The page is gone.',
    updatedAt: '2026-12-03T09:00:00.000Z',
  };
  const [header, row] = outreachReportRows([line]);
  expect(header).toEqual([
    'page',
    'title',
    'recipient',
    'state',
    'sent_at',
    'follow_ups_sent',
    'last_reply_at',
    'placement_url',
    'placement_checked_at',
    'placement_problem',
    'updated_at',
    'thread_id',
  ]);
  expect(row).toEqual([
    'https://blog.example.org/best-booking',
    '=Best booking apps',
    'editor@blog.example.org',
    'needs you',
    '2026-12-01T09:00:00.000Z',
    1,
    null,
    null,
    '2026-12-02T09:00:00.000Z',
    'The page is gone.',
    '2026-12-03T09:00:00.000Z',
    't1',
  ]);
});

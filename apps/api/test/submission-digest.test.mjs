import assert from 'node:assert/strict';
import { test } from 'node:test';
import { weekChanges } from '../dist/submission-digest.js';

const day = n => new Date(Date.UTC(2026, 11, n, 9));
const since = day(1);

test('a week lists each entry whose state changed in it, once, with its state before', () => {
  const events = [
    { submissionId: 'listed', state: 'draft', createdAt: day(1) },
    { submissionId: 'listed', state: 'sent', createdAt: day(1) },
    { submissionId: 'listed', state: 'listed', createdAt: day(3) },
    { submissionId: 'new', state: 'draft', createdAt: day(2) },
    { submissionId: 'new', state: 'approved', createdAt: day(2) },
    { submissionId: 'new', state: 'sent', createdAt: day(4) },
    { submissionId: 'back', state: 'listed', createdAt: day(1) },
    { submissionId: 'back', state: 'removed', createdAt: day(5) },
    { submissionId: 'back', state: 'listed', createdAt: day(6) },
  ];
  assert.deepEqual(weekChanges(events, since), [
    { submissionId: 'listed', from: 'sent', to: 'listed' },
    { submissionId: 'new', from: null, to: 'sent' },
  ]);
});

test('drafts, approvals and withdrawals are not news', () => {
  const events = [
    { submissionId: 'draft', state: 'draft', createdAt: day(2) },
    { submissionId: 'approved', state: 'draft', createdAt: day(1) },
    { submissionId: 'approved', state: 'approved', createdAt: day(2) },
    { submissionId: 'withdrawn', state: 'needs_you', createdAt: day(1) },
    { submissionId: 'withdrawn', state: 'withdrawn', createdAt: day(3) },
  ];
  assert.deepEqual(weekChanges(events, since), []);
});

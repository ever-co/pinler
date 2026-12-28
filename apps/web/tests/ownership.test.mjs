import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ownershipPath, ownershipSummary } from '../src/lib/ownership.ts';

const base = { domain: 'slotwise.example.com', token: 't', record: { type: 'TXT', host: 'slotwise.example.com', value: 'v' },
  metaTag: '<meta>', verified: false, method: null, verifiedAt: null, checkedAt: null, problems: [] };

test('the ownership path belongs to the project', () => {
  assert.equal(ownershipPath('p1'), 'projects/p1/ownership');
});

test('the summary says how ownership was proven, or what the last check found', () => {
  assert.equal(ownershipSummary(base), 'Prove you run slotwise.example.com with one of these, then check.');
  assert.equal(ownershipSummary({ ...base, checkedAt: '2026-12-08T09:00:00.000Z', problems: ['a', 'b'] }),
    'The last check, on Dec 8, 2026, found neither proof.');
  assert.equal(ownershipSummary({ ...base, verified: true, method: 'dns', verifiedAt: '2026-12-08T09:00:00.000Z',
    checkedAt: '2026-12-08T09:00:00.000Z' }), 'You proved you run slotwise.example.com with a DNS record, on Dec 8, 2026.');
  assert.equal(ownershipSummary({ ...base, verified: true, method: 'meta', verifiedAt: '2026-12-08T09:00:00.000Z' }),
    'You proved you run slotwise.example.com with a meta tag on its home page, on Dec 8, 2026.');
});

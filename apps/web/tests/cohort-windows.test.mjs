import assert from 'node:assert/strict';
import test from 'node:test';
import { recentWindows, validateWindows } from '../src/lib/answer-cohorts.ts';

test('default weeks use complete UTC days across calendar boundaries', () => {
  assert.deepEqual(recentWindows(new Date('2026-01-03T01:00:00+01:00')), {
    baselineFrom: '2025-12-20',
    baselineTo: '2025-12-26',
    currentFrom: '2025-12-27',
    currentTo: '2026-01-02'
  });
});
test('rejects nonexistent dates, reversed, overlapping and oversized inclusive windows', () => {
  const dates = {
    baselineFrom: '2024-01-01',
    baselineTo: '2024-12-30',
    currentFrom: '2025-01-01',
    currentTo: '2025-01-01'
  };
  assert.equal(validateWindows(dates), undefined);
  for (const change of [
    { baselineTo: '2024-02-30' },
    { baselineTo: '2024-12-31' },
    { currentFrom: '2025-01-02' },
    { currentFrom: dates.baselineTo },
    { currentFrom: '' }
  ])
    assert.ok(validateWindows({ ...dates, ...change }));
});

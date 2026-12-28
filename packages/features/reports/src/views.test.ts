// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { goneFrom, settingsOf } from './views.ts';

const baseline = { id: 'a1', createdAt: '2026-12-01T09:00:00.000Z', series: 'shop' };
const filters = { from: '2026-12-01', baselineId: 'a1', currentId: 'a2', offset: 20 };

test('a view opens its report without the audit that is gone', () => {
  const view = { filters, selections: { baseline } };
  expect(goneFrom(view)).toEqual(['currentId']);
  expect(settingsOf(view)).toEqual({ from: '2026-12-01', baselineId: 'a1', offset: 20 });
});

test('a view keeps every filter while its audits are there', () => {
  const whole = { filters, selections: { baseline, current: { ...baseline, id: 'a2' } } };
  expect(goneFrom(whole)).toEqual([]);
  expect(settingsOf(whole)).toEqual(filters);
  // A list leaves the audits out, which says nothing of them.
  expect(goneFrom({ filters })).toEqual([]);
  const windows = { baselineFrom: '2025-01-01', baselineTo: '2025-01-31', currentFrom: '2025-02-01', currentTo: '2025-02-28' };
  expect(settingsOf({ filters: windows, selections: {} })).toEqual(windows);
});

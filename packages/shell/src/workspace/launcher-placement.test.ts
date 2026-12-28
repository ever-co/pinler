// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { effectivePlacement, launcherPlacements } from './launcher-placement.ts';

test('a narrow screen keeps the launcher in the sidebar, a wide one where the person put it', () => {
  for (const placement of launcherPlacements) {
    expect(effectivePlacement(placement, false)).toBe('sidebar');
    expect(effectivePlacement(placement, true)).toBe(placement);
  }
});

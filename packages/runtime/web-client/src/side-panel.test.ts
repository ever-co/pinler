// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { sidePanelCookies, sidePanelIn } from './side-panel.ts';

test('a choice is kept for a year and read back, and a value that is none is left out', () => {
  const kept = sidePanelCookies({ place: 'right', width: 448 }, true);
  expect(kept).toEqual([
    'pinler_panel=right; Path=/; Max-Age=31536000; SameSite=Lax; Secure',
    'pinler_panel_width=448; Path=/; Max-Age=31536000; SameSite=Lax; Secure',
  ]);
  const cookies = kept.map((one) => one.split(';')[0]).join('; ');
  expect(sidePanelIn(cookies)).toEqual({ place: 'right', width: 448 });
  expect(sidePanelIn('pinler_panel=middle; pinler_panel_width=wide')).toEqual({});
  expect(sidePanelCookies({ place: 'left' }, false)).toEqual(['pinler_panel=left; Path=/; Max-Age=31536000; SameSite=Lax']);
});

test('the width cookie is not taken for the place cookie it begins like', () => {
  expect(sidePanelIn('pinler_panel_width=480')).toEqual({ width: 480 });
});

// SPDX-License-Identifier: Apache-2.0
import { areaOrder, homeSection, tabOrder } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { areaTexts } from './areas.ts';

// Written out, so a name that changes shows here. The order is that of the menu.
const names = [
  'Home',
  'Inbox',
  'Alerts',
  'Reports',
  'Research',
  'Keywords',
  'AI answers',
  'Search and visits',
  'Site health',
  'Competitors',
  'Local',
  'People',
  'Segments',
  'Audiences',
  'Signals',
  'Campaigns',
  'Automation',
  'Content',
  'Mentions',
  'Submissions',
  'Press',
  'Ads',
  'Delivery',
  'Connections',
  'Toolbox',
  'Project settings',
];

test('the menu calls its areas by these names, each by one of its own', () => {
  expect(areaOrder.map((area) => areaTexts[area].name)).toEqual(names);
  expect(new Set(names).size).toBe(names.length);
});

test('two tabs of one area never share a name', () => {
  for (const area of areaOrder) {
    const tabs = Object.values<{ name: string }>(areaTexts[area].tabs).map(({ name }) => name);
    expect(new Set(tabs).size, area).toBe(tabOrder[area].length);
  }
});

test('a purpose is one short sentence', () => {
  for (const area of areaOrder) expect(areaTexts[area].purpose, area).toMatch(/^[A-Z][^.]{10,80}\.$/);
});

const hasWord = (word: string) => areaOrder.filter((area) => areaTexts[area].words?.includes(word));

test.each([
  [homeSection, 'home'],
  ['visibility', 'answers'],
  ['audit history', 'health'],
  ['providers', 'connections'],
])('the old name "%s" finds its area', (word, area) => {
  expect(hasWord(word)).toEqual([area]);
});

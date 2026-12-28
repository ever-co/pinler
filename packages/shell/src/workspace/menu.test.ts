// SPDX-License-Identifier: Apache-2.0
import { type AreaId, areaGroups, type PlacedArea, type PlacedTab } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { foldsFrom } from './kept.ts';
import { menuOf } from './menu.ts';

/** An area with one page. The menu reads nothing else of a tab. */
const areaWith = (id: AreaId, address = `/${id}`): PlacedArea => {
  const group = areaGroups.find(({ areas }) => (areas as readonly AreaId[]).includes(id));
  return { id, group: group?.id ?? 'start', tabs: [{ address } as PlacedTab] };
};
const today = (
  ['home', 'alerts', 'reports', 'research', 'answers', 'visits', 'health', 'content', 'mentions', 'submissions', 'press', 'connections', 'toolbox'] as const
).map((id) => areaWith(id));
const short = [areaWith('home'), areaWith('research'), areaWith('connections'), areaWith('toolbox')];

const names = (groups: ReturnType<typeof menuOf>) => groups.map(({ name, entries }) => [name, ...entries.map((entry) => entry.name)]);
const folded = (groups: ReturnType<typeof menuOf>) => groups.filter(({ isFolded }) => isFolded).map(({ id }) => id);

test('the areas stand in their groups, and a group nobody fills is not there', () => {
  expect(names(menuOf(today, 'home', {}))).toEqual([
    [undefined, 'Home', 'Alerts', 'Reports'],
    ['Research', 'Research', 'AI answers', 'Search and visits', 'Site health'],
    ['Reach', 'Content', 'Mentions', 'Submissions', 'Press'],
    ['Tools and set-up', 'Connections', 'Toolbox'],
  ]);
});

test('an entry leads to the first page of its area', () => {
  const [group] = menuOf([areaWith('health', '/audit-history')], undefined, {});
  expect(group?.entries).toEqual([{ id: 'health', name: 'Site health', address: '/audit-history' }]);
});

test.each([
  { what: 'a long menu starts with its last group folded', areas: today, open: 'home', folds: {}, expected: ['setup'] },
  { what: 'a short menu starts open', areas: short, open: 'home', folds: {}, expected: [] },
  { what: 'the group of the open page is open', areas: today, open: 'toolbox', folds: { setup: true }, expected: [] },
  { what: 'a person folds a group', areas: today, open: 'home', folds: { research: true }, expected: ['research', 'setup'] },
  { what: 'a person opens a group', areas: today, open: 'home', folds: { setup: false }, expected: [] },
  { what: 'the first group never folds', areas: short, open: 'research', folds: { start: true }, expected: [] },
] as const)('$what', ({ areas, open, folds, expected }) => {
  expect(folded(menuOf(areas, open, folds))).toEqual(expected);
});

test('what the browser kept is read, and anything else folds nothing', () => {
  expect(foldsFrom('{"research":true,"setup":false}')).toEqual({ research: true, setup: false });
  expect(foldsFrom('{"research":"yes","gone":true}')).toEqual({});
  expect(foldsFrom('[1]')).toEqual({});
  expect(foldsFrom('{')).toEqual({});
  expect(foldsFrom(null)).toEqual({});
});

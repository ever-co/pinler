// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import written from '../../../../contracts/areas/areas.json';
import { areaGroups, areaOrder, moduleAreas, tabOrder, tabsUnderMore } from './positions.ts';

interface AreaList {
  groups: string[];
  areas: { id: string; group: string; modules: string[] }[];
  always: string[];
  answers: { id: string; areas: string[] }[];
  today: string[];
}
const list: AreaList = written;

test('the list the server reads names the same areas in the same groups and order', () => {
  expect(list.groups).toEqual(areaGroups.map(({ id }) => id));
  const places = areaGroups.flatMap(({ id: group, areas }) => areas.map((id) => ({ id, group })));
  expect(list.areas.map(({ id, group }) => ({ id, group }))).toEqual(places);
  const named = [...list.always, ...list.today, ...list.answers.flatMap(({ areas }) => areas)];
  expect(named.filter((area) => !(areaOrder as readonly string[]).includes(area))).toEqual([]);
});

test('the areas of today are those with a tab, so a project that exists misses no page', () => {
  const withTabs = areaOrder.filter((area) => tabOrder[area].length > 0);
  expect(areaOrder.filter((area) => list.today.includes(area))).toEqual(withTabs);
});

test('each module that fills an area counts to one it fills', () => {
  const filled = list.areas.flatMap(({ id, modules }) => modules.map((module) => ({ id, module })));
  expect(Object.keys(moduleAreas).sort()).toEqual([...new Set(filled.map(({ module }) => module))].sort());
  for (const [module, area] of Object.entries(moduleAreas)) expect(filled).toContainEqual({ id: area, module });
});

test('the menu stays short: groups, areas in a group and tabs in a row', () => {
  const [, ...labelled] = areaGroups;
  expect(labelled.length).toBeLessThanOrEqual(4);
  for (const { id, areas } of areaGroups) expect(areas.length, id).toBeLessThanOrEqual(7);
  const underMore: Partial<Record<string, readonly string[]>> = tabsUnderMore;
  for (const area of areaOrder) {
    const inRow = tabOrder[area].filter((tab) => !underMore[area]?.includes(tab));
    expect(inRow.length, area).toBeLessThanOrEqual(7);
  }
});

/** Every choice of at least one answer. */
const choices = list.answers.reduce<AreaList['answers'][]>(
  (sets, answer) => [...sets, ...sets.map((set) => [...set, answer])],
  [[]],
).filter((set) => set.length > 0);

test('the first menu holds at most 18 areas, whatever a person answers', () => {
  expect(choices).toHaveLength(15);
  for (const chosen of choices) {
    const areas = new Set([...list.always, ...chosen.flatMap((answer) => answer.areas)]);
    expect(areas.size, chosen.map(({ id }) => id).join(' and ')).toBeLessThanOrEqual(18);
  }
});

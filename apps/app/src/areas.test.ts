// SPDX-License-Identifier: Apache-2.0
import { readFileSync } from 'node:fs';
import { compose, type Feature, tabOrder } from '@ever-pinler/contract-feature';
import { tabRowOf } from '@ever-pinler/shell/tab-row';
import { expect, test } from 'vitest';
import { features, readTestFeatures } from './features.ts';

const tabsOf = (all: readonly Feature[]) => compose(all).areas.flatMap((area) => area.tabs);

test('the areas of a test build hold every page of today', async () => {
  const { areas } = compose(await readTestFeatures());
  expect(areas.map(({ id, tabs }) => [id, ...tabs.map(({ address }) => address)])).toEqual(
    expect.arrayContaining([
      ['home', '/overview', '/actions'],
      ['alerts', '/alerts'],
      ['reports', '/reports', '/agency-reports'],
      ['research', '/research', '/runs', '/briefs', '/watchlist', '/schedules', '/saved-views'],
      ['content', '/content'],
      ['mentions', '/mentions'],
      ['press', '/press'],
      ['connections', '/providers'],
    ]),
  );
});

test('each page of an area with several tabs stands under their row, apart from the one that starts an audit', () => {
  const { areas, routes } = compose(features);
  const sections = routes.flatMap(({ entry }) => (entry.frame === 'workspace' && entry.section ? [entry] : []));
  const areaOf = (section: string) => areas.find(({ tabs }) => tabs.some(({ entry }) => entry.section === section));
  const inARow = sections.filter(({ section }) => (areaOf(section)?.tabs.length ?? 0) > 1);
  expect(inARow.length).toBeGreaterThan(30);
  const without = inARow.filter((route) => tabRowOf(areas, route) === undefined);
  expect(without.map(({ path }) => path)).toEqual(['/projects/:project/audit-history/new']);
});

interface AreaList {
  areas: { id: string; modules: string[] }[];
  today: string[];
}
const list: AreaList = JSON.parse(readFileSync(new URL('../../../contracts/areas/areas.json', import.meta.url), 'utf8'));

test('a project that exists has each area with a page', async () => {
  for (const { id } of compose(await readTestFeatures()).areas) expect(list.today).toContain(id);
});

test('the list of the server names the modules behind the pages of each area', () => {
  const modules = new Map(list.areas.map((area) => [area.id, area.modules]));
  for (const { feature, entry } of tabsOf(features)) {
    expect(tabOrder[entry.area]).toContain(entry.tab);
    const needs = [...(feature.needs ?? [])];
    expect(modules.get(entry.area), `${feature.id} fills ${entry.area}`).toEqual(expect.arrayContaining(needs));
  }
});

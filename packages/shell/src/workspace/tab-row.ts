// SPDX-License-Identifier: Apache-2.0
import { type AreaId, type PlacedArea, type PlacedTab, type SectionRoute, tabsUnderMore } from '@ever-pinler/contract-feature';
import { areaOf } from './crumb.ts';

/** The tabs that stand above the open page. */
export interface TabRow {
  area: AreaId;
  open: PlacedTab;
  tabs: readonly PlacedTab[];
  /** Those of the menu at the end of the row. */
  more: readonly PlacedTab[];
}

const underMore: { readonly [Area in AreaId]?: readonly string[] } = tabsUnderMore;

/**
 * The tab a page stands for: the one it is or marks. A page that says neither stands for the only tab of its section, as
 * one run does for the history of the runs.
 */
function openTab({ tabs }: PlacedArea, route: SectionRoute): PlacedTab | undefined {
  if (route.marks !== undefined) return tabs.find(({ entry }) => entry.tab === route.marks);
  const own = tabs.filter(({ entry }) => entry.section === route.section);
  return own.find(({ address }) => route.path === `/projects/:project${address}`) ?? (own.length === 1 ? own[0] : undefined);
}

/**
 * The row above a page: the tabs of its area, whichever features they come from, in the order of the contract. Nothing
 * for a page that stands for no tab, and for an area with a single one. `built` are the areas with every tab, where
 * `areas` has only those a person may open: a page that refuses them stands for its own tab and for no other.
 */
export function tabRowOf(areas: readonly PlacedArea[], route: SectionRoute, built = areas): TabRow | undefined {
  const whole = areaOf(built, route.section);
  const open = whole && openTab(whole, route);
  const area = areas.find(({ id }) => id === whole?.id);
  if (!area || !open || area.tabs.length < 2) return undefined;
  const isRare = ({ entry }: PlacedTab) => underMore[area.id]?.includes(entry.tab) ?? false;
  return { area: area.id, open, tabs: area.tabs.filter((tab) => !isRare(tab)), more: area.tabs.filter(isRare) };
}

/** Where a tab leads from the open address: with the parts after `?` that it keeps, and without the others. */
export function tabAddress(base: string, { entry, address }: PlacedTab, search: string): string {
  const open = new URLSearchParams(search);
  const kept = new URLSearchParams();
  for (const name of entry.keeps ?? []) {
    const value = open.get(name);
    if (value) kept.set(name, value);
  }
  const query = kept.toString();
  return `${base}${address}${query ? `?${query}` : ''}`;
}

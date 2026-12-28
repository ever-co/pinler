// SPDX-License-Identifier: Apache-2.0
import { type PlacedArea, tabOrder } from '@ever-pinler/contract-feature';
import { areaTexts, tabName } from '../texts/areas.ts';

/** One link of the way to the open page. */
export interface Step {
  name: string;
  href: string;
}

export interface OpenPage {
  /** The section the page stands in, or the one it marks in the menu. */
  section: string | undefined;
  /** The address of its route, which says whether the page is a tab. */
  path: string;
  title: string;
  /** The address the browser shows. */
  address: string;
}

/** The area a section of a project stands in. Nothing for a page that is in no area. */
export function areaOf(areas: readonly PlacedArea[], section: string | undefined): PlacedArea | undefined {
  return areas.find(({ tabs }) => tabs.some(({ entry }) => entry.section === section));
}

/**
 * What a person calls the part a page belongs to: the area, where the section opens it, and otherwise the tab of the
 * section. A page deep in the section would name only itself. Nothing for a page that is in no area.
 */
export function partName(areas: readonly PlacedArea[], section: string | undefined): string | undefined {
  const area = areaOf(areas, section);
  const own = area?.tabs.find(({ entry }) => entry.section === section);
  if (!area || !own) return undefined;
  const [first]: readonly string[] = tabOrder[area.id];
  return own.entry.tab === first ? areaTexts[area.id].name : tabName(own.entry.area, own.entry.tab);
}

/**
 * What stands behind the project in the line above a page: its area, then the page. The page an area opens with adds
 * nothing to the name of the area, so it is left out. A tab has its short name there, any other page its title.
 */
export function stepsTo(areas: readonly PlacedArea[], base: string, page: OpenPage): Step[] {
  const area = areaOf(areas, page.section);
  const first = area?.tabs[0];
  if (!area || !first) return [{ name: page.title, href: page.address }];
  const start: Step = { name: areaTexts[area.id].name, href: `${base}${first.address}` };
  const tab = area.tabs.find(({ address }) => page.path === `/projects/:project${address}`);
  if (tab === first) return [start];
  return [start, { name: tab ? tabName(tab.entry.area, tab.entry.tab) : page.title, href: page.address }];
}

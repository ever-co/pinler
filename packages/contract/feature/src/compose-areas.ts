// SPDX-License-Identifier: Apache-2.0
import type { AreaEntry, PlacedArea, PlacedTab } from './areas.ts';
import type { Feature } from './feature.ts';
import { areaGroups, tabOrder } from './positions.ts';
import { refuse, type Take } from './refuse.ts';
import type { FeatureRoute, SectionRoute } from './routes.ts';

const nameOf = ({ area, tab }: AreaEntry) => `${area}/${tab}`;

const addressOf = ({ section, path }: AreaEntry) => `/${section}${path ?? ''}`;

/** The page a tab opens. */
const pageOf = (feature: Feature, entry: AreaEntry) =>
  feature.routes?.find(({ section, path }) => section === entry.section && path === `/projects/:project${addressOf(entry)}`);

function toTab(feature: Feature, entry: AreaEntry): PlacedTab {
  const when = pageOf(feature, entry)?.when;
  return { feature, entry, address: addressOf(entry), ...(when && { when }) };
}

/** What a feature puts into the areas. */
const tabsOf = (feature: Feature) => (feature.navigation ?? []).map((entry) => toTab(feature, entry));

function checkPlace(feature: Feature, { area, tab }: AreaEntry) {
  if (!Object.hasOwn(tabOrder, area)) refuse(feature, `the menu has no area "${area}".`);
  if (!tab) refuse(feature, `its entry in the area "${area}" names no tab.`);
  const tabs: readonly string[] = tabOrder[area];
  if (!tabs.includes(tab)) refuse(feature, `the area "${area}" has no tab "${tab}".`);
}

/** A tab is a link, so its page is one of the feature, at an address without a part that changes. */
function checkPage(feature: Feature, entry: AreaEntry) {
  const opens = `its tab "${nameOf(entry)}" opens "/projects/:project${addressOf(entry)}"`;
  if (entry.path?.includes(':')) refuse(feature, `${opens}, and a tab cannot fill the part that changes.`);
  if (!pageOf(feature, entry)) refuse(feature, `${opens}, and it has no such page.`);
}

/** The address says which area is open, so the pages of one section stand in one area. */
function checkSections(feature: Feature, tabs: readonly PlacedTab[]) {
  const areas = new Map<string, string>();
  for (const { entry } of tabs) {
    const area = areas.get(entry.section) ?? entry.area;
    if (area !== entry.area) {
      refuse(feature, `its section "${entry.section}" stands in the areas "${area}" and "${entry.area}".`);
    }
    areas.set(entry.section, area);
  }
}

const isInSection = (route: FeatureRoute): route is SectionRoute => route.section !== undefined;

/** A page that marks a tab marks one that its own feature fills, in the area of its section. */
function checkMarks(feature: Feature, tabs: readonly PlacedTab[]) {
  for (const { section, path, marks } of (feature.routes ?? []).filter(isInSection)) {
    if (marks === undefined) continue;
    const area = tabs.find(({ entry }) => entry.section === section)?.entry.area;
    const isThere = tabs.some(({ entry }) => entry.area === area && entry.tab === marks);
    if (!isThere) refuse(feature, `the page "${path}" marks the tab "${marks}", and it fills no such tab in its area.`);
  }
}

/** Checks the tabs of one feature and takes them. The feature's sections are checked before. */
export function checkAreas(feature: Feature, takeTab: Take) {
  for (const entry of feature.navigation ?? []) {
    checkPlace(feature, entry);
    checkPage(feature, entry);
  }
  const tabs = tabsOf(feature);
  checkSections(feature, tabs);
  checkMarks(feature, tabs);
  for (const { entry } of tabs) takeTab(nameOf(entry), feature);
}

/** The areas somebody fills, and their tabs, in the order of the contract. */
export function areasOf(features: readonly Feature[]): PlacedArea[] {
  const tabs = features.flatMap(tabsOf);
  return areaGroups.flatMap((group) =>
    group.areas.flatMap((id): PlacedArea[] => {
      const order: readonly string[] = tabOrder[id];
      const own = tabs.filter(({ entry }) => entry.area === id);
      if (own.length === 0) return [];
      own.sort((one, other) => order.indexOf(one.entry.tab) - order.indexOf(other.entry.tab));
      return [{ id, group: group.id, tabs: own }];
    }),
  );
}

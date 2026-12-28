// SPDX-License-Identifier: Apache-2.0
// The pages the search can open: every page of every area this installation has, and the pages of the workspace. A page
// that does not simply open says why, and it opens all the same, since the page itself says what to do about it.
import {
  allows,
  type Composition,
  type Condition,
  type Feature,
  type FeatureRoute,
  labelOf,
  missingRole,
  type PlacedArea,
  type PlacedTab,
  type Viewer,
} from '@ever-pinler/contract-feature';
import { settingsPath } from '../addresses.ts';
import { sectionOf } from '../place.ts';
import { areaTexts, tabName } from '../texts/areas.ts';
import { iconOf } from './area-icons.ts';
import { areaOf } from './crumb.ts';
import type { PaletteItem, PaletteState } from './palette-search.ts';
import { startsHere } from './starts-here.ts';

export interface PlacesOf {
  /** Everything the installation has, with what the workspace switched off. */
  installed: Composition;
  /** What is switched on. */
  on: Composition;
  viewer: Viewer;
}

const projectPath = '/projects/:project';

/** Why a page does not simply open, or that this person hears nothing of it. */
function stateOf({ on, viewer }: PlacesOf, feature: Feature, when: Condition | undefined): PaletteState | 'hidden' | undefined {
  const role = missingRole(when, viewer);
  if (role) return role === 'owner' ? 'onlyOwners' : 'onlyEditors';
  if (!allows(when, viewer)) return 'hidden';
  return on.features.includes(feature) ? undefined : 'offWorkspace';
}

/** One item, unless this person hears nothing of it. */
function placed(of: PlacesOf, feature: Feature, when: Condition | undefined, item: PaletteItem): PaletteItem[] {
  const state = stateOf(of, feature, when);
  if (state === 'hidden') return [];
  return [state ? { ...item, state } : item];
}

const routeAt = (feature: Feature, address: string): FeatureRoute | undefined =>
  feature.routes?.find(({ path }) => path === `${projectPath}${address}`);

/** The tab the area opens with for this person: the first that simply opens, or the first they hear of. */
function firstTab(of: PlacesOf, { tabs }: PlacedArea): PlacedTab | undefined {
  const stateOfTab = ({ feature, address }: PlacedTab) => stateOf(of, feature, routeAt(feature, address)?.when);
  return tabs.find((tab) => stateOfTab(tab) === undefined) ?? tabs.find((tab) => stateOfTab(tab) !== 'hidden');
}

/** A tab under its name in the row. The first one is the area, and its own name finds it too. */
function tabItem(of: PlacesOf, area: PlacedArea, tab: PlacedTab, base: string): PaletteItem[] {
  const { name, words = [] } = areaTexts[area.id];
  const { feature, entry, address } = tab;
  const route = routeAt(feature, address);
  const own = tabName(entry.area, entry.tab);
  const title = route ? labelOf(feature, route.title) : own;
  const isFirst = tab === firstTab(of, area);
  return placed(of, feature, route?.when, {
    id: `area-${area.id}-${entry.tab}`,
    group: 'sections',
    label: isFirst ? name : own,
    hint: isFirst ? undefined : name,
    words: isFirst ? [...words, own, title] : [title],
    href: `${base}${address}`,
    icon: iconOf(area.id),
  });
}

/** The pages of a section that are no tab and stand at one address of their own. */
function pagesBelow(of: PlacesOf, area: PlacedArea, base: string): PaletteItem[] {
  const isTab = (address: string) => area.tabs.some((tab) => tab.address === address);
  return of.installed.routes.flatMap(({ feature, entry }) => {
    if (!sectionOf(entry) || areaOf([area], entry.section) === undefined) return [];
    const address = entry.path.slice(projectPath.length);
    if (address.includes(':') || isTab(address)) return [];
    return placed(of, feature, entry.when, {
      id: `page-${address}`,
      group: 'sections',
      label: labelOf(feature, entry.title),
      hint: areaTexts[area.id].name,
      href: `${base}${address}`,
      icon: iconOf(area.id),
    });
  });
}

/** The pages of the open project, area by area. */
export function projectPlaces(of: PlacesOf, base: string): PaletteItem[] {
  return of.installed.areas.flatMap((area) => [
    ...area.tabs.flatMap((tab) => tabItem(of, area, tab, base)),
    ...pagesBelow(of, area, base),
  ]);
}

/** The pages of the workspace that the menu at the foot has, and the sections of its settings after them. */
export function workspacePlaces(of: PlacesOf, settings: string): PaletteItem[] {
  const links = of.installed.accountLinks.flatMap(({ feature, entry }) =>
    placed(of, feature, entry.when, {
      id: `page-${entry.to}`,
      group: 'workspace',
      label: labelOf(feature, entry.label),
      href: entry.to,
      icon: entry.icon,
    }),
  );
  if (!links.some(({ href }) => href === settingsPath)) return links;
  const sections = of.installed.settingsSections.flatMap(({ feature, entry }) =>
    placed(of, feature, entry.when, {
      id: `settings-${entry.id}`,
      group: 'workspace',
      label: labelOf(feature, entry.label),
      hint: settings,
      href: `${settingsPath}/${entry.id}`,
      icon: 'settings',
    }),
  );
  return [...links, ...sections];
}

/**
 * What the areas start from the top of their pages. One action of two areas is one item, and one that only opens a page
 * of the same name is not listed beside that page.
 */
export function projectActions(of: PlacesOf, base: string): PaletteItem[] {
  const pages = projectPlaces(of, base);
  const isPage = ({ label, href }: PaletteItem) => pages.some((page) => page.label === label && page.href === href);
  const offered = of.on.headingActions.filter(({ entry }) => startsHere(of.on.routes, entry, of.viewer));
  const items = offered.map(({ feature, entry }): PaletteItem => {
    const href = `${base}/${entry.section}`;
    return { id: `action-${entry.section}`, group: 'create', label: labelOf(feature, entry.label), href, icon: entry.icon };
  });
  return items.filter((item, place) => !isPage(item) && items.findIndex(({ id }) => id === item.id) === place);
}

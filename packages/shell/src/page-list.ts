// SPDX-License-Identifier: Apache-2.0
// For the build of the app, not for the app: the pages as data, so the server knows which addresses exist.
import { type Composition, type Condition, type Feature, type FeatureRoute, labelOf } from '@ever-pinler/contract-feature';
import { changingPart, isHome, panelPath, preferencesPath, settingsPath, startPaths } from './addresses.ts';
import texts from './texts/en.ts';

/** Who may open a page. The words are those of the routes. */
export type PageAccess = 'member' | 'account' | 'print' | 'public';

export interface Page {
  /** As the app writes it: `:name` for a part that changes, `:name?` for one that can be missing. */
  path: string;
  /** The same for a program: the whole path as a browser sends it, without a slash at the end. */
  pattern: string;
  access: PageAccess;
  title: string;
  /** For whom it is there, beyond the access. */
  when?: Condition;
  /** The modules it works with. When one is off, the page says so. */
  needs?: readonly string[];
}

export interface PageList {
  /** Changes when the server has to read the list in another way. */
  version: 1;
  /** The most exact address first, so the first one that fits is the page. */
  pages: Page[];
}

const plain = new RegExp(`^${changingPart}$`);

function patternOfPart(part: string): string {
  if (/^:\w+\?$/.test(part)) return `(?:/${changingPart})?`;
  if (/^:\w+$/.test(part)) return `/${changingPart}`;
  if (!plain.test(part)) throw new Error(`The part "${part}" of an address has letters the list cannot describe.`);
  return `/${part}`;
}

function patternOf(path: string): string {
  const parts = path.split('/').filter(Boolean);
  const pattern = parts.map(patternOfPart).join('') || '/';
  return `^${pattern}$`;
}

interface Rules {
  access: PageAccess;
  title: string;
  feature?: Feature;
  when?: Condition;
}

function toPage(path: string, { access, title, feature, when }: Rules): Page {
  const page: Page = { path, pattern: patternOf(path), access, title };
  if (when) page.when = when;
  if (feature?.needs) page.needs = feature.needs;
  return page;
}

const accessOf = (route: FeatureRoute): PageAccess => (route.section === undefined ? route.access : 'member');

function pagesOfFeatures({ routes }: Composition): Page[] {
  return routes.map(({ feature, entry }) => {
    const title = labelOf(feature, entry.title);
    return toPage(entry.path, { access: accessOf(entry), title, feature, when: entry.when });
  });
}

function pagesOfHome(composition: Composition): Page[] {
  const home = composition.routes.find(isHome);
  const title = home ? labelOf(home.feature, home.entry.title) : texts.overview;
  const pages = startPaths.map((path) => toPage(path, { access: 'member', title }));
  const panel = panelPath(composition);
  if (panel) pages.push(toPage(panel, { access: 'member', title, feature: composition.sidePanel?.feature }));
  return pages;
}

function pagesOfSettings({ settingsSections }: Composition): Page[] {
  if (settingsSections.length === 0) return [];
  const rules = { access: 'member', title: texts.settings } as const;
  const sections = settingsSections.map(({ feature, entry }) =>
    toPage(`${settingsPath}/${entry.id}`, { ...rules, feature, when: entry.when }),
  );
  return [toPage(settingsPath, rules), ...sections];
}

const changingParts = ({ path }: Page) => path.split(':').length;

/** Every page of the app. An address that fits none of them does not exist. */
export function listPages(composition: Composition): PageList {
  const preferences = toPage(preferencesPath, { access: 'member', title: texts.preferences });
  const pages = [...pagesOfHome(composition), ...pagesOfSettings(composition), preferences, ...pagesOfFeatures(composition)];
  pages.sort((one, other) => changingParts(one) - changingParts(other));
  return { version: 1, pages };
}

// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import {
  type AreaEntry,
  areasFor,
  type Composition,
  compose,
  type Feature,
  type SectionRoute,
  type Viewer,
  withModules,
} from './index.ts';

const screen = async () => ({ default: () => null });
const labels = { en: { a: 'A' } };

const page = (section: string, below = ''): SectionRoute => ({
  frame: 'workspace',
  section,
  path: `/projects/:project/${section}${below}`,
  title: 'a',
  screen,
});

const menuOf = ({ areas }: Composition) =>
  areas.map(({ id, group, tabs }) => ({ id, group, tabs: tabs.map(({ entry, address }) => `${entry.tab} ${address}`) }));

const issues: AreaEntry = { area: 'health', tab: 'issues', section: 'audit-history', path: '/issues', keeps: ['crawl'] };
const audits: Feature = {
  id: 'audits',
  labels,
  routes: [page('audit-history'), page('audit-history', '/issues'), { ...page('audit-history', '/one/:crawl'), marks: 'issues' as const }],
  navigation: [issues, { area: 'health', tab: 'summary', section: 'audit-history' }],
};
const research: Feature = {
  id: 'research',
  labels,
  routes: [page('research'), page('actions')],
  navigation: [
    { area: 'research', tab: 'new', section: 'research' },
    { area: 'home', tab: 'actions', section: 'actions' },
  ],
  headingActions: [
    { area: 'research', section: 'research', label: 'a', icon: 'search' },
    { area: 'home', section: 'research', label: 'a', icon: 'search' },
  ],
};
const turns: Feature = {
  id: 'turns',
  needs: ['turns'],
  labels,
  routes: [page('overview/turn')],
  navigation: [{ area: 'home', tab: 'turn', section: 'overview/turn' }],
  homeBlocks: [{ id: 'turns', view: screen }],
  portfolioBlocks: [{ id: 'turns', view: screen }],
};
const overview: Feature = {
  id: 'overview',
  labels,
  routes: [page('overview')],
  navigation: [{ area: 'home', tab: 'overview', section: 'overview' }],
  homeBlocks: [{ id: 'figures', view: screen }],
};

const menu = [
  { id: 'home', group: 'start', tabs: ['overview /overview', 'turn /overview/turn', 'actions /actions'] },
  { id: 'research', group: 'research', tabs: ['new /research'] },
  { id: 'health', group: 'research', tabs: ['summary /audit-history', 'issues /audit-history/issues'] },
];

test('several features share an area in the order of its tabs, whichever is named first', () => {
  const features = [audits, research, turns, overview];
  for (const order of [features, features.toReversed()]) expect(menuOf(compose(order))).toEqual(menu);
});

test('an area is there as long as one feature fills it, and a tab leaves with the module of its feature', () => {
  const left = withModules(compose([research, turns, overview]), []);
  expect(menuOf(left)[0]?.tabs).toEqual(['overview /overview', 'actions /actions']);
  expect(left.homeBlocks.map(({ entry }) => entry.id)).toEqual(['figures']);
  expect(left.portfolioBlocks).toEqual([]);
  expect(menuOf(compose([audits]))).toEqual([menu[2]]);
});

test('an entry of the menu names its area and its tab, and brings no name or drawing of its own', () => {
  // @ts-expect-error The menu has the names and the drawings of the areas.
  const named: AreaEntry = { section: 'audit-history', label: 'a', icon: 'files' };
  expect(() => compose([{ ...audits, navigation: [named] }])).toThrow('the menu has no area "undefined".');
});

test('the blocks of Home and the actions of the headings come in the order of the frame', () => {
  const composition = compose([overview, research, turns]);
  expect(composition.homeBlocks.map(({ entry }) => entry.id)).toEqual(['turns', 'figures']);
  expect(composition.headingActions.map(({ entry }) => entry.area)).toEqual(['home', 'research']);
});

test('a tab is there for whoever may open its page, and an area for whoever may open one of its tabs', () => {
  const forAccounts = { credential: 'account', visitor: false } as const;
  const closed = compose([
    {
      id: 'keys',
      labels,
      routes: [page('goals'), { ...page('goals', '/parts'), when: forAccounts }, { ...page('press'), when: { role: 'editor' as const } }],
      navigation: [
        { area: 'project-settings', tab: 'goals', section: 'goals' },
        { area: 'project-settings', tab: 'parts', section: 'goals', path: '/parts' },
        { area: 'press', tab: 'press', section: 'press' },
      ],
    },
  ]).areas;
  const tabsFor = (viewer: Viewer) => areasFor(closed, viewer).map(({ id, tabs }) => [id, ...tabs.map(({ entry }) => entry.tab)]);
  const owner: Viewer = { credential: 'account', role: 'owner', visitor: false };
  const all = [
    ['press', 'press'],
    ['project-settings', 'goals', 'parts'],
  ];
  const withoutKeys = [
    ['press', 'press'],
    ['project-settings', 'goals'],
  ];
  expect(tabsFor(owner)).toEqual(all);
  expect(tabsFor({ ...owner, visitor: true })).toEqual(withoutKeys);
  expect(tabsFor({ ...owner, credential: 'key' })).toEqual(withoutKeys);
  expect(tabsFor({ ...owner, credential: 'local' })).toEqual(withoutKeys);
  expect(tabsFor({ ...owner, role: 'viewer' })).toEqual([['project-settings', 'goals', 'parts']]);
});

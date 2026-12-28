// SPDX-License-Identifier: Apache-2.0
// For tests only. It fills every place of the frame with something a test can find, so the frame can be proven before
// the features that will stand there exist. `apps/app` adds it to test builds and to no other.
import {
  defineFeature,
  type Feature,
  homeBlockOrder,
  type SectionRoute,
  type TabPlace,
} from '@ever-pinler/contract-feature';

const section = () => import('./section.tsx');

/** The pages the menu of the old app had, each with the tab it is now. */
const pages: readonly ({ section: string; title: string } & TabPlace)[] = [
  { section: 'overview', title: 'Overview', area: 'home', tab: 'overview' },
  { section: 'research', title: 'New research', area: 'research', tab: 'new' },
  { section: 'runs', title: 'Run history', area: 'research', tab: 'runs' },
  { section: 'answer-cohorts', title: 'Answer comparisons', area: 'answers', tab: 'comparisons' },
  { section: 'mentions', title: 'Mentions', area: 'mentions', tab: 'mentions' },
  { section: 'visibility', title: 'Visibility', area: 'answers', tab: 'overview' },
  { section: 'schedules', title: 'Schedules', area: 'research', tab: 'schedules' },
  { section: 'alerts', title: 'Alerts', area: 'alerts', tab: 'alerts' },
  { section: 'watchlist', title: 'Watchlist', area: 'research', tab: 'watchlist' },
  { section: 'site-data', title: 'Search and visits', area: 'visits', tab: 'performance' },
  { section: 'audit-history', title: 'Audit history', area: 'health', tab: 'summary' },
  { section: 'actions', title: 'Action plan', area: 'home', tab: 'actions' },
  { section: 'briefs', title: 'Briefs', area: 'research', tab: 'briefs' },
  { section: 'reports', title: 'Reports', area: 'reports', tab: 'reports' },
  { section: 'content', title: 'Content', area: 'content', tab: 'content' },
  { section: 'submissions', title: 'Submissions', area: 'submissions', tab: 'submissions' },
  { section: 'press', title: 'Press', area: 'press', tab: 'press' },
  { section: 'saved-views', title: 'Saved views', area: 'research', tab: 'saved-views' },
  { section: 'toolbox', title: 'Toolbox', area: 'toolbox', tab: 'find' },
  { section: 'providers', title: 'Providers', area: 'connections', tab: 'connections' },
];

const labels = {
  providers: 'Providers',
  'agency-reports': 'Agency reports',
  panel: 'Ever SI',
  'workspace-providers': 'Workspace providers',
  'sign-in': 'Sign-in methods',
  'integration-keys': 'Integration keys',
  team: 'Team',
  danger: 'Workspace',
  listed: 'A public page',
  print: 'A page for print',
  shared: 'A shared page',
} as const;

const sectionRoute = <Label extends string>(id: string, title: Label, below = ''): SectionRoute<Label> => ({
  frame: 'workspace',
  section: id,
  path: `/projects/:project/${id}${below}`,
  title,
  screen: section,
});

/** One feature and one module for each of these pages, as in the app, so the menu is what the server names. */
const sectionFeatures = pages.map(({ section: id, title, ...place }): Feature => {
  const feature: Feature = {
    id: `fixture-${id}`,
    needs: [id],
    labels: { en: { title, run: 'Run evidence' } },
    routes: [sectionRoute(id, 'title')],
    navigation: [{ ...place, section: id }],
  };
  if (id === 'runs') feature.routes = [sectionRoute(id, 'title'), sectionRoute(id, 'run', '/:run')];
  if (id === 'research') {
    feature.headingActions = [
      { area: 'home', section: id, label: 'title', icon: 'search' },
      { area: 'research', section: id, label: 'title', icon: 'search' },
    ];
  }
  return feature;
});

const accountOnly = { credential: 'account', visitor: false } as const;
const accountPage = { frame: 'workspace', access: 'account', project: 'none', screen: () => import('./page.tsx') } as const;
const en = { en: labels };

// One feature for each place a real feature can take, so `apps/app` leaves out exactly the stand-ins whose place a
// feature of the release took. Places for many features get positions no real feature uses.
const placeFeatures: Feature[] = [
  {
    id: 'fixture-agency-reports',
    needs: ['reports'],
    labels: en,
    routes: [sectionRoute('agency-reports', 'agency-reports')],
    navigation: [{ area: 'reports', tab: 'agency', section: 'agency-reports' }],
  },
  // Behind a module of their own, so that Home looks in every other test as a person sees it.
  ...homeBlockOrder.map((id): Feature => ({
    id: `fixture-home-${id}`,
    needs: ['home-blocks'],
    labels: en,
    homeBlocks: [{ id, view: async () => ({ default: (await import('./home-block.tsx')).blockOf(id) }) }],
  })),
  {
    id: 'fixture-portfolio-turns',
    labels: en,
    portfolioBlocks: [{ id: 'turns', view: () => import('./portfolio-block.tsx') }],
  },
  {
    id: 'fixture-providers-page',
    labels: en,
    routes: [
      {
        frame: 'workspace',
        path: '/providers',
        title: 'providers',
        access: 'member',
        project: 'first',
        screen: () => import('./page.tsx'),
      },
    ],
  },
  {
    id: 'fixture-team',
    labels: en,
    routes: [{ ...accountPage, path: '/account/team', title: 'team' }],
    accountLinks: [{ id: 'team', label: 'team', icon: 'users', to: '/account/team', when: accountOnly }],
  },
  {
    id: 'fixture-sign-in-methods',
    labels: en,
    routes: [{ ...accountPage, path: '/account/sign-in', title: 'sign-in' }],
    accountLinks: [{ id: 'sign-in', label: 'sign-in', icon: 'key-round', to: '/account/sign-in', when: accountOnly }],
  },
  {
    id: 'fixture-integration-keys',
    labels: en,
    routes: [{ ...accountPage, path: '/account/integration-keys', title: 'integration-keys' }],
    accountLinks: [
      { id: 'integration-keys', label: 'integration-keys', icon: 'cable', to: '/account/integration-keys', when: accountOnly },
    ],
  },
  {
    id: 'fixture-providers-link',
    labels: en,
    accountLinks: [{ id: 'providers', label: 'workspace-providers', icon: 'plug', to: '/providers' }],
  },
  { id: 'fixture-visitor', labels: en, banners: [{ id: 'visitor', when: { visitor: true }, view: () => import('./banner.tsx') }] },
  { id: 'fixture-demo', labels: en, banners: [{ id: 'demo', when: { demo: true }, view: () => import('./banner.tsx') }] },
  {
    id: 'fixture-panel',
    labels: en,
    sidePanel: { label: 'panel', icon: 'message-square', elementId: 'ever-si-panel', section: 'si', view: () => import('./panel.tsx') },
  },
  {
    id: 'fixture-workspace-settings',
    labels: en,
    settingsSections: [{ id: 'workspace', label: 'danger', position: 20, when: { role: 'owner' }, view: () => import('./page.tsx') }],
  },
  { id: 'fixture-sign-in', labels: en, signInScreen: () => import('./sign-in.tsx') },
];

/** What only a test build has: pages under /fixture, and parts at places of many features. They are always there. */
const placesFeature = defineFeature({
  id: 'fixture',
  labels: { en: labels },
  routes: [
    { frame: 'bare', path: '/fixture/public', title: 'listed', access: 'public', screen: () => import('./bare.tsx') },
    { frame: 'report', path: '/fixture/print/:id', title: 'print', access: 'print', screen: () => import('./bare.tsx') },
    { frame: 'bare', path: '/fixture/shared/:id', title: 'shared', access: 'public', screen: () => import('./shared.tsx') },
  ],
  overviewCards: [
    { id: 'fixture-broken', position: 9010, view: () => import('./broken-card.tsx') },
    { id: 'fixture-good', position: 9020, view: () => import('./card.tsx') },
  ],
  providerSections: [{ id: 'fixture', position: 9010, view: () => import('./provider-section.tsx') }],
});

/** A module with a card and a page of its own. */
const switchedFeature = defineFeature({
  id: 'fixture-switched',
  needs: ['fixture'],
  labels: { en: { card: 'A card' } },
  overviewCards: [{ id: 'fixture-switched', position: 9030, view: () => import('./switched-card.tsx') }],
  routes: [
    { frame: 'workspace', path: '/fixture/switched', title: 'card', access: 'member', project: 'none', screen: () => import('./page.tsx') },
  ],
});

/** The example module of the server, with the page a module usually brings: what it keeps, and a form to add to it. */
const wordsFeature = defineFeature({
  id: 'words',
  needs: ['words'],
  labels: { en: { words: 'Words' } },
  settingsSections: [{ id: 'words', label: 'words', position: 30, view: () => import('./words.tsx') }],
});

/** Each of these steps aside as soon as a feature of the release takes its place. */
export const standInFeatures: readonly Feature[] = [...sectionFeatures, ...placeFeatures];

/** Always in a test build. */
export const fixtureFeatures: readonly Feature[] = [placesFeature, switchedFeature, wordsFeature];

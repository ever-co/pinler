// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import {
  type AreaEntry,
  type AreaId,
  allows,
  compose,
  defineFeature,
  type Feature,
  type HomeBlockId,
  labelOf,
  type SharedKey,
  type Viewer,
  withModules,
} from './index.ts';

const screen = async () => ({ default: () => null });

const runs = defineFeature({
  id: 'research',
  needs: ['research'],
  labels: { en: { runs: 'Run history', run: 'Run evidence' } },
  routes: [
    { frame: 'workspace', section: 'runs', path: '/projects/:project/runs', title: 'runs', screen },
    { frame: 'workspace', section: 'runs', path: '/projects/:project/runs/:run', title: 'run', screen },
  ],
  navigation: [{ area: 'research', tab: 'runs', section: 'runs' }],
  overviewCards: [{ id: 'runs', position: 20, view: screen }],
  ownQuestions: [{ id: 'runs', label: 'runs', position: 20, view: screen }],
  sharedKeys: ['run'],
});
const alerts = defineFeature({
  id: 'alerts',
  needs: ['alerts'],
  labels: { en: { alerts: 'Alerts' } },
  routes: [{ frame: 'workspace', section: 'alerts', path: '/projects/:project/alerts', title: 'alerts', screen }],
  navigation: [{ area: 'alerts', tab: 'alerts', section: 'alerts' }],
  overviewCards: [{ id: 'alerts', position: 10, view: screen }],
  ownQuestions: [{ id: 'alerts', label: 'alerts', position: 10, view: screen }],
});

test('entries come in the order of the frame, whichever feature is named first', () => {
  for (const order of [[runs, alerts], [alerts, runs]]) {
    const composition = compose(order);
    expect(composition.areas.map(({ id }) => id)).toEqual(['alerts', 'research']);
    expect(composition.overviewCards.map(({ entry }) => entry.id)).toEqual(['alerts', 'runs']);
    expect(composition.ownQuestions.map(({ entry }) => entry.id)).toEqual(['alerts', 'runs']);
  }
});

test('an entry finds its label in the feature it came from', () => {
  const [first] = compose([runs]).routes;
  if (!first) throw new Error('no entry');
  expect(labelOf(first.feature, first.entry.title)).toBe('Run history');
});

test('a feature leaves everywhere with its module', () => {
  const left = withModules(compose([runs, alerts]), ['research']);
  expect(left.features).toEqual([runs]);
  expect(left.areas.map(({ id }) => id)).toEqual(['research']);
  expect(left.overviewCards.map(({ entry }) => entry.id)).toEqual(['runs']);
  expect(left.ownQuestions.map(({ entry }) => entry.id)).toEqual(['runs']);
});

const panel = { label: 'a', icon: 'message-square', elementId: 'panel', section: 'si', view: screen } as const;
const labels = { en: { a: 'A' } };
const path = '/projects/:project/a';
const section = { frame: 'workspace', section: 'a', path, title: 'a', screen } as const;
const otherSection = { ...section, section: 'b', path: '/projects/:project/b' } as const;
const runsSection = { ...section, section: 'runs', path: '/projects/:project/runs' } as const;
const page = (where: string) => ({ frame: 'bare', path: where, title: 'a', access: 'public', screen }) as const;
const settings = (id: string, position: number) => ({ id, label: 'a', position, view: screen });
const card = (id: string, position: number) => ({ id, position, view: screen });
const question = (id: string, position: number) => ({ id, label: 'a', position, view: screen });
const texts = { id: 'words', load: async () => undefined };
const teamLink = { id: 'team', label: 'a', icon: 'users', to: '/account/team' } as const;
const healthSection = { ...section, section: 'audit-history', path: '/projects/:project/audit-history' } as const;
const issuesPage = { ...healthSection, path: '/projects/:project/audit-history/issues' } as const;
const crawlPage = { ...healthSection, path: '/projects/:project/audit-history/campaign/:crawl' } as const;
const health = { area: 'health', tab: 'summary', section: 'audit-history' } as const;
const issues = { area: 'health', tab: 'issues', section: 'audit-history', path: '/issues' } as const;
const areaAction = { area: 'home', section: 'a', label: 'a', icon: 'search' } as const;

// Each pair must be refused with the name of the second feature and the whole sentence. The planted mistake is in the
// second one.
const mistakes: [string, Partial<Feature>, Partial<Feature>, string][] = [
  ['a place that does not exist', {}, { footerLinks: [] } as Partial<Feature>, 'the app has no place called "footerLinks".'],
  ['an address without a slash at the start', {}, { routes: [page('a')] }, 'the address "a" must begin with a slash.'],
  ['an address the server cannot read', {}, { routes: [page('/report.html')] }, 'the address "/report.html" has a part the server cannot read: "report.html".'],
  ['an address with a slash at the end', {}, { routes: [page('/a/')] }, 'the address "/a/" has a part the server cannot read: "".'],
  ['a second address', { routes: [page('/a/:x')] }, { routes: [page('/b'), page('/a/:y')] }, 'the address "/a/:" belongs to "first" already.'],
  ['a second section', { routes: [section] }, { routes: [{ ...section, path: `${path}/:part` }] }, 'the section "a" belongs to "first" already.'],
  ['a fixed page inside the section of another feature', { routes: [runsSection] }, { routes: [page('/projects/:project/runs/latest')] }, 'the address "/projects/:project/runs/latest" is inside a project, so it needs a section.'],
  ['a section at a foreign address', {}, { routes: [{ ...section, path: '/a' }] }, 'the address "/a" of a section must begin with "/projects/:project/a".'],
  ['a section that is no part of an address', {}, { routes: [{ ...section, section: 'a/b', path: `${path}/b` }] }, 'the section "a/b" cannot be a part of an address.'],
  ['a page that marks a section of another feature', { routes: [section] }, { routes: [{ ...page('/a'), frame: 'workspace', access: 'member', project: 'first', marks: 'a' }] }, 'the page "/a" marks "a", and it has no such section.'],
  ['a heading action of an area without a section', {}, { headingActions: [areaAction] }, 'its heading action opens "a", and it has no such section.'],
  ['a heading action at no area', {}, { routes: [section], headingActions: [{ ...areaAction, area: 'nowhere' as AreaId }] }, 'the menu has no area "nowhere".'],
  ['a second heading action of an area', { routes: [section], headingActions: [areaAction] }, { routes: [otherSection], headingActions: [{ ...areaAction, section: 'b' }] }, 'the heading action of the area "home" belongs to "first" already.'],
  ['a tab another feature fills', { routes: [section], navigation: [{ ...health, section: 'a' }] }, { routes: [healthSection], navigation: [health] }, 'the tab "health/summary" belongs to "first" already.'],
  ['a tab the feature fills twice', {}, { routes: [healthSection, issuesPage], navigation: [health, { ...health, path: '/issues' }] }, 'the tab "health/summary" belongs to "second" already.'],
  ['a tab the area does not have', {}, { routes: [healthSection], navigation: [{ ...health, tab: 'profile' } as unknown as AreaEntry] }, 'the area "health" has no tab "profile".'],
  ['an area without a tab', {}, { routes: [healthSection], navigation: [{ area: 'health', section: 'audit-history' } as AreaEntry] }, 'its entry in the area "health" names no tab.'],
  ['an area that does not exist', {}, { routes: [healthSection], navigation: [{ ...health, area: 'nowhere' } as unknown as AreaEntry] }, 'the menu has no area "nowhere".'],
  ['a tab at the address of another feature', { routes: [healthSection, issuesPage] }, { navigation: [issues] }, 'its tab "health/issues" opens "/projects/:project/audit-history/issues", and it has no such page.'],
  ['a tab at a page nobody has', {}, { routes: [healthSection], navigation: [health, issues] }, 'its tab "health/issues" opens "/projects/:project/audit-history/issues", and it has no such page.'],
  ['a tab at an address with a part that changes', {}, { routes: [crawlPage], navigation: [{ ...health, path: '/campaign/:crawl' }] }, 'its tab "health/summary" opens "/projects/:project/audit-history/campaign/:crawl", and a tab cannot fill the part that changes.'],
  ['a section in two areas', {}, { routes: [healthSection, issuesPage], navigation: [health, { area: 'press', tab: 'press', section: 'audit-history', path: '/issues' }] }, 'its section "audit-history" stands in the areas "health" and "press".'],
  ['a page that marks a tab its feature does not fill', {}, { routes: [healthSection, { ...crawlPage, marks: 'history' as const }], navigation: [health] }, 'the page "/projects/:project/audit-history/campaign/:crawl" marks the tab "history", and it fills no such tab in its area.'],
  ['a page that marks a tab of another area', {}, { routes: [healthSection, { ...section, marks: 'summary' as const }], navigation: [health] }, 'the page "/projects/:project/a" marks the tab "summary", and it fills no such tab in its area.'],
  ['a second side panel', { sidePanel: panel }, { sidePanel: panel }, '"first" brings a side panel already.'],
  ['a side panel at the address of a section', { routes: [section] }, { sidePanel: { ...panel, section: 'a' } }, 'the section "a" belongs to "first" already.'],
  ['a side panel over the home section', {}, { sidePanel: { ...panel, section: 'overview' } }, 'the side panel cannot open at "overview".'],
  ['a side panel at no part of an address', {}, { sidePanel: { ...panel, section: 's i' } }, 'the section of the side panel "s i" cannot be a part of an address.'],
  ['a second sign-in screen', { signInScreen: screen }, { signInScreen: screen }, '"first" brings the sign-in screen already.'],
  ['a second empty view', { emptyWorkspace: { title: 'a', view: screen } }, { emptyWorkspace: { title: 'a', view: screen } }, '"first" brings the view of an empty workspace already.'],
  ['an account link at no place', {}, { accountLinks: [{ ...teamLink, id: 'footer' as 'team' }] }, 'the account block has no place "footer".'],
  ['a second account link', { accountLinks: [teamLink] }, { accountLinks: [teamLink] }, 'the account link "team" belongs to "first" already.'],
  ['a banner without a place', {}, { banners: [{ id: 'news' as 'demo', view: screen }] }, 'the top of the page has no place "news".'],
  ['a second banner', { banners: [{ id: 'demo', view: screen }] }, { banners: [{ id: 'demo', view: screen }] }, 'the banner "demo" belongs to "first" already.'],
  ['a second settings section', { settingsSections: [settings('x', 1)] }, { settingsSections: [settings('x', 2)] }, 'the settings section "x" belongs to "first" already.'],
  ['a settings section at a taken position', { settingsSections: [settings('x', 1)] }, { settingsSections: [settings('y', 1)] }, 'the position of the settings section "1" belongs to "first" already.'],
  ['a settings section that is no part of an address', {}, { settingsSections: [settings('x y', 1)] }, 'the settings section "x y" cannot be a part of an address.'],
  ['a second overview card', { overviewCards: [card('x', 1)] }, { overviewCards: [card('x', 2)] }, 'the overview card "x" belongs to "first" already.'],
  ['an overview card at a taken position', { overviewCards: [card('x', 1)] }, { overviewCards: [card('y', 1)] }, 'the position of the overview card "1" belongs to "first" already.'],
  ['a block Home does not have', {}, { homeBlocks: [{ id: 'news' as HomeBlockId, view: screen }] }, 'the page Home has no block "news".'],
  ['a second block of Home', { homeBlocks: [{ id: 'goal', view: screen }] }, { homeBlocks: [{ id: 'goal', view: screen }] }, 'the block of Home "goal" belongs to "first" already.'],
  ['a block the page of all projects does not have', {}, { portfolioBlocks: [{ id: 'news' as 'turns', view: screen }] }, 'the page of all projects has no block "news".'],
  ['a second block of all projects', { portfolioBlocks: [{ id: 'turns', view: screen }] }, { portfolioBlocks: [{ id: 'turns', view: screen }] }, 'the block of all projects "turns" belongs to "first" already.'],
  ['a second own question', { ownQuestions: [question('x', 1)] }, { ownQuestions: [question('x', 2)] }, 'the own question "x" belongs to "first" already.'],
  ['an own question at a taken position', { ownQuestions: [question('x', 1)] }, { ownQuestions: [question('y', 1)] }, 'the position of the own question "1" belongs to "first" already.'],
  ['a second question for the start page', { ownQuestions: [{ ...question('x', 1), takesRequest: true }] }, { ownQuestions: [{ ...question('y', 2), takesRequest: true }] }, '"first" brings the question that takes the request of the start page already.'],
  ['a second provider section', { providerSections: [card('x', 1)] }, { providerSections: [card('x', 2)] }, 'the provider section "x" belongs to "first" already.'],
  ['a provider section at a taken position', { providerSections: [card('x', 1)] }, { providerSections: [card('y', 1)] }, 'the position of the provider section "1" belongs to "first" already.'],
  ['a second report tool', { reportTools: [card('x', 1)] }, { reportTools: [card('x', 2)] }, 'the report tool "x" belongs to "first" already.'],
  ['a report tool at a taken position', { reportTools: [card('x', 1)] }, { reportTools: [card('y', 1)] }, 'the position of the report tool "1" belongs to "first" already.'],
  ['a second owner of a key', { sharedKeys: ['usage'] }, { sharedKeys: ['usage'] }, 'the shared key "usage" belongs to "first" already.'],
  ['a key of the frame', {}, { sharedKeys: ['projects'] }, 'the shared key "projects" belongs to the frame.'],
  ['a key that does not exist', {}, { sharedKeys: ['answers' as SharedKey] }, 'there is no shared key "answers".'],
  ['a second catalogue of one name', { texts: [texts] }, { texts: [texts] }, 'the catalogue "words" belongs to "first" already.'],
  ['a fragment prefix another feature has', { fragments: ['run-'] }, { fragments: ['run-'] }, 'the fragment prefix "run-" meets "run-" of "first".'],
  ['a fragment prefix inside one of another feature', { fragments: ['run-'] }, { fragments: ['run-evidence-'] }, 'the fragment prefix "run-evidence-" meets "run-" of "first".'],
  ['a fragment prefix around one of another feature', { fragments: ['run-evidence-'] }, { fragments: ['run-'] }, 'the fragment prefix "run-" meets "run-evidence-" of "first".'],
  ['an empty fragment prefix', {}, { fragments: [''] }, 'a fragment prefix is empty.'],
];

test.each(mistakes)('refuses %s', (_what, first, second, reason) => {
  const good: Feature = { id: 'first', labels, ...first };
  const bad: Feature = { id: 'second', labels, ...second };
  expect(() => compose([good])).not.toThrow();
  expect(() => compose([good, bad])).toThrow(`The feature "second" cannot be added: ${reason}`);
});

test.each([
  '/',
  '/projects/:id',
  '/projects/new',
  '/projects/new/:step',
  '/settings',
  '/settings/:part',
  '/settings/words',
  '/preferences',
  '/preferences/:part',
])(
  'refuses the address %s, which the frame answers itself',
  (address) => {
    const feature: Feature = { id: 'second', labels, routes: [page(address)] };
    expect(() => compose([feature])).toThrow(`The feature "second" cannot be added: the address "${address}" belongs to the frame.`);
  },
);

test('nothing else answers at the address of the side panel, whichever feature comes first', () => {
  const chat: Feature = { id: 'chat', labels, sidePanel: panel };
  const pageThere: Feature = { id: 'page', labels, routes: [page('/projects/:project/si')] };
  const sectionThere: Feature = { id: 'section', labels, routes: [{ ...section, section: 'si', path: '/projects/:project/si' }] };
  const pageRefused = 'The feature "page" cannot be added: the address "/projects/:project/si" is inside a project, so it needs a section.';
  expect(() => compose([chat, pageThere])).toThrow(pageRefused);
  expect(() => compose([pageThere, chat])).toThrow(pageRefused);
  expect(() => compose([chat, sectionThere])).toThrow('The feature "section" cannot be added: the section "si" belongs to "chat" already.');
  expect(() => compose([sectionThere, chat])).toThrow('The feature "chat" cannot be added: the section "si" belongs to "section" already.');
});

// The server answers these itself: a page there would open inside the app and be missing on a reload.
test.each(['/api', '/api/things', '/assets/:file', '/launch'])('refuses the address %s, which the server keeps', (address) => {
  const feature: Feature = { id: 'second', labels, routes: [page(address)] };
  expect(() => compose([feature])).toThrow(`The feature "second" cannot be added: the address "${address}" belongs to the server.`);
});

// With an optional part two routes would answer one address, and the order of the features would pick the page.
test.each([
  [[page('/reports')], '/reports/:id?'],
  [[page('/x/:a')], '/x/:b?'],
  [[], '/projects/:project/:tab?'],
])('refuses an optional part beside %j: %s', (others, address) => {
  const first: Feature = { id: 'first', labels, routes: others };
  const second: Feature = { id: 'second', labels, routes: [page(address)] };
  const part = address.slice(address.lastIndexOf('/') + 1);
  const reason = `the address "${address}" has an optional part "${part}": declare it with the part and without.`;
  expect(() => compose([first, second])).toThrow(`The feature "second" cannot be added: ${reason}`);
});

// Every place that shows a label names it, and each must stand in the labels of its own feature.
const missingLabels: [string, Partial<Feature>][] = [
  ['the title of a route', { routes: [{ ...section, title: 'missing' }] }],
  ['the label of an account link', { accountLinks: [{ ...teamLink, label: 'missing' }] }],
  ['the label of a settings section', { settingsSections: [{ ...settings('x', 1), label: 'missing' }] }],
  ['the label of the side panel', { sidePanel: { ...panel, label: 'missing' } }],
  ['the label of the heading action of an area', { routes: [section], headingActions: [{ ...areaAction, label: 'missing' }] }],
  ['the title of the empty workspace', { emptyWorkspace: { title: 'missing', view: screen } }],
];

test.each(missingLabels)('refuses a missing label: %s', (_what, member) => {
  const feature: Feature = { id: 'second', labels, ...member };
  expect(() => compose([feature])).toThrow('The feature "second" cannot be added: its labels have no "missing".');
});

test('refuses a second feature with the same name', () => {
  expect(() => compose([runs, { ...alerts, id: 'research' }])).toThrow('the name "research"');
});

test('a feature may name places inside its own fragment prefixes', () => {
  const briefs: Feature = { id: 'briefs', labels, fragments: ['brief-', 'brief-1-observation-'] };
  expect(compose([briefs]).fragments).toEqual(['brief-', 'brief-1-observation-']);
});

test('a place on the page of another feature has a beginning of its own, or is covered by that of the page', () => {
  const providers: Feature = { id: 'providers', labels, fragments: ['provider-'] };
  const writing: Feature = { id: 'writing', labels, fragments: ['writing-models'] };
  const submissions: Feature = { id: 'submissions', labels, fragments: ['provider-github'] };
  expect(compose([providers, writing]).fragments).toEqual(['provider-', 'writing-models']);
  expect(compose([providers, { ...submissions, fragments: [] }]).fragments).toEqual(['provider-']);
  expect(() => compose([providers, submissions])).toThrow(
    'The feature "submissions" cannot be added: the fragment prefix "provider-github" meets "provider-" of "providers".',
  );
});

test('the side panel and the heading actions open sections of their own feature', () => {
  const chat: Feature = {
    id: 'chat',
    labels,
    routes: [section],
    sidePanel: panel,
    headingActions: [areaAction],
  };
  const composition = compose([chat]);
  expect(composition.sidePanel?.feature).toBe(chat);
  expect(composition.headingActions.map(({ entry }) => entry.section)).toEqual(['a']);
});

const owner: Viewer = { credential: 'account', role: 'owner', visitor: false };

test('a condition holds only when all of it holds', () => {
  expect(allows(undefined, owner)).toBe(true);
  expect(allows({ credential: 'account', visitor: false }, owner)).toBe(true);
  expect(allows({ credential: 'key' }, owner)).toBe(false);
  expect(allows({ credential: 'account' }, { ...owner, credential: 'local' })).toBe(false);
  expect(allows({ role: 'owner' }, { ...owner, credential: 'local' })).toBe(true);
  expect(allows({ visitor: true }, owner)).toBe(false);
  expect(allows({ role: 'editor' }, owner)).toBe(true);
  expect(allows({ role: 'editor' }, { ...owner, role: 'viewer' })).toBe(false);
  expect(allows({ demo: true }, owner)).toBe(false);
  expect(allows({ demo: true }, { ...owner, demoRole: 'Editor' })).toBe(true);
});

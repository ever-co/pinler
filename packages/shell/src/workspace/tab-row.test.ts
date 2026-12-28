// SPDX-License-Identifier: Apache-2.0
import { type AreaEntry, compose, type Feature, type SectionRoute } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { tabAddress, tabRowOf } from './tab-row.ts';

const screen = () => Promise.reject(new Error('not drawn here'));
const route = (section: string, below = '', marks?: SectionRoute['marks']): SectionRoute<'page'> => ({
  frame: 'workspace',
  section,
  path: `/projects/:project/${section}${below}`,
  title: 'page',
  screen,
  ...(marks && { marks }),
});

const summary = route('audit-history');
const issues = route('audit-history', '/issues');
const history = route('audit-history', '/history');
const crawl = route('audit-history', '/campaign/:crawl', 'history');
const start = route('audit-history', '/new');

const featureOf = (routes: SectionRoute<'page'>[], navigation: Feature['navigation']): Feature => ({
  id: routes[0]?.section ?? '',
  labels: { en: { page: 'A page' } },
  routes,
  navigation,
});
const health = (tab: 'summary' | 'issues' | 'history', path?: AreaEntry['path'], keeps?: string[]): AreaEntry => ({
  area: 'health',
  tab,
  section: 'audit-history',
  ...(path && { path }),
  ...(keeps && { keeps }),
});

const audits = featureOf(
  [summary, issues, history, crawl, start],
  [
    health('history', '/history'),
    health('issues', '/issues', ['crawl']),
    health('summary', undefined, ['crawl', 'days']),
  ],
);
const { areas } = compose([audits]);
const namesOf = (row: ReturnType<typeof tabRowOf>) => row?.tabs.map(({ entry }) => entry.tab);

test('the row holds the tabs of the open area in its order', () => {
  const row = tabRowOf(areas, issues);
  expect(row?.area).toBe('health');
  expect(namesOf(row)).toEqual(['summary', 'issues', 'history']);
  expect(row?.more).toEqual([]);
  expect(row?.open.entry.tab).toBe('issues');
  expect(tabRowOf(areas, summary)?.open.entry.tab).toBe('summary');
});

test('a page below a tab names it, and a page that names none has no row', () => {
  expect(tabRowOf(areas, crawl)?.open.entry.tab).toBe('history');
  expect(tabRowOf(areas, start)).toBeUndefined();
});

test('an area with a single tab gets no row', () => {
  const alerts = route('alerts');
  const all = compose([featureOf([alerts], [{ area: 'alerts', tab: 'alerts', section: 'alerts' }])]).areas;
  expect(tabRowOf(all, alerts)).toBeUndefined();
});

test('a page below the only tab of its section stands for that tab', () => {
  const runs = route('runs');
  const run = route('runs', '/:run');
  const briefs = route('briefs');
  const all = compose([
    featureOf([runs, run], [{ area: 'research', tab: 'runs', section: 'runs' }]),
    featureOf([briefs], [{ area: 'research', tab: 'briefs', section: 'briefs' }]),
  ]).areas;
  expect(namesOf(tabRowOf(all, run))).toEqual(['runs', 'briefs']);
  expect(tabRowOf(all, run)?.open.entry.tab).toBe('runs');
});

test('the tabs of two features stand in one row, and the rare ones of both under "More"', () => {
  const prompts = route('visibility', '/prompts');
  const answers = route('visibility', '/answers');
  const engines = route('visibility', '/engines');
  const comparisons = route('answer-cohorts');
  const tab = (id: 'prompts' | 'answers' | 'engines'): AreaEntry => ({ area: 'answers', tab: id, section: 'visibility', path: `/${id}` });
  const all = compose([
    featureOf([prompts, answers, engines], [tab('engines'), tab('answers'), tab('prompts')]),
    featureOf([comparisons], [{ area: 'answers', tab: 'comparisons', section: 'answer-cohorts' }]),
  ]).areas;
  const row = tabRowOf(all, engines);
  expect(namesOf(row)).toEqual(['prompts', 'answers']);
  expect(row?.more.map(({ entry }) => entry.tab)).toEqual(['engines', 'comparisons']);
  expect(row?.open.entry.tab).toBe('engines');
  expect(tabRowOf(all, comparisons)?.open.entry.tab).toBe('comparisons');
});

test('a page that refuses a person marks no other tab as the open one', () => {
  const [area] = areas;
  if (!area) throw new Error('The features of this test give no area.');
  const withoutIssues = [{ ...area, tabs: area.tabs.filter(({ entry }) => entry.tab !== 'issues') }];
  const row = tabRowOf(withoutIssues, issues, areas);
  expect(namesOf(row)).toEqual(['summary', 'history']);
  expect(row?.open.entry.tab).toBe('issues');

  // Two tabs of a section, and only one of them for this person.
  const [costs, prices] = [route('usage', '/costs'), route('usage', '/prices')];
  const tab = (id: 'prompts' | 'answers', path: AreaEntry['path']): AreaEntry => ({ area: 'answers', tab: id, section: 'usage', path });
  const other = route('answer-cohorts');
  const all = compose([
    featureOf([costs, prices], [tab('prompts', '/costs'), tab('answers', '/prices')]),
    featureOf([other], [{ area: 'answers', tab: 'comparisons', section: 'answer-cohorts' }]),
  ]).areas;
  const some = all.map((one) => ({ ...one, tabs: one.tabs.filter(({ entry }) => entry.tab !== 'prompts') }));
  expect(tabRowOf(some, costs, all)?.open.entry.tab).toBe('prompts');
});

test('a tab takes along what it keeps of the open address, and nothing else', () => {
  const addresses = (search: string) =>
    tabRowOf(areas, issues)?.tabs.map((tab) => tabAddress('/projects/example-shop', tab, search));
  expect(addresses('?page=2&days=7&crawl=a%20b')).toEqual([
    '/projects/example-shop/audit-history?crawl=a+b&days=7',
    '/projects/example-shop/audit-history/issues?crawl=a+b',
    '/projects/example-shop/audit-history/history',
  ]);
  expect(addresses('?crawl=')).toEqual([
    '/projects/example-shop/audit-history',
    '/projects/example-shop/audit-history/issues',
    '/projects/example-shop/audit-history/history',
  ]);
});

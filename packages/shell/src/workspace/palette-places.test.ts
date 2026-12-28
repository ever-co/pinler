// SPDX-License-Identifier: Apache-2.0
import { type Condition, compose, type Feature, type SectionRoute, type Viewer, withModules } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { type PlacesOf, projectActions, projectPlaces, workspacePlaces } from './palette-places.ts';

const screen = () => Promise.reject(new Error('not drawn here'));
const route = (section: string, title: string, below = ''): SectionRoute => ({
  frame: 'workspace',
  section,
  path: `/projects/:project/${section}${below}`,
  title,
  screen,
});

/** Each label is its own text. */
const named = (...names: string[]) => ({ en: Object.fromEntries(names.map((name) => [name, name])) });

const site: Feature = {
  id: 'site',
  needs: ['audits'],
  labels: named('Audit history', 'Issues of the site', 'Compare two crawls', 'One page'),
  routes: [
    route('audit-history', 'Audit history'),
    route('audit-history', 'Issues of the site', '/issues'),
    route('audit-history', 'Compare two crawls', '/compare'),
    route('audit-history', 'One page', '/pages/:place'),
  ],
  navigation: [
    { area: 'health', tab: 'summary', section: 'audit-history' },
    { area: 'health', tab: 'issues', section: 'audit-history', path: '/issues' },
  ],
};
const research: Feature = {
  id: 'research',
  labels: named('New research', 'Run history'),
  routes: [route('research', 'New research'), route('runs', 'Run history')],
  navigation: [
    { area: 'research', tab: 'new', section: 'research' },
    { area: 'research', tab: 'runs', section: 'runs' },
  ],
  headingActions: [
    { area: 'home', section: 'research', label: 'New research', icon: 'search' },
    { area: 'research', section: 'research', label: 'New research', icon: 'search' },
    { area: 'health', section: 'runs', label: 'Run history', icon: 'clock' },
  ],
};
const workspace: Feature = {
  id: 'workspace',
  labels: named('Settings', 'Team', 'Modules', 'Workspace'),
  accountLinks: [
    { id: 'settings', label: 'Settings', icon: 'settings', to: '/settings', when: { visitor: false } },
    { id: 'team', label: 'Team', icon: 'users', to: '/account/team', when: { credential: 'account' } },
  ],
  settingsSections: [
    { id: 'modules', label: 'Modules', position: 10, view: screen },
    { id: 'workspace', label: 'Workspace', position: 20, when: { role: 'owner' }, view: screen },
  ],
};

const everything = compose([site, research, workspace]);
const owner: Viewer = { credential: 'account', role: 'owner', visitor: false };
const of = (viewer: Partial<Viewer> = {}, modules: readonly string[] = ['audits']): PlacesOf => ({
  installed: everything,
  on: withModules(everything, modules),
  viewer: { ...owner, ...viewer },
});
const base = '/projects/example-shop';

test('each area gives its tabs and then the pages below them, and no page whose address changes', () => {
  expect(projectPlaces(of(), base).map(({ label, hint, href }) => [label, hint, href])).toEqual([
    ['Research', undefined, `${base}/research`],
    ['Run history', 'Research', `${base}/runs`],
    ['Site health', undefined, `${base}/audit-history`],
    ['Issues', 'Site health', `${base}/audit-history/issues`],
    ['Compare two crawls', 'Site health', `${base}/audit-history/compare`],
  ]);
});

test('the first page of an area is found by its title, by its tab and by the old names of the area', () => {
  const health = projectPlaces(of(), base).find(({ label }) => label === 'Site health');
  expect(health?.words).toEqual(['audit history', 'Health', 'Audit history']);
});

test('the pages of a module the workspace switched off say so and lead there', () => {
  const states = projectPlaces(of({}, []), base).map(({ label, state }) => [label, state]);
  expect(states).toEqual([
    ['Research', undefined],
    ['Run history', undefined],
    ['Site health', 'offWorkspace'],
    ['Issues', 'offWorkspace'],
    ['Compare two crawls', 'offWorkspace'],
  ]);
});

test('a page for another role says which, and one that is not for this kind of person is not named', () => {
  const placesOf = (viewer: Partial<Viewer>) => workspacePlaces(of(viewer), 'Settings').map(({ label, hint, state }) => [label, hint, state]);
  expect(placesOf({})).toEqual([
    ['Team', undefined, undefined],
    ['Settings', undefined, undefined],
    ['Modules', 'Settings', undefined],
    ['Workspace', 'Settings', undefined],
  ]);
  expect(placesOf({ role: 'viewer', credential: 'key' })).toEqual([
    ['Settings', undefined, undefined],
    ['Modules', 'Settings', undefined],
    ['Workspace', 'Settings', 'onlyOwners'],
  ]);
  expect(placesOf({ visitor: true })).toEqual([['Team', undefined, undefined]]);
});

test('an area has its name on the first page that opens for this person', () => {
  const healthFor = (viewer: Partial<Viewer>, when: Condition) => {
    const routes = [{ ...route('audit-history', 'Audit history'), when }, route('audit-history', 'Issues of the site', '/issues')];
    const installed = compose([{ ...site, routes }]);
    const places = projectPlaces({ installed, on: installed, viewer: { ...owner, ...viewer } }, base);
    return places.map(({ label, href, state }) => [label, href, state]);
  };
  expect(healthFor({ role: 'editor' }, { role: 'owner' })).toEqual([
    ['Health', `${base}/audit-history`, 'onlyOwners'],
    ['Site health', `${base}/audit-history/issues`, undefined],
  ]);
  expect(healthFor({ visitor: true }, { visitor: false })).toEqual([['Site health', `${base}/audit-history/issues`, undefined]]);
});

test('one action of two areas is offered once, and none that only repeats a page', () => {
  expect(projectActions(of(), base).map(({ label, href }) => [label, href])).toEqual([['New research', `${base}/research`]]);
});

test('an action is offered to whoever may open the page behind it', () => {
  const restricted: Feature = {
    ...research,
    routes: [{ ...route('research', 'New research'), when: { role: 'editor' } }, route('runs', 'Run history')],
    headingActions: [{ area: 'home', section: 'research', label: 'New research', icon: 'search' }],
  };
  const all = compose([site, restricted]);
  const offered = (role: Viewer['role']) =>
    projectActions({ installed: all, on: withModules(all, ['audits']), viewer: { ...owner, role } }, base).map(({ label }) => label);
  expect(offered('editor')).toEqual(['New research']);
  expect(offered('viewer')).toEqual([]);
});

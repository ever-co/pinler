// SPDX-License-Identifier: Apache-2.0
import { type Composition, compose, defineFeature } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { listPages } from './page-list.ts';

const screen = async () => ({ default: () => null });

const runs = defineFeature({
  id: 'runs',
  needs: ['runs'],
  labels: { en: { overview: 'Overview', run: 'Run evidence', panel: 'Ever SI', history: 'History' } },
  routes: [
    { frame: 'workspace', section: 'overview', path: '/projects/:project/overview', title: 'overview', screen },
    { frame: 'workspace', section: 'runs', path: '/projects/:project/runs/:run', title: 'run', screen },
  ],
  sidePanel: { label: 'panel', icon: 'message-square', elementId: 'panel', section: 'si', view: screen },
  settingsSections: [{ id: 'history', label: 'history', position: 10, when: { visitor: false }, view: screen }],
});

const account = defineFeature({
  id: 'account',
  labels: { en: { team: 'Team', badge: 'Listed' } },
  routes: [
    {
      frame: 'workspace',
      path: '/listed/new',
      title: 'team',
      access: 'account',
      project: 'none',
      when: { role: 'owner' },
      screen,
    },
    { frame: 'bare', path: '/listed/:badge', title: 'badge', access: 'public', screen },
  ],
});

const { version, pages } = listPages(compose([runs, account]));

test('names every page with its address, its access, its title and its modules, the most exact address first', () => {
  expect(version).toBe(1);
  expect(pages.map(({ pattern: _pattern, ...rest }) => rest)).toEqual([
    { path: '/', access: 'member', title: 'Overview' },
    { path: '/settings', access: 'member', title: 'Settings' },
    { path: '/settings/history', access: 'member', title: 'Settings', needs: ['runs'], when: { visitor: false } },
    { path: '/preferences', access: 'member', title: 'Preferences' },
    { path: '/listed/new', access: 'account', title: 'Team', when: { role: 'owner' } },
    { path: '/projects/:project', access: 'member', title: 'Overview' },
    { path: '/projects/:project/si', access: 'member', title: 'Overview', needs: ['runs'] },
    { path: '/projects/:project/overview', access: 'member', title: 'Overview', needs: ['runs'] },
    { path: '/listed/:badge', access: 'public', title: 'Listed' },
    { path: '/projects/:project/runs/:run', access: 'member', title: 'Run evidence', needs: ['runs'] },
  ]);
});

test('has the start and the preferences also without a home section, and no settings without a section in them', () => {
  const few = listPages(compose([account])).pages;
  expect(few.map(({ path }) => path)).toEqual(['/', '/preferences', '/listed/new', '/projects/:project', '/listed/:badge']);
  expect(few[0]?.title).toBe('Overview');
});

test.each([
  ['/', '/'],
  ['/projects/new', '/projects/:project'],
  ['/projects/newer', '/projects/:project'],
  ['/listed/new', '/listed/new'],
  ['/listed/newer', '/listed/:badge'],
  ['/projects/harbor-cafe/runs/7', '/projects/:project/runs/:run'],
  ['/settings', '/settings'],
  ['/settings/history', '/settings/history'],
  ['/settings/other', undefined],
  ['/preferences', '/preferences'],
  ['/preferences/other', undefined],
  ['/settingshistory', undefined],
  ['/projects', undefined],
  ['/projects/a%20b', undefined],
  ['/projects/caf\u00e9', undefined],
  ['/projects/harbor-cafe/runs/7\n', undefined],
  ['/projects/new/', undefined],
])('the first page that fits %j is %s', (address, path) => {
  const page = pages.find(({ pattern }) => new RegExp(pattern).test(address));
  expect(page?.path).toBe(path);
});

// The features are put together by hand here: compose refuses such an address before the list is written.
test('refuses an address it cannot describe', () => {
  const route = { frame: 'bare', path: '/a.b/:c', title: 'odd', access: 'public', screen } as const;
  const odd = defineFeature({ id: 'odd', labels: { en: { odd: 'Odd' } }, routes: [route] });
  const unchecked: Composition = { ...compose([]), features: [odd], routes: [{ feature: odd, entry: route }] };
  expect(() => listPages(unchecked)).toThrow('The part "a.b" of an address has letters the list cannot describe.');
});
